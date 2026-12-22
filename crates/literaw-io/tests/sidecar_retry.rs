//! T-P13-07 — retry/backoff and the `unsaved` state (REQ-P13-14, AC-P13-11).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use literaw_io::sidecar::{
    SidecarError, SidecarState, SidecarStatus, SidecarWriter, WriteFailure, WritePolicy,
    sidecar_path, write_atomic,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("literaw-io-retry-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Clock = Arc<AtomicU64>;
type Seen = Arc<Mutex<Vec<SidecarStatus>>>;
type Fail = Arc<Mutex<Option<ErrorKind>>>;
type Attempts = Arc<Mutex<Vec<u64>>>;

fn doc(n: u64) -> Arc<Vec<u8>> {
    Arc::new(format!("{{\"n\":{n}}}\n").into_bytes())
}

fn watch(w: &SidecarWriter, image: &Path) -> Seen {
    let seen: Seen = Arc::default();
    let sink = seen.clone();
    w.watch(
        image,
        Arc::new(move |s: &SidecarStatus| sink.lock().unwrap().push(s.clone())),
    );
    seen.lock().unwrap().clear();
    seen
}

fn states(seen: &Seen) -> Vec<(SidecarState, Option<WriteFailure>)> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|s| (s.state, s.reason))
        .collect()
}

/// Writer on a fake clock whose writes fail with `fail` while it is `Some`; records attempt times.
fn faulty_writer() -> (SidecarWriter, Clock, Fail, Attempts) {
    let ms: Clock = Arc::default();
    let fail: Fail = Arc::default();
    let attempts: Attempts = Arc::default();
    let (now, at, f, log) = (ms.clone(), ms.clone(), fail.clone(), attempts.clone());
    let writer = SidecarWriter::with_write_fn(
        Arc::new(move || Duration::from_millis(now.load(Ordering::SeqCst))),
        Arc::new(move |target: &Path, bytes: &[u8], bak: bool| {
            log.lock().unwrap().push(at.load(Ordering::SeqCst));
            match *f.lock().unwrap() {
                Some(kind) => Err(SidecarError::Write(kind)),
                None => write_atomic(target, bytes, bak),
            }
        }),
    );
    (writer, ms, fail, attempts)
}

fn run_to(w: &SidecarWriter, clock: &Clock, end_ms: u64) {
    let start = clock.load(Ordering::SeqCst);
    for t in (start..=end_ms).step_by(100) {
        clock.store(t, Ordering::SeqCst);
        w.tick();
    }
}

// TC-INT-IO-004: disk full → `unsaved`, backoff 0.5/1/2/4/8 s then 30 s, bytes kept, recovery.
#[test]
fn disk_full_backs_off_keeps_changes_and_recovers() {
    let dir = TempDir::new("full");
    let image = dir.0.join("IMG_0001.RAF");
    let (w, clock, fail, attempts) = faulty_writer();
    let seen = watch(&w, &image);
    *fail.lock().unwrap() = Some(ErrorKind::StorageFull);

    w.submit(&image, doc(1), WritePolicy::Autosave);
    run_to(&w, &clock, 76_500);
    assert_eq!(
        *attempts.lock().unwrap(),
        [1000, 1500, 2500, 4500, 8500, 16_500, 46_500, 76_500]
    );
    assert_eq!(w.state(&image), SidecarState::Unsaved);

    // A new edit while failing stays `unsaved` and does not bypass the backoff.
    w.submit(&image, doc(2), WritePolicy::Autosave);
    run_to(&w, &clock, 80_000);
    assert_eq!(attempts.lock().unwrap().len(), 8);
    assert_eq!(w.state(&image), SidecarState::Unsaved);

    *fail.lock().unwrap() = None;
    run_to(&w, &clock, 106_500);
    assert_eq!(fs::read(sidecar_path(&image)).unwrap(), *doc(2));
    assert_eq!(w.state(&image), SidecarState::Saved);
    // One event per change, not one per attempt.
    assert_eq!(
        states(&seen),
        [
            (SidecarState::Saving, None),
            (SidecarState::Unsaved, Some(WriteFailure::DiskFull)),
            (SidecarState::Saved, None),
        ]
    );
    assert!(seen.lock().unwrap().last().unwrap().saved_at.is_some());
}

// TC-INT-IO-004: share lost → reason `io`; an explicit save (Immediate) retries at once.
#[test]
fn lost_share_reports_io_and_immediate_save_retries_now() {
    let dir = TempDir::new("share");
    let share = dir.0.join("nas");
    let image = share.join("IMG_0001.RAF");
    let (w, clock, _fail, attempts) = faulty_writer();
    let seen = watch(&w, &image);

    w.submit(&image, doc(1), WritePolicy::Immediate);
    w.tick();
    assert_eq!(w.state(&image), SidecarState::Unsaved);
    assert_eq!(
        states(&seen).last(),
        Some(&(SidecarState::Unsaved, Some(WriteFailure::Io)))
    );

    fs::create_dir_all(&share).unwrap();
    clock.store(100, Ordering::SeqCst);
    w.submit(&image, doc(1), WritePolicy::Immediate);
    w.tick();
    assert_eq!(attempts.lock().unwrap().len(), 2);
    assert_eq!(w.state(&image), SidecarState::Saved);
}

// TC-INT-IO-004: read-only directory → reason `permission`, `E_SIDECAR_WRITE` from flush.
#[cfg(unix)]
#[test]
fn read_only_dir_reports_permission() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("ro");
    let image = dir.0.join("IMG_0001.RAF");
    let mode = |m| fs::set_permissions(&dir.0, fs::Permissions::from_mode(m)).unwrap();
    let (w, ..) = faulty_writer();
    let seen = watch(&w, &image);
    mode(0o500);
    // Root ignores directory permissions; nothing to simulate then.
    if fs::write(dir.0.join("probe"), b"x").is_ok() {
        mode(0o700);
        return;
    }

    w.submit(&image, doc(1), WritePolicy::Autosave);
    let res = w.flush(&image, Duration::from_secs(1));
    assert!(matches!(
        res,
        Err(SidecarError::Write(ErrorKind::PermissionDenied))
    ));
    assert_eq!(
        states(&seen).last(),
        Some(&(SidecarState::Unsaved, Some(WriteFailure::Permission)))
    );

    mode(0o700);
    w.flush(&image, Duration::from_secs(1)).unwrap();
    assert_eq!(fs::read(sidecar_path(&image)).unwrap(), *doc(1));
    assert_eq!(w.state(&image), SidecarState::Saved);
}
