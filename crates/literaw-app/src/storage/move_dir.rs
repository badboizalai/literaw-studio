//! `paths_move` job: copy → verify → switch → delete, with cooperative cancellation,
//! Unicode/UNC path support, 1.1× disk space check, `index.db` WAL checkpoint + close + full
//! blake3 verification, and cache write locking (SPEC-U09 REQ-U09-18, AC-U09-14).

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use literaw_core::settings::{SettingsStore, StoreError};
use literaw_io::library::{IndexError, IndexMoveGuard};
use serde::{Deserialize, Serialize};
use serde_json::json;
use specta::Type;
use tauri::{AppHandle, Runtime};
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{SettingsChanged, emit_checked};
use crate::ipc::jobs::{JobHandle, JobId, JobKind, JobRegistry};
use crate::ipc::storage::{MoveLockGuard, StorageState};
use crate::library::Library;
use crate::net::models::free_space;

/// Chunk size for streaming copy and blake3 verification (256 KiB).
const COPY_BUF_BYTES: usize = 256 * 1024;
/// Sample rate for blake3 verification of non-database files (10%, plan.md §2.4).
const HASH_SAMPLE_STRIDE: usize = 10;

/// Directory categories that `paths_move` may relocate (`logs` is locked in 1.0, Q-F06-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MovableDir {
    Cache,
    Models,
    Presets,
}

/// Whether to move existing files or start fresh at the new location (`ipc-settings.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MoveMode {
    Move,
    StartFresh,
}

/// Sink notified when `paths_move` updates `settings.paths.*` (`settings://changed`).
pub trait SettingsChangedSink: Send + Sync + 'static {
    fn settings_changed(&self, paths: Vec<String>);
}

impl<R: Runtime> SettingsChangedSink for AppHandle<R> {
    fn settings_changed(&self, paths: Vec<String>) {
        if !paths.is_empty()
            && let Err(err) = emit_checked(self, &SettingsChanged { paths })
        {
            tracing::warn!(error = %err, "failed to emit settings://changed after paths_move");
        }
    }
}

/// Dependencies needed to run a `paths.move` job.
pub struct MoveContext {
    pub dir: MovableDir,
    pub src: PathBuf,
    pub dest: String,
    pub mode: MoveMode,
    pub settings: Arc<SettingsStore>,
    pub settings_sink: Arc<dyn SettingsChangedSink>,
    pub library: Option<Library>,
    pub storage_state: Arc<StorageState>,
    pub jobs: JobRegistry,
}

/// Disk-space query callback (`path -> free bytes`).
pub type FreeSpaceQuery = Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;
/// Callback invoked after each file is copied into `dest`: `(rel_path, copied_index, total)`.
pub type AfterFileCopiedHook = Arc<dyn Fn(&Path, usize, usize) + Send + Sync>;
/// Callback invoked after copy finishes and right before verification starts: `(dest_root)`.
pub type BeforeVerifyHook = Arc<dyn Fn(&Path) + Send + Sync>;

/// Injectable hooks (disk-space query + deterministic test checkpoints).
pub struct MoveHooks {
    pub free_space: FreeSpaceQuery,
    pub after_file_copied: Option<AfterFileCopiedHook>,
    pub before_verify: Option<BeforeVerifyHook>,
}

impl Default for MoveHooks {
    fn default() -> Self {
        Self {
            free_space: Arc::new(free_space),
            after_file_copied: None,
            before_verify: None,
        }
    }
}

#[derive(Debug, Clone)]
struct FileEntry {
    rel_path: PathBuf,
    is_index_db: bool,
}

#[derive(Debug, Default)]
struct Inventory {
    files: Vec<FileEntry>,
    empty_dirs: Vec<PathBuf>,
    total_bytes: u64,
    /// Size of `index.db-wal` before checkpoint, added to preflight disk estimate.
    wal_bytes: u64,
}

#[derive(Debug)]
struct CopiedFile {
    rel_path: PathBuf,
    len: u64,
    src_hash: Option<blake3::Hash>,
    is_index_db: bool,
}

struct PreparedDest {
    dest: PathBuf,
    created_root: Option<PathBuf>,
}

