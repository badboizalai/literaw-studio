//! `cache_stats` and `app_clear_cache` (SPEC-U09 T-U09-08): TC-INT-SET-007, TC-INT-SET-008.

#![allow(clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_ai::cache::AiResultCache;
use literaw_ai::registry::Policy;
use literaw_ai::runtime::{BuildProfile, Date};
use literaw_app::ipc::ai::{AiConfig, AiEvent, AiEventSink, AiState};
use literaw_app::ipc::jobs::{JobDone, JobEvent, JobEventSink, JobId, JobKind, JobRegistry};
use literaw_app::ipc::storage::{CacheKind, CacheStat, ClearKind, StorageState, clear, stats};
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_core::settings::Settings;

#[derive(Default)]
struct Recorder(Mutex<Vec<JobEvent>>);

impl LibrarySink for Recorder {
    fn scan_progress(&self, _e: LibScanProgress) {}
    fn changed(&self, _e: LibChanged) {}
}

impl JobEventSink for Recorder {
    fn emit(&self, event: JobEvent) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

impl AiEventSink for Recorder {
    fn emit(&self, _event: AiEvent) {}
}

impl Recorder {
    fn wait_done(&self, id: &JobId) -> JobDone {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            let found = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find_map(|e| match e {
                    JobEvent::Done(d) if d.job_id == *id => Some(d.clone()),
                    _ => None,
                });
            if let Some(done) = found {
                return done;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("job did not finish");
    }

    /// The id of the last job of `kind` seen in the queue.
    fn last_job(&self, kind: JobKind) -> Option<JobId> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .rev()
            .find_map(|e| match e {
                JobEvent::QueueChanged(q) => {
                    q.0.jobs
                        .iter()
                        .find(|j| j.kind == kind)
                        .map(|j| j.job_id.clone())
                }
                _ => None,
            })
    }
}

struct Fixture {
    root: PathBuf,
    data: PathBuf,
    library: Library,
    ai: Arc<AiState>,
    state: Arc<StorageState>,
    jobs: JobRegistry,
    events: Arc<Recorder>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, bytes).expect("write");
}

