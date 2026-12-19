//! T-P13-06 — `SidecarWriter`: debounce/max-wait, latest-wins per path, flush on exit.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_io::sidecar::{SidecarState, SidecarWriter, WritePolicy, sidecar_path};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "literaw-io-writer-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fake_clock() -> (Arc<AtomicU64>, Arc<dyn Fn() -> Duration + Send + Sync>) {
    let ms = Arc::new(AtomicU64::new(0));
    let m = ms.clone();
    (
        ms,
        Arc::new(move || Duration::from_millis(m.load(Ordering::SeqCst))),
    )
}

fn doc(n: u64) -> Arc<Vec<u8>> {
    Arc::new(format!("{{\"n\":{n}}}\n").into_bytes())
}

fn read(image: &Path) -> Option<Vec<u8>> {
    fs::read(sidecar_path(image)).ok()
}

/// Steps the fake clock by 10 ms up to `end_ms`, calling `on_step` before each tick;
/// returns the times (ms) at which the sidecar content changed.
fn run(
    w: &SidecarWriter,
    clock: &AtomicU64,
    image: &Path,
    end_ms: u64,
    mut on_step: impl FnMut(u64),
) -> Vec<u64> {
    let mut writes = Vec::new();
    let mut last = read(image);
    for t in (0..=end_ms).step_by(10) {
        clock.store(t, Ordering::SeqCst);
        on_step(t);
        w.tick();
        let now = read(image);
        if now != last {
            writes.push(t);
            last = now;
        }
    }
    writes
}

// TC-UNIT-SIDE-010: debounce 1 s after the last change; max-wait 2 s under continuous changes.
#[test]
fn debounce_and_max_wait_with_fake_clock() {
    let dir = TempDir::new("debounce");
    let image = dir.path().join("IMG_0001.RAF");
    let (clock, f) = fake_clock();
    let w = SidecarWriter::new(f);

    // Patch at t=0, then stop → exactly one write at t=1.0 s (±50 ms).
    let writes = run(&w, &clock, &image, 3000, |t| {
        if t == 0 {
            w.submit(&image, doc(0), WritePolicy::Autosave);
        }
    });
    assert_eq!(writes.len(), 1, "{writes:?}");
    assert!((950..=1050).contains(&writes[0]), "{writes:?}");
    assert_eq!(w.state(&image), SidecarState::Saved);

    // Patch every 100 ms for 5 s → first write at ≤ 2.0 s, and every change is on disk
    // ≤ 2 s after it was made (max-wait counts from the first unsaved change).
    let image = dir.path().join("IMG_0002.RAF");
    let (clock, f) = fake_clock();
    let w = SidecarWriter::new(f);
    let mut n = 0;
    let writes = run(&w, &clock, &image, 7000, |t| {
        if t <= 5000 && t % 100 == 0 {
            n += 1;
            w.submit(&image, doc(n), WritePolicy::Autosave);
        }
    });
    assert!(!writes.is_empty() && writes[0] <= 2000, "{writes:?}");
    for change in (0..=5000).step_by(100) {
        let saved = writes.iter().find(|&&w| w >= change).copied();
        assert!(
            saved.is_some_and(|w| w - change <= 2000),
            "{change}: {writes:?}"
        );
    }
    assert_eq!(read(&image).unwrap(), *doc(n));
}

// TC-UNIT-SIDE-010: identical bytes are not rewritten; Immediate skips the debounce.
#[test]
fn unchanged_bytes_skip_and_immediate_policy() {
    let dir = TempDir::new("skip");
    let image = dir.path().join("a.ARW");
    let (clock, f) = fake_clock();
    let w = SidecarWriter::new(f);

    w.submit(&image, doc(1), WritePolicy::Immediate);
    w.tick();
    assert_eq!(read(&image).unwrap(), *doc(1));

    fs::remove_file(sidecar_path(&image)).unwrap();
    w.submit(&image, doc(1), WritePolicy::Autosave);
    clock.store(5000, Ordering::SeqCst);
    w.tick();
    assert!(read(&image).is_none(), "same bytes must not be rewritten");

    let report = w.flush(&image, Duration::from_millis(200)).unwrap();
    assert!(!report.wrote);
}

// TC-INT-IO-001: 8 threads × 1 000 submits on one image → valid file = last submit.
#[test]
fn eight_threads_same_image_latest_wins() {
    let dir = TempDir::new("race");
    let image = dir.path().join("IMG_8.CR3");
    let w = Arc::new(SidecarWriter::start());
    let last: Arc<Mutex<Arc<Vec<u8>>>> = Arc::new(Mutex::new(Arc::new(Vec::new())));

    let handles: Vec<_> = (0..8u64)
        .map(|t| {
            let (w, image, last) = (w.clone(), image.clone(), last.clone());
            std::thread::spawn(move || {
                for i in 0..1000u64 {
                    let bytes = doc(t * 1000 + i);
                    let policy = if i % 2 == 0 {
                        WritePolicy::Immediate
                    } else {
                        WritePolicy::Autosave
                    };
                    let mut guard = last.lock().unwrap();
                    w.submit(&image, bytes.clone(), policy);
                    *guard = bytes;
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    for (_, res) in w.flush_all(Duration::from_secs(5)) {
        res.unwrap();
    }
    let on_disk = read(&image).unwrap();
    serde_json::from_slice::<serde_json::Value>(&on_disk).unwrap();
    assert_eq!(on_disk, **last.lock().unwrap());
}

// TC-INT-IO-016: 3 sessions with unsaved changes → flush_all on exit writes all within 1 s.
#[test]
fn flush_all_on_exit_writes_every_session() {
    let dir = TempDir::new("exit");
    let w = SidecarWriter::start();
    let images: Vec<_> = (0..3)
        .map(|i| dir.path().join(format!("IMG_{i}.NEF")))
        .collect();
    for (i, image) in images.iter().enumerate() {
        w.submit(image, doc(i as u64), WritePolicy::Autosave);
        assert_eq!(w.state(image), SidecarState::Saving);
    }

    let start = Instant::now();
    let results = w.flush_all(Duration::from_secs(1));
    assert!(start.elapsed() <= Duration::from_secs(1));
    assert_eq!(results.len(), 3);
    for (_, res) in results {
        assert!(res.unwrap().wrote);
    }
    for (i, image) in images.iter().enumerate() {
        assert_eq!(read(image).unwrap(), *doc(i as u64));
        assert_eq!(w.state(image), SidecarState::Saved);
    }
}