/// Validates inputs, prepares destination, checks permissions & 1.1× disk space, then spawns the
/// `paths.move` background job.
///
/// # Errors
/// `E_INVALID_ARG{path:'dest'}`, `E_PERMISSION`, `E_EXPORT_DISK`, `E_INVALID_STATE`, or `E_UNKNOWN`.
pub fn start_move(ctx: MoveContext) -> Result<JobId, IpcError> {
    start_move_with_hooks(ctx, MoveHooks::default())
}

/// Like [`start_move`], with injectable disk-space and test hooks.
///
/// # Errors
/// Same as [`start_move`].
pub fn start_move_with_hooks(ctx: MoveContext, hooks: MoveHooks) -> Result<JobId, IpcError> {
    let lock_guard = ctx
        .storage_state
        .try_begin_move(ctx.dir == MovableDir::Cache)
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;

    let prepared = preflight(&ctx, &hooks)?;

    let job = ctx.jobs.start(JobKind::PathsMove);
    let job_id = job.id().clone();
    tauri::async_runtime::spawn_blocking(move || {
        run_move_job(&ctx, &hooks, lock_guard, &prepared, job);
    });
    Ok(job_id)
}

fn preflight(ctx: &MoveContext, hooks: &MoveHooks) -> Result<PreparedDest, IpcError> {
    let dest = validate_dest_path(&ctx.src, &ctx.dest)?;
    let created_root = highest_missing_ancestor(&dest);
    if created_root.is_some()
        && let Err(err) = fs::create_dir_all(&dest)
    {
        remove_empty_ancestors(&dest, created_root.as_deref());
        return Err(map_io_error(&err));
    }

    if let Err(err) = probe_writable(&dest) {
        remove_empty_ancestors(&dest, created_root.as_deref());
        return Err(err);
    }

    if ctx.mode == MoveMode::Move {
        let inv = inventory_dir(&ctx.src, ctx.dir);
        let estimated = inv.total_bytes.saturating_add(inv.wal_bytes);
        let required = required_bytes_with_margin(estimated);
        if let Err(err) = check_free_space(&dest, required, hooks.free_space.as_ref()) {
            remove_empty_ancestors(&dest, created_root.as_deref());
            return Err(err);
        }
    }

    Ok(PreparedDest { dest, created_root })
}

fn run_move_job(
    ctx: &MoveContext,
    hooks: &MoveHooks,
    _lock_guard: MoveLockGuard,
    prepared: &PreparedDest,
    job: JobHandle,
) {
    let token = job.token().clone();
    if token.is_cancelled() {
        remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
        return job.cancelled();
    }

    // Lock and checkpoint `index.db` before touching cache files.
    let index_guard = match acquire_index_guard(ctx) {
        Ok(guard) => guard,
        Err(err) => {
            remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
            return job.fail(err);
        }
    };

    match ctx.mode {
        MoveMode::StartFresh => run_start_fresh(ctx, prepared, index_guard, job),
        MoveMode::Move => run_full_move(ctx, hooks, prepared, index_guard, &token, job),
    }
}

fn acquire_index_guard(ctx: &MoveContext) -> Result<Option<IndexMoveGuard>, IpcError> {
    if ctx.dir != MovableDir::Cache {
        return Ok(None);
    }
    if let Some(library) = &ctx.library {
        let guard = library.index().begin_move().map_err(map_index_error)?;
        Ok(Some(guard))
    } else {
        // Standalone fallback when no live `Library` handle is attached: checkpoint any WAL file
        // on disk and immediately close the connection.
        let db = ctx.src.join("index.db");
        if db.is_file() {
            checkpoint_standalone_db(&db)?;
        }
        Ok(None)
    }
}

fn checkpoint_standalone_db(db: &Path) -> Result<(), IpcError> {
    let conn = rusqlite::Connection::open(db).map_err(|e| {
        tracing::warn!(code = ?e.sqlite_error_code(), "standalone index.db open failed");
        IpcError::new(ErrorCode::Unknown)
    })?;
    let busy: i64 = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
        .map_err(|e| {
            tracing::warn!(code = ?e.sqlite_error_code(), "standalone index.db checkpoint failed");
            IpcError::new(ErrorCode::Unknown)
        })?;
    if busy != 0 {
        return Err(IpcError::new(ErrorCode::InvalidState));
    }
    Ok(())
}

