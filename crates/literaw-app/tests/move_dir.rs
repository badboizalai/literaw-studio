//! `paths_move` (SPEC-U09 T-U09-09): TC-INT-SET-009.

#![allow(clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_ai::cache::AiResultCache;
use literaw_ai::registry::Policy;
use literaw_ai::runtime::{BuildProfile, Date};
use literaw_app::ipc::ai::{AiConfig, AiEvent, AiEventSink, AiState};
use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::jobs::{JobDone, JobEvent, JobEventSink, JobId, JobKind, JobRegistry};
use literaw_app::ipc::storage::{
    CacheKind, ClearKind, StorageDefaults, StorageState, clear, stats,
};
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::storage::move_dir::{
    MovableDir, MoveContext, MoveHooks, MoveMode, SettingsChangedSink, start_move_with_hooks,
};
use literaw_core::settings::SettingsStore;
use literaw_io::library::IndexError;

#[derive(Default)]
struct Recorder {
    jobs: Mutex<Vec<JobEvent>>,
    settings_paths: Mutex<Vec<Vec<String>>>,
}

impl LibrarySink for Recorder {
    fn scan_progress(&self, _e: LibScanProgress) {}
    fn changed(&self, _e: LibChanged) {}
}

impl JobEventSink for Recorder {
    fn emit(&self, event: JobEvent) {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

impl AiEventSink for Recorder {
    fn emit(&self, _event: AiEvent) {}
}

impl SettingsChangedSink for Recorder {
    fn settings_changed(&self, paths: Vec<String>) {
        self.settings_paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(paths);
    }
}

impl Recorder {
    fn wait_terminal(&self, id: &JobId) -> JobEvent {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            let found = self
                .jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find(|e| match e {
                    JobEvent::Done(d) => d.job_id == *id,
                    JobEvent::Failed(f) => f.job_id == *id,
                    JobEvent::Cancelled(c) => c.job_id == *id,
                    _ => false,
                })
                .cloned();
            if let Some(ev) = found {
                return ev;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("job did not reach a terminal state");
    }

    fn wait_done(&self, id: &JobId) -> JobDone {
        match self.wait_terminal(id) {
            JobEvent::Done(done) => done,
            other => panic!("expected JobEvent::Done, got {other:?}"),
        }
    }

    fn progress_count(&self, id: &JobId) -> usize {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|e| matches!(e, JobEvent::Progress(p) if p.job_id == *id && p.kind == JobKind::PathsMove))
            .count()
    }

    fn changed_paths(&self) -> Vec<Vec<String>> {
        self.settings_paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct Fixture {
    root: PathBuf,
    local_data: PathBuf,
    user_data: PathBuf,
    library: Library,
    ai: Arc<AiState>,
    settings: Arc<SettingsStore>,
    state: Arc<StorageState>,
    jobs: JobRegistry,
    events: Arc<Recorder>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, bytes).expect("write");
}

fn hash_tree(root: &Path) -> BTreeMap<PathBuf, blake3::Hash> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, blake3::Hash>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(base, &path, out),
                Ok(t) if t.is_file() => {
                    let rel = path.strip_prefix(base).expect("rel").to_path_buf();
                    let data = fs::read(&path).expect("read");
                    out.insert(rel, blake3::hash(&data));
                }
                _ => {}
            }
        }
    }
    let mut map = BTreeMap::new();
    walk(root, root, &mut map);
    map
}

