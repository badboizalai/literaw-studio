//! `cache_stats`, `app_clear_cache`, and `paths_move` (SPEC-U09 REQ-U09-15..18, DEC-114).
//!
//! The caches are the thumbnails (U02), the AI results (M02) and `temp/`. Models, presets,
//! sidecars and settings are not caches and are never touched by cache clearing.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use literaw_core::settings::{Settings, SettingsStore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use specta::Type;

use super::ai::AiState;
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::jobs::{JobHandle, JobId, JobKind, JobRegistry};
use crate::library::Library;
use crate::paths::AppPaths;
pub use crate::storage::move_dir::{MovableDir, MoveMode};
use crate::storage::move_dir::{MoveContext, start_move};

/// How long a scan answers `cache_stats`, so that the call after `job://done` starts no new one.
const SCAN_FRESH: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum CacheKind {
    Thumbs,
    Ai,
    Temp,
}

/// `app_clear_cache.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ClearKind {
    Thumbs,
    Ai,
    Temp,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CacheStat {
    pub kind: CacheKind,
    /// MiB, rounded up (DEC-162).
    pub used_mb: u32,
    /// `None` for the temp files.
    pub limit_mb: Option<u32>,
    pub items: u32,
    pub dir: String,
}

#[derive(Debug, Clone, Copy, Default)]
struct Usage {
    bytes: u64,
    items: u64,
}

#[derive(Default)]
struct Scan {
    ai: Usage,
    temp: Usage,
    at: Option<Instant>,
    running: bool,
    /// Bumped by every clear, so that a scan overlapping it is thrown away.
    generation: u64,
}

/// Default directories for `cache`, `models`, and `presets` when `settings.paths.*` is unset.
#[derive(Debug, Clone)]
pub struct StorageDefaults {
    pub cache_dir: PathBuf,
    pub models_dir: PathBuf,
    pub presets_dir: PathBuf,
}

/// Exclusive guard held while a `paths_move` job is active; releases locks on `Drop`.
pub(crate) struct MoveLockGuard {
    state: Arc<StorageState>,
    locked_cache_writes: bool,
}

impl Drop for MoveLockGuard {
    fn drop(&mut self) {
        if self.locked_cache_writes {
            self.state.cache_write_locked.store(false, Ordering::SeqCst);
        }
        self.state.move_active.store(false, Ordering::SeqCst);
    }
}

/// Shared state for background cache scans, default storage roots, and `paths_move` write locks.
#[derive(Default)]
pub struct StorageState {
    scan: Mutex<Scan>,
    defaults: Mutex<Option<StorageDefaults>>,
    paths: Option<AppPaths>,
    move_active: AtomicBool,
    cache_write_locked: AtomicBool,
}

impl StorageState {
    /// Creates a [`StorageState`] preconfigured with default `cache`/`models`/`presets` paths.
    #[must_use]
    pub fn with_defaults(defaults: StorageDefaults) -> Self {
        Self {
            scan: Mutex::default(),
            defaults: Mutex::new(Some(defaults)),
            paths: None,
            move_active: AtomicBool::new(false),
            cache_write_locked: AtomicBool::new(false),
        }
    }

    /// Creates storage state with the installed or portable app defaults.
    #[must_use]
    pub fn for_paths(paths: &AppPaths) -> Self {
        let mut state = Self::with_defaults(StorageDefaults {
            cache_dir: paths.data_local().join("cache"),
            models_dir: paths.data_local().join("models"),
            presets_dir: paths.config().join("presets"),
        });
        state.paths = Some(paths.clone());
        state
    }

    /// Sets the default `cache`/`models`/`presets` paths (called once during app setup).
    pub fn set_defaults(&self, defaults: StorageDefaults) {
        *self.defaults.lock().unwrap_or_else(PoisonError::into_inner) = Some(defaults);
    }