fn run_start_fresh(
    ctx: &MoveContext,
    prepared: &PreparedDest,
    index_guard: Option<IndexMoveGuard>,
    mut job: JobHandle,
) {
    if job.token().is_cancelled() {
        drop(index_guard);
        remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
        return job.cancelled();
    }

    job.progress(0, 1);
    if let Err(err) = commit_switch(ctx, &prepared.dest, index_guard) {
        remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
        return job.fail(err);
    }

    let deleted_files = clean_source_for_fresh(&ctx.src);
    ctx.storage_state.invalidate();
    job.progress(1, 1);
    job.done(json!({
        "dir": ctx.dir,
        "mode": MoveMode::StartFresh,
        "copiedFiles": 0_u32,
        "copiedBytes": 0_u32,
        "deletedFiles": u32::try_from(deleted_files).unwrap_or(u32::MAX),
    }));
}

#[allow(clippy::too_many_lines)]
fn run_full_move(
    ctx: &MoveContext,
    hooks: &MoveHooks,
    prepared: &PreparedDest,
    index_guard: Option<IndexMoveGuard>,
    token: &CancellationToken,
    mut job: JobHandle,
) {
    let inv = inventory_dir(&ctx.src, ctx.dir);
    let required = required_bytes_with_margin(inv.total_bytes);
    if let Err(err) = check_free_space(&prepared.dest, required, hooks.free_space.as_ref()) {
        drop(index_guard);
        remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
        return job.fail(err);
    }

    let total_kib = bytes_to_kib(inv.total_bytes).max(1);
    job.progress(0, total_kib);

    let mut created_files: Vec<PathBuf> = Vec::with_capacity(inv.files.len());
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut copied_files: Vec<CopiedFile> = Vec::with_capacity(inv.files.len());
    let mut copied_bytes: u64 = 0;

    // Preserve empty directories from source (e.g. `presets/user`, `presets/packs`).
    for rel_dir in &inv.empty_dirs {
        if token.is_cancelled() {
            drop(index_guard);
            cleanup_dest(prepared, &created_files, &created_dirs);
            return job.cancelled();
        }
        let target_dir = prepared.dest.join(rel_dir);
        if let Err(err) = create_tracked_dir(&prepared.dest, &target_dir, &mut created_dirs) {
            drop(index_guard);
            cleanup_dest(prepared, &created_files, &created_dirs);
            return job.fail(map_io_error(&err));
        }
    }

    // Phase 1: Copy (tmp + rename per file).
    let total_files = inv.files.len();
    for (idx, entry) in inv.files.iter().enumerate() {
        if token.is_cancelled() {
            drop(index_guard);
            cleanup_dest(prepared, &created_files, &created_dirs);
            return job.cancelled();
        }
        let should_hash = entry.is_index_db || idx.is_multiple_of(HASH_SAMPLE_STRIDE);
        match copy_one_file(
            &ctx.src,
            &prepared.dest,
            entry,
            idx,
            should_hash,
            token,
            &mut created_dirs,
            &mut copied_bytes,
            total_kib,
            &mut job,
        ) {
            Ok(copied) => {
                created_files.push(prepared.dest.join(&copied.rel_path));
                copied_files.push(copied);
                if let Some(cb) = &hooks.after_file_copied {
                    cb(&entry.rel_path, idx, total_files);
                }
            }
            Err(CopyOutcome::Cancelled) => {
                drop(index_guard);
                cleanup_dest(prepared, &created_files, &created_dirs);
                return job.cancelled();
            }
            Err(CopyOutcome::Io(err)) => {
                tracing::warn!(kind = ?err.kind(), "paths_move copy failed");
                drop(index_guard);
                cleanup_dest(prepared, &created_files, &created_dirs);
                return job.fail(map_io_error(&err));
            }
        }
    }

    if token.is_cancelled() {
        drop(index_guard);
        cleanup_dest(prepared, &created_files, &created_dirs);
        return job.cancelled();
    }

    if let Some(cb) = &hooks.before_verify {
        cb(&prepared.dest);
    }

    // Phase 2: Verify (100% file size + full blake3 for index.db + 10% blake3 sample).
    match verify_copied_files(&prepared.dest, &copied_files, token) {
        Ok(()) => {}
        Err(VerifyOutcome::Cancelled) => {
            drop(index_guard);
            cleanup_dest(prepared, &created_files, &created_dirs);
            return job.cancelled();
        }
        Err(VerifyOutcome::Failed(err)) => {
            drop(index_guard);
            cleanup_dest(prepared, &created_files, &created_dirs);
            return job.fail(err);
        }
    }

    if token.is_cancelled() {
        drop(index_guard);
        cleanup_dest(prepared, &created_files, &created_dirs);
        return job.cancelled();
    }

    // Phase 3: Switch settings & reopen live LibraryIndex at the new destination.
    if let Err(err) = commit_switch(ctx, &prepared.dest, index_guard) {
        cleanup_dest(prepared, &created_files, &created_dirs);
        return job.fail(err);
    }

    // Phase 4: Delete ONLY the files that were copied (plus leftover WAL/SHM if index.db moved).
    let deleted_files =
        delete_copied_source_files(&ctx.src, ctx.dir, &copied_files, &inv.empty_dirs);
    ctx.storage_state.invalidate();

    job.progress(total_kib, total_kib);
    job.done(json!({
        "dir": ctx.dir,
        "mode": MoveMode::Move,
        "copiedFiles": u32::try_from(copied_files.len()).unwrap_or(u32::MAX),
        "copiedBytes": copied_bytes,
        "deletedFiles": u32::try_from(deleted_files).unwrap_or(u32::MAX),
    }));
}