fn fixture(name: &str, thumbs: usize, masks: u8) -> Fixture {
    let root = std::env::temp_dir().join(format!("literaw-move-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let local_data = root.join("local");
    let user_data = root.join("roaming");
    let cache_dir = local_data.join("cache");
    let models_dir = local_data.join("models");
    let presets_dir = user_data.join("presets");
    fs::create_dir_all(&cache_dir).expect("cache dir");
    fs::create_dir_all(&models_dir).expect("models dir");
    fs::create_dir_all(&presets_dir).expect("presets dir");

    let events = Arc::new(Recorder::default());
    let library = Library::open(cache_dir.join("index.db"), events.clone()).expect("library");
    if thumbs > 0 {
        library
            .index()
            .write(move |c| {
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT INTO folders (id, path, image_count) VALUES ('f1', '/photos', ?1)",
                    [i64::try_from(thumbs).unwrap_or(0)],
                )?;
                for i in 0..thumbs {
                    let id = format!("i{i:032x}");
                    tx.execute(
                        "INSERT INTO images
                           (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                         VALUES (?1, 'f1', ?1, ?1, 'arw', 'raw', 1, 1)",
                        [&id],
                    )?;
                    tx.execute(
                        "INSERT INTO thumbs
                           (image_id, size_px, src_size, src_mtime, source, width, height,
                            bytes, data, last_access)
                         VALUES (?1, 256, 1, 1, 'embedded', 1, 1, 1024, zeroblob(1024), 1)",
                        [&id],
                    )?;
                }
                tx.commit()
            })
            .expect("seed thumbs");
    }
    if masks > 0 {
        let ai_cache =
            AiResultCache::open(cache_dir.join("ai"), cache_dir.join("index.db"), 1 << 30)
                .expect("ai cache");
        for i in 0..masks {
            ai_cache.store(&[i; 32], &vec![i; 4096]);
        }
    }

    let lock = serde_json::to_vec(&serde_json::json!({
        "schema_version": 1, "generated_by": "test", "models": []
    }))
    .expect("lock");
    let config = AiConfig {
        data_dir: local_data.clone(),
        bundled_dir: root.join("bundled"),
        policy: Policy {
            profile: BuildProfile::Release,
            dev_models: false,
            app_version: "0.1.0".to_owned(),
            bundled_lock: lock,
            pubkeys: Vec::new(),
            today: || "2026-12-28".parse::<Date>(),
        },
        base_url: "https://example.invalid".to_owned(),
        backoff: [Duration::from_millis(1); 3],
    };
    let ai = Arc::new(AiState::new(config, events.clone()).expect("ai"));
    let settings = Arc::new(SettingsStore::load(user_data.join("settings.json")));
    let state = Arc::new(StorageState::with_defaults(StorageDefaults {
        cache_dir,
        models_dir,
        presets_dir,
    }));

    Fixture {
        jobs: JobRegistry::with_sink(events.clone()),
        root,
        local_data,
        user_data,
        library,
        ai,
        settings,
        state,
        events,
    }
}

impl Fixture {
    fn move_ctx(&self, dir: MovableDir, dest: &Path, mode: MoveMode) -> MoveContext {
        MoveContext {
            dir,
            src: self.state.resolve_dir(dir, &self.settings.get()),
            dest: dest.to_string_lossy().into_owned(),
            mode,
            settings: Arc::clone(&self.settings),
            settings_sink: self.events.clone(),
            library: Some(self.library.clone()),
            storage_state: Arc::clone(&self.state),
            jobs: self.jobs.clone(),
        }
    }
}

// TC-INT-SET-009: move cache to a Unicode destination, checkpoint/close/hash index.db,
// lock cache writes during the move (reads still work), update settings, and delete only
// the files that were copied.
#[test]
#[allow(clippy::too_many_lines)]
fn move_cache_unicode_locks_writes_checkpoints_wal_and_deletes_only_copied() {
    let f = fixture("unicode-cache", 32, 25);
    let src = f.local_data.join("cache");
    // Ensure a WAL file has uncheckpointed data right before the move.
    f.library
        .index()
        .write(|c| c.execute("UPDATE folders SET image_count = 99 WHERE id = 'f1'", []))
        .expect("wal write");

    let dest = f.root.join("Ổ D").join("Cache Ảnh").join("Thư mục Đẹp");
    let src_ai_hashes = hash_tree(&src.join("ai"));
    assert_eq!(src_ai_hashes.len(), 25);

    let write_blocked = Arc::new(AtomicBool::new(false));
    let read_ok = Arc::new(AtomicBool::new(false));
    let clear_job_slot: Arc<Mutex<Option<JobId>>> = Arc::new(Mutex::new(None));
    let dropped_stray = Arc::new(AtomicBool::new(false));

    let lib_hook = f.library.clone();
    let state_hook = Arc::clone(&f.state);
    let ai_hook = Arc::clone(&f.ai);
    let jobs_hook = f.jobs.clone();
    let src_hook = src.clone();
    let write_blocked_c = Arc::clone(&write_blocked);
    let read_ok_c = Arc::clone(&read_ok);
    let clear_job_slot_c = Arc::clone(&clear_job_slot);
    let dropped_stray_c = Arc::clone(&dropped_stray);

    let hooks = MoveHooks {
        after_file_copied: Some(Arc::new(move |_rel, idx, _total| {
            if idx == 0 {
                // Writes to index.db must be locked while moving.
                let write_res = lib_hook.index().write(|c| {
                    c.execute("UPDATE folders SET image_count = 123 WHERE id = 'f1'", [])
                });
                if matches!(write_res, Err(IndexError::ReadOnly)) {
                    write_blocked_c.store(true, Ordering::SeqCst);
                }
                // Reads to index.db must continue to work read-only while moving.
                let count: i64 = lib_hook
                    .index()
                    .read(|c| {
                        c.query_row("SELECT image_count FROM folders WHERE id = 'f1'", [], |r| {
                            r.get(0)
                        })
                    })
                    .expect("read-only query during move");
                if count == 99 {
                    read_ok_c.store(true, Ordering::SeqCst);
                }
                // Clear cache must refuse to run while cache writes are locked.
                assert!(state_hook.is_cache_write_locked());
                let clear_job = clear(&state_hook, &lib_hook, &ai_hook, &jobs_hook, ClearKind::All);
                *clear_job_slot_c.lock().expect("clear slot") = Some(clear_job);
                // Drop an uncopied stray file into `src` mid-move; phase 4 must NOT delete it.
                write_file(&src_hook.join("stray-not-copied.txt"), b"keep me");
                dropped_stray_c.store(true, Ordering::SeqCst);
            }
        })),
        ..MoveHooks::default()
    };

    let job_id = start_move_with_hooks(f.move_ctx(MovableDir::Cache, &dest, MoveMode::Move), hooks)
        .expect("start move");
    let done = f.events.wait_done(&job_id);
    assert!(done.summary["copiedFiles"].as_u64().expect("copiedFiles") >= 26);
    assert!(f.events.progress_count(&job_id) >= 1);

    assert!(
        write_blocked.load(Ordering::SeqCst),
        "cache writes were not locked during move"
    );
    assert!(
        read_ok.load(Ordering::SeqCst),
        "read-only query failed during move"
    );
    let clear_job = clear_job_slot
        .lock()
        .expect("clear slot")
        .clone()
        .expect("clear started");
    assert!(
        matches!(
            f.events.wait_terminal(&clear_job),
            JobEvent::Failed(ref err) if err.error.code == ErrorCode::InvalidState
        ),
        "cache clear should fail with E_INVALID_STATE while move holds cache write lock"
    );
    assert!(dropped_stray.load(Ordering::SeqCst));

    // Settings updated and `settings://changed` emitted.
    assert_eq!(
        f.settings.get().paths.cache_dir.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );
    assert_eq!(
        f.events.changed_paths(),
        vec![vec!["/paths/cache_dir".to_owned()]]
    );

    // Destination has all AI cache files and checkpointed index.db.
    assert_eq!(hash_tree(&dest.join("ai")), src_ai_hashes);
    assert!(dest.join("index.db").is_file());

    // Live `Library` now points to `dest/index.db`, retains WAL data, and accepts new writes.
    assert_eq!(f.library.index().path(), dest.join("index.db"));
    let count: i64 = f
        .library
        .index()
        .read(|c| {
            c.query_row("SELECT image_count FROM folders WHERE id = 'f1'", [], |r| {
                r.get(0)
            })
        })
        .expect("read moved db");
    assert_eq!(count, 99);
    assert_eq!(f.library.cache_info().expect("cache_info").thumbs, 32);
    f.library
        .index()
        .write(|c| c.execute("UPDATE folders SET image_count = 100 WHERE id = 'f1'", []))
        .expect("write moved db");

    // Only copied files were deleted from `src`; the stray file remains untouched.
    assert!(!src.join("index.db").exists());
    assert!(!src.join("index.db-wal").exists());
    assert!(!src.join("index.db-shm").exists());
    assert!(hash_tree(&src.join("ai")).is_empty());
    assert_eq!(
        fs::read(src.join("stray-not-copied.txt")).expect("stray preserved"),
        b"keep me"
    );

    // `cache_stats` now reports the moved directory.
    let s = stats(&f.state, &f.library, &f.ai, &f.settings.get(), &f.jobs).expect("stats");
    let thumbs_stat = s
        .iter()
        .find(|c| c.kind == CacheKind::Thumbs)
        .expect("thumbs");
    assert_eq!(thumbs_stat.dir, dest.to_string_lossy());
}

// TC-INT-SET-009: cancelling mid-copy cleans up destination, leaves source intact & usable,
// and does not change settings.
#[test]
fn cancel_mid_copy_restores_source_and_cleans_destination() {
    let f = fixture("cancel", 8, 20);
    let src = f.local_data.join("cache");
    let dest = f.root.join("dest-cancel");
    let ai_before = hash_tree(&src.join("ai"));

    let job_slot: Arc<Mutex<Option<JobId>>> = Arc::new(Mutex::new(None));
    let job_slot_hook = Arc::clone(&job_slot);
    let jobs_hook = f.jobs.clone();
    let cancelled_at: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
    let cancelled_at_hook = Arc::clone(&cancelled_at);
    let seen = Arc::new(AtomicUsize::new(0));
    let seen_hook = Arc::clone(&seen);

    let hooks = MoveHooks {
        after_file_copied: Some(Arc::new(move |_rel, _idx, _total| {
            let n = seen_hook.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 3 {
                // Wait briefly until the caller stores the returned JobId.
                for _ in 0..200 {
                    if let Some(id) = job_slot_hook.lock().expect("slot").clone() {
                        *cancelled_at_hook.lock().expect("time") = Some(Instant::now());
                        let _ = jobs_hook.cancel(&id);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        })),
        ..MoveHooks::default()
    };

    let job_id = start_move_with_hooks(f.move_ctx(MovableDir::Cache, &dest, MoveMode::Move), hooks)
        .expect("start move");
    *job_slot.lock().expect("slot") = Some(job_id.clone());

    let terminal = f.events.wait_terminal(&job_id);
    assert!(
        matches!(terminal, JobEvent::Cancelled(_)),
        "expected Cancelled, got {terminal:?}"
    );
    if let Some(t0) = *cancelled_at.lock().expect("time") {
        assert!(t0.elapsed() <= Duration::from_secs(2), "cancel took > 2s");
    }

    // Destination was newly created and must be completely cleaned up (no partial files).
    assert!(!dest.exists(), "partial destination should be removed");
    // Settings unchanged.
    assert_eq!(f.settings.get().paths.cache_dir, None);
    assert!(f.events.changed_paths().is_empty());
    // Source still intact and `Library` is usable again for reads and writes.
    assert_eq!(hash_tree(&src.join("ai")), ai_before);
    assert_eq!(f.library.cache_info().expect("cache_info").thumbs, 8);
    f.library
        .index()
        .write(|c| c.execute("UPDATE folders SET image_count = 77 WHERE id = 'f1'", []))
        .expect("writable after cancel");
}

// TC-INT-SET-009: pre-existing empty destination stays empty after cancel (no partial files).
#[test]
fn cancel_with_preexisting_empty_dest_leaves_it_empty() {
    let f = fixture("cancel-empty-dest", 2, 10);
    let dest = f.root.join("preexisting-empty");
    fs::create_dir_all(&dest).expect("mkdir");

    let job_slot: Arc<Mutex<Option<JobId>>> = Arc::new(Mutex::new(None));
    let job_slot_hook = Arc::clone(&job_slot);
    let jobs_hook = f.jobs.clone();
    let hooks = MoveHooks {
        after_file_copied: Some(Arc::new(move |_rel, idx, _total| {
            if idx == 1 {
                for _ in 0..200 {
                    if let Some(id) = job_slot_hook.lock().expect("slot").clone() {
                        let _ = jobs_hook.cancel(&id);
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        })),
        ..MoveHooks::default()
    };

    let job_id = start_move_with_hooks(f.move_ctx(MovableDir::Cache, &dest, MoveMode::Move), hooks)
        .expect("start");
    *job_slot.lock().expect("slot") = Some(job_id.clone());

    assert!(matches!(
        f.events.wait_terminal(&job_id),
        JobEvent::Cancelled(_)
    ));
    assert!(dest.is_dir());
    assert!(
        fs::read_dir(&dest).expect("read_dir").next().is_none(),
        "pre-existing destination must be empty after cancel"
    );
}

// TC-INT-SET-009: insufficient disk space (< 1.1x data) fails with E_EXPORT_DISK and leaves no mess.
#[test]
fn insufficient_space_fails_with_export_disk_at_1_1x_margin() {
    let f = fixture("disk-space", 0, 0);
    let models = f.local_data.join("models");
    write_file(&models.join("m1/v1/weights.onnx"), &vec![7u8; 100_000]);
    let dest = f.root.join("tight-drive");
    // Required = 100_000 * 1.1 = 110_000 bytes.
    let hooks_too_small = MoveHooks {
        free_space: Arc::new(|_| Ok(109_999)),
        ..MoveHooks::default()
    };
    let err = start_move_with_hooks(
        f.move_ctx(MovableDir::Models, &dest, MoveMode::Move),
        hooks_too_small,
    )
    .expect_err("must fail E_EXPORT_DISK");
    assert_eq!(err.code, ErrorCode::ExportDisk);
    assert!(
        !dest.exists(),
        "created dest dir must be cleaned up on preflight failure"
    );
    assert_eq!(f.settings.get().paths.models_dir, None);
    assert!(models.join("m1/v1/weights.onnx").is_file());

    // Exactly 110_000 bytes must succeed.
    let hooks_exact = MoveHooks {
        free_space: Arc::new(|_| Ok(110_000)),
        ..MoveHooks::default()
    };
    let job_id = start_move_with_hooks(
        f.move_ctx(MovableDir::Models, &dest, MoveMode::Move),
        hooks_exact,
    )
    .expect("exact 1.1x space succeeds");
    f.events.wait_done(&job_id);
    assert_eq!(
        f.settings.get().paths.models_dir.as_deref(),
        Some(dest.to_string_lossy().as_ref())
    );
    assert!(dest.join("m1/v1/weights.onnx").is_file());
    assert!(!models.join("m1/v1/weights.onnx").exists());
}

// TC-INT-SET-009: full blake3 verification of `index.db` catches silent corruption and rolls back.
#[test]
fn verify_full_blake3_catches_index_db_corruption_and_rolls_back() {
    let f = fixture("verify-corrupt", 6, 4);
    let src = f.local_data.join("cache");
    let dest = f.root.join("corrupt-dest");
    let ai_before = hash_tree(&src.join("ai"));

    let hooks = MoveHooks {
        before_verify: Some(Arc::new(|dest_root| {
            let db = dest_root.join("index.db");
            let mut bytes = fs::read(&db).expect("read copied db");
            let mid = bytes.len() / 2;
            bytes[mid] ^= 0xFF;
            fs::write(&db, bytes).expect("tamper copied db");
        })),
        ..MoveHooks::default()
    };

    let job_id = start_move_with_hooks(f.move_ctx(MovableDir::Cache, &dest, MoveMode::Move), hooks)
        .expect("start");
    let terminal = f.events.wait_terminal(&job_id);
    assert!(
        matches!(terminal, JobEvent::Failed(_)),
        "expected Failed on hash mismatch, got {terminal:?}"
    );
    assert!(!dest.exists(), "corrupted destination must be cleaned up");
    assert_eq!(f.settings.get().paths.cache_dir, None);
    assert_eq!(hash_tree(&src.join("ai")), ai_before);
    assert_eq!(f.library.cache_info().expect("source db intact").thumbs, 6);
}

// TC-INT-SET-009: path validation rejects relative, parent-traversal, same/nested, file,
// non-empty, and unwritable destinations with the contracted error codes.
#[test]
fn validates_destination_paths_and_permissions() {
    let f = fixture("validate", 1, 0);
    let src = f.local_data.join("cache");

    let expect_invalid = |res: Result<JobId, IpcError>, label: &str| {
        let err = res.expect_err(label);
        assert_eq!(err.code, ErrorCode::InvalidArg, "{label}: {err:?}");
        assert_eq!(
            err.params.as_ref().and_then(|p| p.get("path")),
            Some(&ParamValue::Str("dest".to_owned())),
            "{label}: missing path='dest'"
        );
    };

    // Relative path.
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(
                MovableDir::Cache,
                Path::new("relative/cache"),
                MoveMode::Move,
            ),
            MoveHooks::default(),
        ),
        "relative",
    );

    // Parent traversal `..`.
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(
                MovableDir::Cache,
                &f.root.join("a").join("..").join("b"),
                MoveMode::Move,
            ),
            MoveHooks::default(),
        ),
        "parent dir",
    );

    // Equal to source.
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(MovableDir::Cache, &src, MoveMode::Move),
            MoveHooks::default(),
        ),
        "same as source",
    );

    // Inside source.
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(MovableDir::Cache, &src.join("nested"), MoveMode::Move),
            MoveHooks::default(),
        ),
        "inside source",
    );

    // Source inside destination.
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(MovableDir::Cache, &f.local_data, MoveMode::Move),
            MoveHooks::default(),
        ),
        "ancestor of source",
    );

    // Existing regular file.
    let file_dest = f.root.join("not-a-dir.txt");
    write_file(&file_dest, b"x");
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(MovableDir::Cache, &file_dest, MoveMode::Move),
            MoveHooks::default(),
        ),
        "regular file",
    );

    // Existing non-empty directory.
    let non_empty = f.root.join("non-empty");
    write_file(&non_empty.join("existing.txt"), b"x");
    expect_invalid(
        start_move_with_hooks(
            f.move_ctx(MovableDir::Cache, &non_empty, MoveMode::Move),
            MoveHooks::default(),
        ),
        "non-empty dir",
    );

    // Read-only destination -> E_PERMISSION (skip when running as root on Unix).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let ro_dir = f.root.join("readonly");
        fs::create_dir_all(&ro_dir).expect("mkdir");
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).expect("chmod");
        // Probe if current uid bypasses mode bits (root).
        let is_root = fs::File::create(ro_dir.join(".root-check")).is_ok_and(|_| {
            let _ = fs::remove_file(ro_dir.join(".root-check"));
            true
        });
        if !is_root {
            let err = start_move_with_hooks(
                f.move_ctx(MovableDir::Cache, &ro_dir, MoveMode::Move),
                MoveHooks::default(),
            )
            .expect_err("read-only must fail E_PERMISSION");
            assert_eq!(err.code, ErrorCode::Permission);
        }
        let _ = fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o755));
    }
}