    /// Resolves the active path for `dir` from `settings.paths.*` or configured defaults.
    #[must_use]
    pub fn resolve_dir(&self, dir: MovableDir, settings: &Settings) -> PathBuf {
        let fallback = self
            .defaults
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.configured_dir(dir, settings)
            .unwrap_or_else(|| match (dir, fallback) {
                (MovableDir::Cache, Some(d)) => d.cache_dir,
                (MovableDir::Models, Some(d)) => d.models_dir,
                (MovableDir::Presets, Some(d)) => d.presets_dir,
                _ => PathBuf::new(),
            })
    }

    fn accepts_path(&self, path: &Path) -> bool {
        self.paths
            .as_ref()
            .is_none_or(|paths| paths.storage_override(path).is_some())
    }

    fn configured_dir(&self, dir: MovableDir, settings: &Settings) -> Option<PathBuf> {
        let raw = match dir {
            MovableDir::Cache => settings.paths.cache_dir.as_deref(),
            MovableDir::Models => settings.paths.models_dir.as_deref(),
            MovableDir::Presets => settings.paths.presets_dir.as_deref(),
        };
        raw.filter(|p| !p.trim().is_empty() && self.accepts_path(Path::new(p)))
            .map(PathBuf::from)
    }

    /// Resolves the active path for `dir`, falling back to `local_data` subdirs if defaults were
    /// never explicitly configured.
    #[must_use]
    pub(crate) fn resolve_dir_with_fallback(
        &self,
        dir: MovableDir,
        settings: &Settings,
        local_data: &Path,
    ) -> PathBuf {
        let resolved = self.resolve_dir(dir, settings);
        if !resolved.as_os_str().is_empty() {
            return resolved;
        }
        match dir {
            MovableDir::Cache => local_data.join("cache"),
            MovableDir::Models => local_data.join("models"),
            MovableDir::Presets => local_data.join("presets"),
        }
    }

    /// True while `paths_move` is moving the cache directory and cache writes are locked.
    #[must_use]
    pub fn is_cache_write_locked(&self) -> bool {
        self.cache_write_locked.load(Ordering::SeqCst)
    }