fn commit_switch(
    ctx: &MoveContext,
    dest: &Path,
    index_guard: Option<IndexMoveGuard>,
) -> Result<(), IpcError> {
    let dest_str = dest.to_string_lossy().into_owned();
    let prev = current_setting_path(&ctx.settings.get(), ctx.dir);
    let (_, changed_paths) = ctx
        .settings
        .update_internal(|s| set_setting_path(s, ctx.dir, Some(dest_str.clone())))
        .map_err(map_store_error)?;

    if let Some(guard) = index_guard
        && let Err(err) = guard.commit(dest.join("index.db"))
    {
        // Roll back settings so the old cache directory stays active.
        let _ = ctx
            .settings
            .update_internal(|s| set_setting_path(s, ctx.dir, prev));
        return Err(map_index_error(err));
    }

    if !changed_paths.is_empty() {
        ctx.settings_sink.settings_changed(changed_paths);
    }
    Ok(())
}

fn current_setting_path(
    settings: &literaw_core::settings::Settings,
    dir: MovableDir,
) -> Option<String> {
    match dir {
        MovableDir::Cache => settings.paths.cache_dir.clone(),
        MovableDir::Models => settings.paths.models_dir.clone(),
        MovableDir::Presets => settings.paths.presets_dir.clone(),
    }
}

fn set_setting_path(
    settings: &mut literaw_core::settings::Settings,
    dir: MovableDir,
    value: Option<String>,
) {
    match dir {
        MovableDir::Cache => settings.paths.cache_dir = value,
        MovableDir::Models => settings.paths.models_dir = value,
        MovableDir::Presets => settings.paths.presets_dir = value,
    }
}

enum CopyOutcome {
    Cancelled,
    Io(io::Error),
}

#[allow(clippy::too_many_arguments)]
fn copy_one_file(
    src_root: &Path,
    dest_root: &Path,
    entry: &FileEntry,
    idx: usize,
    should_hash: bool,
    token: &CancellationToken,
    created_dirs: &mut Vec<PathBuf>,
    copied_bytes: &mut u64,
    total_kib: u32,
    job: &mut JobHandle,
) -> Result<CopiedFile, CopyOutcome> {
    let src_path = src_root.join(&entry.rel_path);
    let dest_path = dest_root.join(&entry.rel_path);
    let dest_parent = dest_path.parent().unwrap_or(dest_root);
    create_tracked_dir(dest_root, dest_parent, created_dirs).map_err(CopyOutcome::Io)?;

    let tmp_path = dest_parent.join(format!(".literaw-move-{}-{idx}.tmp", std::process::id()));
    let mut reader = File::open(&src_path).map_err(CopyOutcome::Io)?;
    let mut writer = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(CopyOutcome::Io)?;

    let mut hasher = should_hash.then(blake3::Hasher::new);
    let mut buf = vec![0_u8; COPY_BUF_BYTES];
    let mut written: u64 = 0;

    let copy_res: Result<(), CopyOutcome> = (|| {
        loop {
            if token.is_cancelled() {
                return Err(CopyOutcome::Cancelled);
            }
            let n = reader.read(&mut buf).map_err(CopyOutcome::Io)?;
            if n == 0 {
                break;
            }
            if let Some(h) = hasher.as_mut() {
                h.update(&buf[..n]);
            }
            writer.write_all(&buf[..n]).map_err(CopyOutcome::Io)?;
            written = written.saturating_add(n as u64);
            *copied_bytes = copied_bytes.saturating_add(n as u64);
            job.progress(bytes_to_kib(*copied_bytes).min(total_kib), total_kib);
        }
        writer.flush().map_err(CopyOutcome::Io)?;
        if entry.is_index_db {
            writer.sync_all().map_err(CopyOutcome::Io)?;
        }
        Ok(())
    })();

    drop(writer);
    if let Err(err) = copy_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, &dest_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(CopyOutcome::Io(err));
    }

    Ok(CopiedFile {
        rel_path: entry.rel_path.clone(),
        len: written,
        src_hash: hasher.map(|h| h.finalize()),
        is_index_db: entry.is_index_db,
    })
}

