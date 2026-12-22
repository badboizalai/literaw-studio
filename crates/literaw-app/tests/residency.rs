//! T-P11-08 — session residency and idle trim (REQ-P11-12, -26; AC-P11-10).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::close::close_session;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::residency::{Residency, SessionBuffers, SessionResidency};
use literaw_core::graph::{
    CacheBudget, CacheEntry, CacheKey, CachePayload, MemoryNodeCache, NodeCache, NodeId, Roi,
};
use literaw_core::memory::MemoryBudget;
use literaw_core::params::SourceKind;
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_io::sidecar::{SidecarError, SidecarWriter, SourceInfo, sidecar_path};
use serde_json::{Value, json};

const MB: u64 = 1 << 20;

/// Stands in for the render side: one pyramid per session.
#[derive(Default, Clone)]
struct Buffers {
    pyramids: Arc<Mutex<BTreeMap<String, PreviewPyramid>>>,
    trims: Arc<Mutex<u32>>,
}

impl SessionBuffers for Buffers {
    fn release(&mut self, session_id: &str) {
        if let Some(pyramid) = self.pyramids.lock().unwrap().get_mut(session_id) {
            pyramid.trim(4);
        }
    }

    fn trim(&mut self) {
        self.pyramids.lock().unwrap().clear();
        *self.trims.lock().unwrap() += 1;
    }
}

struct Fixture {
    dir: PathBuf,
    sessions: Arc<SessionRegistry>,
    writer: Arc<SidecarWriter>,
    cache: Arc<MemoryNodeCache>,
    buffers: Buffers,
    residency: Residency,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str, max_sessions: u8, writer: SidecarWriter) -> Fixture {
    let dir = std::env::temp_dir().join(format!("literaw-p11-08-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sessions = Arc::new(SessionRegistry::default());
    let writer = Arc::new(writer);
    let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
        gpu_bytes: 1024 * MB,
        cpu_bytes: 512 * MB,
    }));
    let buffers = Buffers::default();
    let budget = MemoryBudget {
        vram_preview: 1024 * MB,
        vram_export_peak: 0,
        ram_working: 800 * MB,
        node_cache_cpu: 512 * MB,
        l0_tile_cache_tiles: 64,
        max_sessions,
    };
    let residency = Residency::new(
        &budget,
        sessions.clone(),
        writer.clone(),
        cache.clone(),
        Box::new(buffers.clone()),
    );
    Fixture {
        dir,
        sessions,
        writer,
        cache,
        buffers,
        residency,
    }
}

impl Fixture {
    fn image(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.RAF"))
    }

    /// Opens `id` with a pyramid and 10 MB of GPU cache, then makes it resident.
    fn open(&mut self, id: &str) -> Vec<String> {
        let request = OpenRequest {
            session_id: id.into(),
            image_id: id.into(),
            image: &self.image(id),
            source: SourceInfo {
                filename: format!("{id}.RAF"),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                1,
            ),
            stamp: "20261223T000000",
        };
        open_session(
            &self.sessions,
            &self.writer,
            request,
            |_| {},
            |_| {},
            |_| {},
        )
        .unwrap();
        let mut pyramid = PreviewPyramid::new(64, 48);
        pyramid
            .build_from(
                1,
                &LinearImage {
                    w: 32,
                    h: 24,
                    data: vec![Default::default(); 32 * 24],
                },
            )
            .unwrap();
        self.buffers
            .pyramids
            .lock()
            .unwrap()
            .insert(id.into(), pyramid);
        let mut key = [0; 32];
        key[..id.len()].copy_from_slice(id.as_bytes());
        self.cache
            .insert(
                CacheKey(key),
                CacheEntry::new(
                    CachePayload::Gpu(Arc::new(())),
                    10 * MB,
                    NodeId("N04"),
                    2,
                    id.into(),
                ),
            )
            .unwrap();
        self.residency.on_open(id)
    }

    fn levels(&self, id: &str) -> Vec<u8> {
        let pyramids = self.buffers.pyramids.lock().unwrap();
        (1..=4).filter(|&l| pyramids[id].has_level(l)).collect()
    }

    fn release(&mut self, ids: &[String]) {
        for id in ids {
            self.residency.release_gpu(id);
        }
    }
}

fn saved_shadows(image: &Path) -> Value {
    let doc: Value = serde_json::from_slice(&std::fs::read(sidecar_path(image)).unwrap()).unwrap();
    doc["params"]["tone"]["shadows"].clone()
}

// TC-INT-PYR-006: the third image of two resident ones autosaves and releases the least recently
// used; its params and L4 stay (AC-P11-10).
#[test]
fn oldest_session_is_saved_then_released_keeping_params_and_l4() {
    let mut f = fixture("lru", 2, SidecarWriter::start());
    assert!(f.open("s1").is_empty());
    f.sessions
        .get("s1")
        .unwrap()
        .set_params(&json!({"tone": {"shadows": 25}}), None, None)
        .unwrap();
    assert!(f.open("s2").is_empty());

    let out = f.open("s3");
    assert_eq!(out, ["s1"]);
    assert_eq!(saved_shadows(&f.image("s1")), 25, "saved before release");
    let before = f.cache.stats().gpu_bytes;
    f.release(&out);
    assert_eq!(before - f.cache.stats().gpu_bytes, 10 * MB);
    assert_eq!(f.levels("s1"), [4]);
    assert_eq!(f.levels("s2"), [1, 2, 3, 4]);
    let session = f.sessions.get("s1").unwrap();
    assert_eq!(session.params().params.0, json!({"tone": {"shadows": 25}}));
    assert_eq!(session.params().params_version, 1);

    // Going back to it releases the next oldest; `touch` decides which that is.
    f.residency.touch("s2");
    assert_eq!(f.residency.on_open("s1"), ["s3"]);
}

#[test]
fn a_session_that_cannot_be_saved_stays_resident() {
    let writer = SidecarWriter::with_write_fn(
        Arc::new(|| Duration::ZERO),
        Arc::new(|_: &Path, _: &[u8], _| Err(SidecarError::Write(ErrorKind::StorageFull))),
    );
    let mut f = fixture("full", 1, writer);
    f.open("s1");
    f.sessions
        .get("s1")
        .unwrap()
        .set_params(&json!({"vibrance": 3}), None, None)
        .unwrap();
    assert!(f.open("s2").is_empty());
    // s2 has nothing to save, so it goes; s1 still cannot.
    assert_eq!(f.open("s3"), ["s2"]);
}

// REQ-P11-26: 60 s without any session frees the caches, once.
#[test]
fn caches_are_freed_after_60_s_without_a_session() {
    let mut f = fixture("idle", 3, SidecarWriter::start());
    f.open("s1");
    let t0 = Instant::now();
    let at = |s| t0 + Duration::from_secs(s);
    assert!(!f.residency.poll_idle(at(0)));
    assert!(!f.residency.poll_idle(at(100)), "a session is open");

    close_session(&f.sessions, &f.writer, "s1").unwrap();
    assert!(!f.residency.poll_idle(at(101)));
    assert!(!f.residency.poll_idle(at(160)));
    assert!(f.residency.poll_idle(at(161)));
    assert_eq!(f.cache.stats().gpu_bytes, 0);
    assert!(!f.residency.poll_idle(at(300)));
    assert_eq!(*f.buffers.trims.lock().unwrap(), 1);

    // A new image starts the wait over, even if no poll saw it open.
    f.open("s2");
    close_session(&f.sessions, &f.writer, "s2").unwrap();
    assert!(!f.residency.poll_idle(at(400)));
    assert!(f.residency.poll_idle(at(460)));
}