/// `thumbs` thumbnails of 1 KiB, `masks` AI results and one 3 KiB temp file.
fn fixture(name: &str, thumbs: usize, masks: u8) -> Fixture {
    let root = std::env::temp_dir().join(format!("literaw-cache-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data = root.join("data");
    let events = Arc::new(Recorder::default());
    let library = Library::open(data.join("cache/index.db"), events.clone()).expect("library");
    library
        .index()
        .write(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT INTO folders (id, path, image_count) VALUES ('f1', '/photos', 0)",
                [],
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
    let cache = AiResultCache::open(data.join("cache/ai"), data.join("cache/index.db"), 1 << 30)
        .expect("ai cache");
    for i in 0..masks {
        cache.store(&[i; 32], &[i; 500]);
    }
    write(&data.join("temp/nested/half.tmp"), &[1; 3072]);

    let lock = serde_json::to_vec(&serde_json::json!({
        "schema_version": 1, "generated_by": "test", "models": []
    }))
    .expect("lock");
    let config = AiConfig {
        data_dir: data.clone(),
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
    Fixture {
        jobs: JobRegistry::with_sink(events.clone()),
        state: Arc::default(),
        root,
        data,
        library,
        ai,
        events,
    }
}

impl Fixture {
    fn stats(&self) -> Vec<CacheStat> {
        stats(
            &self.state,
            &self.library,
            &self.ai,
            &Settings::default(),
            &self.jobs,
        )
        .expect("stats")
    }

    fn clear(&self, kind: ClearKind) -> u64 {
        let id = clear(&self.state, &self.library, &self.ai, &self.jobs, kind);
        self.events.wait_done(&id).summary["freedBytes"]
            .as_u64()
            .expect("freedBytes")
    }

    fn scanned(&self) -> Vec<CacheStat> {
        self.stats();
        let id = self.events.last_job(JobKind::CacheScan).expect("scan job");
        self.events.wait_done(&id);
        self.stats()
    }
}

fn of(stats: &[CacheStat], kind: CacheKind) -> &CacheStat {
    stats.iter().find(|s| s.kind == kind).expect("kind")
}

// TC-INT-SET-007: estimates come from the counters before the scan, exact figures after it.
#[test]
fn stats_estimate_then_scan() {
    let f = fixture("stats", 2048, 3);
    // Models are not a cache (DEC-114).
    write(&f.data.join("models/m.onnx"), &vec![0; 4 << 20]);

    let first = f.stats();
    let thumbs = of(&first, CacheKind::Thumbs);
    assert_eq!(
        (thumbs.used_mb, thumbs.items, thumbs.limit_mb),
        (2, 2048, Some(2048))
    );
    let ai = of(&first, CacheKind::Ai);
    assert_eq!((ai.used_mb, ai.items, ai.limit_mb), (1, 3, Some(2048)));
    // No counter for temp files: nothing until the scan has run.
    assert_eq!(of(&first, CacheKind::Temp).items, 0);
    assert_eq!(of(&first, CacheKind::Temp).limit_mb, None);
    assert_eq!(first.len(), 3);

    let scan = f.events.last_job(JobKind::CacheScan).expect("scan job");
    assert_eq!(f.events.wait_done(&scan).summary["kind"], "cache.scan");
    let second = f.stats();
    let temp = of(&second, CacheKind::Temp);
    assert_eq!((temp.used_mb, temp.items), (1, 1));
    assert_eq!(of(&second, CacheKind::Ai).items, 3);
    assert!(of(&second, CacheKind::Temp).dir.ends_with("temp"));
    // Asking again right after `job://done` must not start another scan.
    assert_eq!(f.events.last_job(JobKind::CacheScan), Some(scan));
}

/// Every user file that "clear cache" must leave alone.
fn hashes(root: &Path) -> BTreeMap<PathBuf, blake3::Hash> {
    ["photos", "presets", "data/models", "settings.json"]
        .iter()
        .flat_map(|dir| {
            let path = root.join(dir);
            if path.is_file() {
                return vec![path];
            }
            fs::read_dir(path)
                .expect("dir")
                .map(|e| e.expect("entry").path())
                .collect()
        })
        .map(|p| (p.clone(), blake3::hash(&fs::read(&p).expect("read"))))
        .collect()
}

// TC-INT-SET-008: clearing everything frees the caches and nothing else.
#[test]
fn clear_all_keeps_user_data() {
    let f = fixture("clear", 3000, 50);
    for (name, bytes) in [
        ("photos/a.arw", b"raw".as_slice()),
        ("photos/a.arw.literaw.json", b"{\"sidecar\":1}"),
        ("presets/user.lrpreset", b"preset"),
        ("data/models/m.onnx", b"model"),
        ("settings.json", b"{}"),
    ] {
        write(&f.root.join(name), bytes);
    }
    // A link inside `temp` is removed, its target is not.
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.root.join("photos"), f.data.join("temp/link")).expect("symlink");
    let before = hashes(&f.root);
    assert_eq!(of(&f.scanned(), CacheKind::Temp).items, 1);

    let freed = f.clear(ClearKind::All);
    assert!(freed >= 3000 * 1024 + 3072, "{freed}");
    assert_eq!(hashes(&f.root), before);
    let after = f.scanned();
    assert!(
        after.iter().all(|s| s.items == 0 && s.used_mb == 0),
        "{after:?}"
    );
    assert!(f.data.join("temp").is_dir());
    assert_eq!(f.clear(ClearKind::All), 0);
}

#[test]
fn clear_one_kind_leaves_the_others() {
    let f = fixture("one", 4, 2);
    assert_eq!(f.clear(ClearKind::Temp), 3072);
    let s = f.scanned();
    assert_eq!(
        (of(&s, CacheKind::Thumbs).items, of(&s, CacheKind::Ai).items),
        (4, 2)
    );
    assert_eq!(f.clear(ClearKind::Thumbs), 4 * 1024);
    assert!(f.clear(ClearKind::Ai) > 0);
    assert!(f.scanned().iter().all(|s| s.items == 0));
}