enum VerifyOutcome {
    Cancelled,
    Failed(IpcError),
}

fn verify_copied_files(
    dest_root: &Path,
    copied: &[CopiedFile],
    token: &CancellationToken,
) -> Result<(), VerifyOutcome> {
    let mut buf = vec![0_u8; COPY_BUF_BYTES];
    for file in copied {
        if token.is_cancelled() {
            return Err(VerifyOutcome::Cancelled);
        }
        let path = dest_root.join(&file.rel_path);
        let meta =
            fs::symlink_metadata(&path).map_err(|e| VerifyOutcome::Failed(map_io_error(&e)))?;
        if !meta.is_file() || meta.len() != file.len {
            tracing::warn!("paths_move verification size mismatch");
            return Err(VerifyOutcome::Failed(IpcError::new(ErrorCode::Unknown)));
        }
        if let Some(expected) = file.src_hash {
            let mut f = File::open(&path).map_err(|e| VerifyOutcome::Failed(map_io_error(&e)))?;
            let mut hasher = blake3::Hasher::new();
            loop {
                if token.is_cancelled() {
                    return Err(VerifyOutcome::Cancelled);
                }
                let n = f
                    .read(&mut buf)
                    .map_err(|e| VerifyOutcome::Failed(map_io_error(&e)))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            if hasher.finalize() != expected {
                tracing::warn!(
                    is_index_db = file.is_index_db,
                    "paths_move verification blake3 mismatch"
                );
                return Err(VerifyOutcome::Failed(IpcError::new(ErrorCode::Unknown)));
            }
        }
    }
    Ok(())
}

/// Deletes ONLY the files recorded in `copied` (never touches files that were not copied),
/// plus leftover `index.db-wal`/`index.db-shm` if `index.db` was moved, then prunes any
/// subdirectories inside `src` that became empty.
fn delete_copied_source_files(
    src_root: &Path,
    dir: MovableDir,
    copied: &[CopiedFile],
    empty_dirs: &[PathBuf],
) -> usize {
    let mut deleted = 0_usize;
    let mut candidate_dirs: BTreeSet<PathBuf> = BTreeSet::new();
    let mut moved_index_db = false;

    for file in copied {
        if file.is_index_db {
            moved_index_db = true;
        }
        let path = src_root.join(&file.rel_path);
        match fs::remove_file(&path) {
            Ok(()) => deleted += 1,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                tracing::warn!(kind = ?err.kind(), "old file not removed after move");
            }
        }
        let mut cur = file.rel_path.parent();
        while let Some(parent) = cur {
            if parent.as_os_str().is_empty() {
                break;
            }
            candidate_dirs.insert(parent.to_path_buf());
            cur = parent.parent();
        }
    }

    if dir == MovableDir::Cache && moved_index_db {
        for suffix in ["index.db-wal", "index.db-shm"] {
            let side = src_root.join(suffix);
            if let Err(err) = fs::remove_file(&side)
                && err.kind() != io::ErrorKind::NotFound
            {
                tracing::warn!(kind = ?err.kind(), "old WAL sidefile not removed after move");
            }
        }
    }

    for rel_dir in empty_dirs {
        let mut cur = Some(rel_dir.as_path());
        while let Some(d) = cur {
            if d.as_os_str().is_empty() {
                break;
            }
            candidate_dirs.insert(d.to_path_buf());
            cur = d.parent();
        }
    }

    // Remove deepest subdirectories first; `remove_dir` fails safely if any uncopied file remains.
    let mut dirs_by_depth: Vec<PathBuf> = candidate_dirs.into_iter().collect();
    dirs_by_depth.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for rel_dir in dirs_by_depth {
        let _ = fs::remove_dir(src_root.join(rel_dir));
    }
    deleted
}