    pub(crate) fn try_begin_move(
        self: &Arc<Self>,
        lock_cache_writes: bool,
    ) -> Option<MoveLockGuard> {
        self.move_active
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()?;
        if lock_cache_writes {
            self.cache_write_locked.store(true, Ordering::SeqCst);
        }
        Some(MoveLockGuard {
            state: Arc::clone(self),
            locked_cache_writes: lock_cache_writes,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Scan> {
        self.scan.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn invalidate(&self) {
        let mut scan = self.lock();
        scan.generation += 1;
        scan.at = None;
        scan.temp = Usage::default();
    }
}

fn mib(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1 << 20)).unwrap_or(u32::MAX)
}

/// Returns the estimate at once and, unless a recent scan exists, starts a `cache.scan` job.
///
/// # Errors
/// `E_UNKNOWN` if the library index fails.
pub fn stats(
    state: &Arc<StorageState>,
    library: &Library,
    ai: &AiState,
    settings: &Settings,
    jobs: &JobRegistry,
) -> Result<Vec<CacheStat>, IpcError> {
    let thumbs = library.cache_info()?;
    let cache = state.resolve_dir_with_fallback(MovableDir::Cache, settings, ai.data_dir());
    let temp_dir = ai.data_dir().join("temp");

    let (ai_used, temp_used, start) = {
        let mut scan = state.lock();
        let fresh = scan.at.is_some_and(|at| at.elapsed() < SCAN_FRESH);
        let ai_used = if fresh { scan.ai } else { ai_counter(library) };
        let start = (!fresh && !scan.running).then_some(scan.generation);
        scan.running |= start.is_some();
        (ai_used, scan.temp, start)
    };
    if let Some(generation) = start {
        spawn_scan(
            Arc::clone(state),
            jobs.start(JobKind::CacheScan),
            cache.clone(),
            temp_dir.clone(),
            generation,
        );
    }

    let entry = |kind, usage: Usage, limit_mb, dir: &Path| CacheStat {
        kind,
        used_mb: mib(usage.bytes),
        limit_mb,
        items: u32::try_from(usage.items).unwrap_or(u32::MAX),
        dir: dir.to_string_lossy().into_owned(),
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // byte count and 1..=50 GB
    let (thumb_bytes, thumb_limit) = (
        thumbs.bytes as u64,
        (settings.cache.thumbs_max_gb * 1024.0).round() as u32,
    );
    Ok(vec![
        entry(
            CacheKind::Thumbs,
            Usage {
                bytes: thumb_bytes,
                items: thumbs.thumbs.into(),
            },
            Some(thumb_limit),
            &cache,
        ),
        entry(
            CacheKind::Ai,
            ai_used,
            Some(settings.cache.ai_max_mb),
            &cache.join("ai"),
        ),
        entry(CacheKind::Temp, temp_used, None, &temp_dir),
    ])
}

/// The `ai_cache` table of the shared index; empty until the first result is stored.
fn ai_counter(library: &Library) -> Usage {
    library
        .index()
        .read(|c| {
            c.query_row(
                "SELECT COALESCE(SUM(bytes), 0), COUNT(*) FROM ai_cache",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
        })
        .map_or_else(
            |_| Usage::default(),
            |(bytes, items)| Usage {
                bytes: u64::try_from(bytes).unwrap_or(0),
                items: u64::try_from(items).unwrap_or(0),
            },
        )
}

fn spawn_scan(
    state: Arc<StorageState>,
    job: JobHandle,
    cache_dir: PathBuf,
    temp_dir: PathBuf,
    generation: u64,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let ai = measure(&cache_dir.join("ai"));
        let temp = measure(&temp_dir);
        {
            let mut scan = state.lock();
            scan.running = false;
            if scan.generation == generation {
                (scan.ai, scan.temp) = (ai, temp);
                scan.at = Some(Instant::now());
            }
        }
        job.done(json!({ "kind": "cache.scan" }));
    });
}

/// Files under `dir`; links are not followed, unreadable entries are skipped.
fn measure(dir: &Path) -> Usage {
    let mut total = Usage::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return total;
    };
    for entry in entries.flatten() {
        match entry.file_type() {
            Ok(t) if t.is_dir() => {
                let sub = measure(&entry.path());
                total.bytes += sub.bytes;
                total.items += sub.items;
            }
            Ok(t) if t.is_file() => {
                total.bytes += entry.metadata().map_or(0, |m| m.len());
                total.items += 1;
            }
            _ => {}
        }
    }
    total
}

/// Empties `dir` but keeps it; returns the bytes freed. A link is removed, never followed, and a
/// file still in use stays.
fn empty_dir(dir: &Path) -> u64 {
    // `dir` itself being a link would delete someone else's files.
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut freed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let removed = match entry.file_type() {
            Ok(t) if t.is_dir() => {
                freed += empty_dir(&path);
                fs::remove_dir(&path)
            }
            Ok(t) => {
                let len = if t.is_file() {
                    entry.metadata().map_or(0, |m| m.len())
                } else {
                    0
                };
                // A Windows directory link needs `remove_dir`.
                fs::remove_file(&path)
                    .or_else(|_| fs::remove_dir(&path))
                    .map(|()| freed += len)
            }
            Err(e) => Err(e),
        };
        if let Err(e) = removed
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(kind = ?e.kind(), "temp file not removed");
        }
    }
    freed
}

/// Starts the `cache.clear` job; `job://done` carries `{freedBytes}`.
#[must_use]
pub fn clear(
    state: &Arc<StorageState>,
    library: &Library,
    ai: &Arc<AiState>,
    jobs: &JobRegistry,
    kind: ClearKind,
) -> JobId {
    let job = jobs.start(JobKind::CacheClear);
    let id = job.id().clone();
    if state.is_cache_write_locked() {
        job.fail(IpcError::new(ErrorCode::InvalidState));
        return id;
    }
    let (state, library, ai) = (Arc::clone(state), library.clone(), Arc::clone(ai));
    tauri::async_runtime::spawn_blocking(move || {
        if state.is_cache_write_locked() {
            return job.fail(IpcError::new(ErrorCode::InvalidState));
        }
        let result = clear_now(&library, &ai, kind);
        state.invalidate();
        match result {
            Ok(freed) => job.done(json!({ "freedBytes": freed })),
            Err(e) => job.fail(e),
        }
    });
    id
}