// TC-INT-SET-009: presets move preserves user/packs layout, and start_fresh switches without
// copying old data while cleaning up old cache files.
#[test]
fn move_presets_and_start_fresh_cache() {
    let f = fixture("presets-and-fresh", 5, 3);
    let presets_src = f.user_data.join("presets");
    write_file(
        &presets_src.join("user/my-look.literaw-preset.json"),
        b"{\"id\":\"u1\"}",
    );
    write_file(
        &presets_src.join("packs/p1/look.literaw-preset.json"),
        b"{\"id\":\"p1\"}",
    );
    let presets_dest = f.root.join("Presets Mới");
    let expected = hash_tree(&presets_src);

    let job_id = start_move_with_hooks(
        f.move_ctx(MovableDir::Presets, &presets_dest, MoveMode::Move),
        MoveHooks::default(),
    )
    .expect("start presets move");
    f.events.wait_done(&job_id);
    assert_eq!(hash_tree(&presets_dest), expected);
    assert!(hash_tree(&presets_src).is_empty());
    assert_eq!(
        f.settings.get().paths.presets_dir.as_deref(),
        Some(presets_dest.to_string_lossy().as_ref())
    );

    // `start_fresh` for cache switches immediately to an empty index at `dest` and cleans old cache.
    let fresh_dest = f.root.join("Fresh Cache");
    let fresh_job = start_move_with_hooks(
        f.move_ctx(MovableDir::Cache, &fresh_dest, MoveMode::StartFresh),
        MoveHooks::default(),
    )
    .expect("start fresh");
    let done = f.events.wait_done(&fresh_job);
    assert_eq!(done.summary["copiedFiles"], 0);
    assert_eq!(
        f.settings.get().paths.cache_dir.as_deref(),
        Some(fresh_dest.to_string_lossy().as_ref())
    );
    assert_eq!(f.library.index().path(), fresh_dest.join("index.db"));
    assert_eq!(f.library.cache_info().expect("fresh db").thumbs, 0);
    assert!(!f.local_data.join("cache/index.db").exists());
}