/// Removes regular files under `src_root` without following symlinks (used by `StartFresh`).
fn clean_source_for_fresh(src_root: &Path) -> usize {
    fn walk(dir: &Path, is_root: bool) -> usize {
        if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
            return 0;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut deleted = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    deleted += walk(&path, false);
                    let _ = fs::remove_dir(&path);
                }
                Ok(t) if t.is_file() && fs::remove_file(&path).is_ok() => {
                    deleted += 1;
                }
                _ => {}
            }
        }
        if !is_root {
            let _ = fs::remove_dir(dir);
        }
        deleted
    }
    walk(src_root, true)
}

fn create_tracked_dir(
    dest_root: &Path,
    target: &Path,
    created_dirs: &mut Vec<PathBuf>,
) -> io::Result<()> {
    if target == dest_root || target.is_dir() {
        return Ok(());
    }
    let mut missing = Vec::new();
    let mut cur = target;
    while cur != dest_root && !cur.exists() {
        missing.push(cur.to_path_buf());
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    for dir in missing.into_iter().rev() {
        match fs::create_dir(&dir) {
            Ok(()) => created_dirs.push(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn cleanup_dest(prepared: &PreparedDest, created_files: &[PathBuf], created_dirs: &[PathBuf]) {
    for file in created_files {
        let _ = fs::remove_file(file);
    }
    for dir in created_dirs.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
    remove_empty_ancestors(&prepared.dest, prepared.created_root.as_deref());
}

fn remove_empty_ancestors(dest: &Path, stop_at: Option<&Path>) {
    let Some(stop) = stop_at else {
        return;
    };
    let mut cur = Some(dest);
    while let Some(dir) = cur {
        let _ = fs::remove_dir(dir);
        if dir == stop {
            break;
        }
        cur = dir.parent();
    }
}

fn highest_missing_ancestor(dest: &Path) -> Option<PathBuf> {
    let mut cur = dest;
    let mut highest = None;
    while fs::symlink_metadata(cur).is_err() {
        highest = Some(cur.to_path_buf());
        let Some(parent) = cur.parent() else {
            break;
        };
        if parent == cur {
            break;
        }
        cur = parent;
    }
    highest
}

fn probe_writable(dest: &Path) -> Result<(), IpcError> {
    static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);
    let probe = dest.join(format!(
        ".literaw-write-probe-{}-{}",
        std::process::id(),
        PROBE_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .and_then(|mut f| f.write_all(b"1"));
    let _ = fs::remove_file(&probe);
    res.map_err(|e| map_io_error(&e))
}

fn check_free_space(
    dest: &Path,
    required: u64,
    query: &(dyn Fn(&Path) -> io::Result<u64> + Send + Sync),
) -> Result<(), IpcError> {
    let free = query(dest).map_err(|e| map_io_error(&e))?;
    if free < required {
        return Err(IpcError::new(ErrorCode::ExportDisk));
    }
    Ok(())
}

/// Computes `ceil(data_bytes * 1.1)` without floating-point drift or overflow.
#[must_use]
pub fn required_bytes_with_margin(data_bytes: u64) -> u64 {
    data_bytes.saturating_add(data_bytes.div_ceil(10))
}

fn bytes_to_kib(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

fn inventory_dir(src: &Path, dir: MovableDir) -> Inventory {
    fn walk(base: &Path, cur: &Path, dir_kind: MovableDir, out: &mut Inventory) -> bool {
        let Ok(entries) = fs::read_dir(cur) else {
            return false;
        };
        let mut has_files = false;
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_symlink() => {}
                Ok(t) if t.is_dir() => {
                    let child_has_files = walk(base, &path, dir_kind, out);
                    if !child_has_files && let Ok(rel) = path.strip_prefix(base) {
                        out.empty_dirs.push(rel.to_path_buf());
                    }
                    has_files |= child_has_files;
                }
                Ok(t) if t.is_file() => {
                    let Ok(rel) = path.strip_prefix(base) else {
                        continue;
                    };
                    let len = entry.metadata().map_or(0, |m| m.len());
                    if dir_kind == MovableDir::Cache {
                        if rel == Path::new("index.db-wal") {
                            out.wal_bytes = out.wal_bytes.saturating_add(len);
                            continue;
                        }
                        if rel == Path::new("index.db-shm") {
                            continue;
                        }
                    }
                    let is_index_db = dir_kind == MovableDir::Cache && rel == Path::new("index.db");
                    out.total_bytes = out.total_bytes.saturating_add(len);
                    out.files.push(FileEntry {
                        rel_path: rel.to_path_buf(),
                        is_index_db,
                    });
                    has_files = true;
                }
                _ => {}
            }
        }
        has_files
    }

    let mut inv = Inventory::default();
    if fs::symlink_metadata(src).is_ok_and(|m| m.is_dir()) {
        walk(src, src, dir, &mut inv);
        inv.files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        inv.empty_dirs.sort();
    }
    inv
}

fn validate_dest_path(src: &Path, dest_raw: &str) -> Result<PathBuf, IpcError> {
    if dest_raw.trim().is_empty() || dest_raw.contains('\0') {
        return Err(invalid_dest());
    }
    let dest = PathBuf::from(dest_raw);
    if !dest.is_absolute() || dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(invalid_dest());
    }

    match fs::symlink_metadata(&dest) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid_dest());
            }
            let mut entries = fs::read_dir(&dest).map_err(|e| map_io_error(&e))?;
            if entries.next().is_some() {
                return Err(invalid_dest());
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(map_io_error(&err)),
    }

    let norm_src = normalize_for_compare(src);
    let norm_dest = normalize_for_compare(&dest);
    if paths_overlap(&norm_src, &norm_dest) {
        return Err(invalid_dest());
    }

    Ok(dest)
}

/// Canonicalizes the deepest existing ancestor of `path` and appends the remaining components,
/// stripping Windows extended prefixes (`\\?\`, `\\?\UNC\`) so containment checks are reliable.
fn normalize_for_compare(path: &Path) -> PathBuf {
    let mut tail = Vec::new();
    let mut cur = path;
    let base = loop {
        if let Ok(canon) = fs::canonicalize(cur) {
            break strip_extended_prefix(&canon);
        }
        match (cur.file_name(), cur.parent()) {
            (Some(name), Some(parent)) if parent != cur => {
                tail.push(name.to_os_string());
                cur = parent;
            }
            _ => break strip_extended_prefix(cur),
        }
    };
    let mut out = base;
    for part in tail.into_iter().rev() {
        out.push(part);
    }
    out
}

fn strip_extended_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let stripped = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        return path.to_path_buf();
    };
    PathBuf::from(stripped)
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let norm = |p: &Path| {
            let mut s = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
            while s.len() > 1 && s.ends_with('\\') && !s.ends_with(":\\") {
                s.pop();
            }
            s
        };
        let (sa, sb) = (norm(a), norm(b));
        sa == sb
            || sb
                .strip_prefix(&sa)
                .is_some_and(|rest| rest.starts_with('\\') || sa.ends_with('\\'))
            || sa
                .strip_prefix(&sb)
                .is_some_and(|rest| rest.starts_with('\\') || sb.ends_with('\\'))
    } else {
        a == b || a.starts_with(b) || b.starts_with(a)
    }
}

fn invalid_dest() -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", "dest")
}

fn map_io_error(err: &io::Error) -> IpcError {
    match err.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            IpcError::new(ErrorCode::Permission)
        }
        io::ErrorKind::StorageFull => IpcError::new(ErrorCode::ExportDisk),
        io::ErrorKind::NotFound => IpcError::new(ErrorCode::NotFound),
        _ => IpcError::new(ErrorCode::Unknown),
    }
}

fn map_store_error(err: StoreError) -> IpcError {
    match err {
        StoreError::InvalidArg { path } => {
            IpcError::new(ErrorCode::InvalidArg).with_param("path", path.as_str())
        }
        StoreError::Io(io_err) => map_io_error(&io_err),
        StoreError::Json(_) => IpcError::new(ErrorCode::Unknown),
    }
}

fn map_index_error(err: IndexError) -> IpcError {
    match err {
        IndexError::ReadOnly => IpcError::new(ErrorCode::InvalidState),
        IndexError::Io(io_err) => map_io_error(&io_err),
        other => {
            tracing::error!(error = %other, "library index move error");
            IpcError::new(ErrorCode::Unknown)
        }
    }
}