fn clear_now(library: &Library, ai: &AiState, kind: ClearKind) -> Result<u64, IpcError> {
    let wanted = |k| kind == k || kind == ClearKind::All;
    let mut freed = 0;
    if wanted(ClearKind::Thumbs) {
        freed += library.clear_thumb_cache()?;
    }
    if wanted(ClearKind::Ai) {
        let active_cache = library
            .index()
            .path()
            .parent()
            .map_or_else(|| ai.data_dir().join("cache"), Path::to_path_buf);
        freed += ai.purge_cache_bytes_at(&active_cache)?;
    }
    if wanted(ClearKind::Temp) {
        freed += empty_dir(&ai.data_dir().join("temp"));
    }
    Ok(freed)
}

/// Size, limit and item count of each cache (REQ-U09-15).
///
/// # Errors
/// `E_UNKNOWN` if the library index fails.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn cache_stats(
    state: tauri::State<'_, Arc<StorageState>>,
    library: tauri::State<'_, Library>,
    ai: tauri::State<'_, Arc<AiState>>,
    settings: tauri::State<'_, Arc<SettingsStore>>,
    jobs: tauri::State<'_, JobRegistry>,
) -> Result<Vec<CacheStat>, IpcError> {
    let state = Arc::clone(state.inner());
    let library = library.inner().clone();
    let ai = Arc::clone(ai.inner());
    let settings = settings.get();
    let jobs = jobs.inner().clone();
    ipc_guard("cache_stats", || async move {
        tauri::async_runtime::spawn_blocking(move || stats(&state, &library, &ai, &settings, &jobs))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}

/// Clears one cache, or all of them, as a background job (REQ-U09-17).
///
/// # Errors
/// Failures arrive as `job://failed`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn app_clear_cache(
    state: tauri::State<'_, Arc<StorageState>>,
    library: tauri::State<'_, Library>,
    ai: tauri::State<'_, Arc<AiState>>,
    jobs: tauri::State<'_, JobRegistry>,
    kind: ClearKind,
) -> Result<JobId, IpcError> {
    ipc_guard("app_clear_cache", || async {
        Ok::<JobId, IpcError>(clear(&state, &library, &ai, &jobs, kind))
    })
    .await
}

/// Moves `cache`, `models`, or `presets` to a new empty directory as a background job
/// (`kind: "paths.move"`, REQ-U09-18).
///
/// # Errors
/// `E_INVALID_ARG{path:'dest'}`, `E_PERMISSION`, `E_EXPORT_DISK`, `E_INVALID_STATE`,
/// or `E_UNKNOWN`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub async fn paths_move(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<StorageState>>,
    library: tauri::State<'_, Library>,
    ai: tauri::State<'_, Arc<AiState>>,
    settings: tauri::State<'_, Arc<SettingsStore>>,
    jobs: tauri::State<'_, JobRegistry>,
    dir: MovableDir,
    dest: String,
    mode: MoveMode,
) -> Result<JobId, IpcError> {
    let state = Arc::clone(state.inner());
    let library = library.inner().clone();
    let local_data = ai.data_dir().to_path_buf();
    let settings = Arc::clone(settings.inner());
    let jobs = jobs.inner().clone();
    ipc_guard("paths_move", || async move {
        tauri::async_runtime::spawn_blocking(move || {
            if !state.accepts_path(Path::new(&dest)) {
                return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "dest"));
            }
            let current = settings.get();
            let src = state.resolve_dir_with_fallback(dir, &current, &local_data);
            start_move(MoveContext {
                dir,
                src,
                dest,
                mode,
                settings,
                settings_sink: Arc::new(app),
                library: Some(library),
                storage_state: state,
                jobs,
            })
        })
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}