// TC-INT-SET-009: a second concurrent move returns E_INVALID_STATE; symlinks in source are not followed.
#[test]
fn concurrent_move_rejected_and_symlinks_not_followed() {
    let f = fixture("concurrent", 1, 2);
    let src = f.local_data.join("cache");
    let outside = f.root.join("outside-secret");
    write_file(&outside.join("photo.arw"), b"precious raw");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, src.join("link-out")).expect("symlink");

    let dest1 = f.root.join("dest-one");
    let dest2 = f.root.join("dest-two");
    let dest2_hook = dest2.clone();
    let state_hook = Arc::clone(&f.state);
    let settings_hook = Arc::clone(&f.settings);
    let events_hook = f.events.clone();
    let lib_hook = f.library.clone();
    let jobs_hook = f.jobs.clone();
    let concurrent_rejected = Arc::new(AtomicBool::new(false));
    let concurrent_rejected_c = Arc::clone(&concurrent_rejected);

    let hooks = MoveHooks {
        after_file_copied: Some(Arc::new(move |_rel, idx, _total| {
            if idx == 0 {
                let res = start_move_with_hooks(
                    MoveContext {
                        dir: MovableDir::Models,
                        src: state_hook.resolve_dir(MovableDir::Models, &settings_hook.get()),
                        dest: dest2_hook.to_string_lossy().into_owned(),
                        mode: MoveMode::Move,
                        settings: Arc::clone(&settings_hook),
                        settings_sink: events_hook.clone(),
                        library: Some(lib_hook.clone()),
                        storage_state: Arc::clone(&state_hook),
                        jobs: jobs_hook.clone(),
                    },
                    MoveHooks::default(),
                );
                if matches!(res, Err(e) if e.code == ErrorCode::InvalidState) {
                    concurrent_rejected_c.store(true, Ordering::SeqCst);
                }
            }
        })),
        ..MoveHooks::default()
    };

    let job_id =
        start_move_with_hooks(f.move_ctx(MovableDir::Cache, &dest1, MoveMode::Move), hooks)
            .expect("start");
    f.events.wait_done(&job_id);
    assert!(
        concurrent_rejected.load(Ordering::SeqCst),
        "concurrent move should be rejected with E_INVALID_STATE"
    );
    assert!(!dest2.exists());
    // Target of symlink outside cache must never be copied or deleted.
    assert!(!dest1.join("link-out").exists());
    assert_eq!(
        fs::read(outside.join("photo.arw")).expect("outside intact"),
        b"precious raw"
    );
}

// TC-INT-SET-009: mid-copy I/O failure (e.g. disconnected network/USB share) rolls back cleanly,
// and moving a directory that does not exist yet still switches settings cleanly.
#[test]
fn mid_copy_io_error_rolls_back_and_missing_source_switches() {
    let f = fixture("io-fail", 3, 5);
    let models_src = f.local_data.join("models");
    write_file(&models_src.join("a.bin"), b"alpha");
    write_file(&models_src.join("b.bin"), b"bravo");
    let dest = f.root.join("share-drop");

    // Simulate a broken write/read mid-copy by removing the next source file's copy target
    // or making a destination path a directory so renaming fails with an I/O error.
    let dest_hook = dest.clone();
    let hooks = MoveHooks {
        after_file_copied: Some(Arc::new(move |_rel, idx, _total| {
            if idx == 0 {
                // Occupy `dest/b.bin` with a directory so renaming `.tmp` -> `b.bin` fails on all OSes.
                let _ = fs::create_dir_all(dest_hook.join("b.bin/blocker"));
            }
        })),
        ..MoveHooks::default()
    };

    let job_id =
        start_move_with_hooks(f.move_ctx(MovableDir::Models, &dest, MoveMode::Move), hooks)
            .expect("start");
    assert!(matches!(
        f.events.wait_terminal(&job_id),
        JobEvent::Failed(_)
    ));
    // Source files and settings must be completely untouched; copied `a.bin` cleaned from dest.
    assert!(!dest.join("a.bin").exists());
    assert_eq!(
        fs::read(models_src.join("a.bin")).expect("a intact"),
        b"alpha"
    );
    assert_eq!(
        fs::read(models_src.join("b.bin")).expect("b intact"),
        b"bravo"
    );
    assert_eq!(f.settings.get().paths.models_dir, None);

    // Moving a nonexistent source directory (e.g. user never saved presets yet) succeeds cleanly.
    let presets_src = f.user_data.join("presets");
    let _ = fs::remove_dir_all(&presets_src);
    let empty_dest = f.root.join("New Presets");
    let job_id2 = start_move_with_hooks(
        f.move_ctx(MovableDir::Presets, &empty_dest, MoveMode::Move),
        MoveHooks::default(),
    )
    .expect("start nonexistent src");
    let done = f.events.wait_done(&job_id2);
    assert_eq!(done.summary["copiedFiles"], 0);
    assert!(empty_dest.is_dir());
    assert_eq!(
        f.settings.get().paths.presets_dir.as_deref(),
        Some(empty_dest.to_string_lossy().as_ref())
    );
}
