#![allow(clippy::unwrap_used)]
//! TC-UNIT-LOG-008 (directive; verbose 24 h with fake clock), TC-UNIT-LOG-011 (`logs_dir` optional).
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use literaw_telemetry::init::{LogOptions, build_subscriber, resolve_logs_dir};
use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::Clock;
use tracing::subscriber::with_default;

struct FakeClock(Mutex<SystemTime>);

impl FakeClock {
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000),
        )))
    }
    fn advance(&self, d: Duration) {
        *self.0.lock().unwrap() += d;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

fn opts(dir: &Path, directive: Option<&str>, clock: Arc<FakeClock>) -> LogOptions {
    LogOptions {
        logs_dir: dir.to_path_buf(),
        directive: directive.map(str::to_owned),
        console: false,
        clock,
        redactor: Redactor::new([0; 16], None),
    }
}

/// Concatenate every file in `dir` (the writer rotates, so there may be several).
fn read_all(dir: &Path) -> String {
    let mut out = String::new();
    for entry in fs::read_dir(dir).unwrap() {
        out.push_str(&fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    out
}

// TC-UNIT-LOG-008
#[test]
fn directive_gives_trace_only_to_literaw_core() {
    let dir = tempfile::tempdir().unwrap();
    let (sub, handle) = build_subscriber(opts(
        dir.path(),
        Some("literaw_core=trace"),
        FakeClock::new(),
    ))
    .unwrap();
    with_default(sub, || {
        tracing::trace!(target: "literaw_core::decode", "core-trace-marker");
        tracing::trace!(target: "literaw_gpu", "gpu-trace-marker");
        tracing::info!(target: "literaw_gpu", "gpu-info-marker");
    });
    // Dropping the handle drops the last queue owner, which drains the writer thread.
    drop(handle);
    let text = read_all(dir.path());
    assert!(text.contains("core-trace-marker"), "{text}");
    assert!(!text.contains("gpu-trace-marker"), "{text}");
    assert!(text.contains("gpu-info-marker"), "{text}");
}

// TC-UNIT-LOG-008
#[test]
fn verbose_reverts_to_info_after_24_hours() {
    let dir = tempfile::tempdir().unwrap();
    let clock = FakeClock::new();
    let (sub, handle) = build_subscriber(opts(dir.path(), None, Arc::clone(&clock))).unwrap();
    with_default(sub, || {
        assert_eq!(handle.current_directive(), "info");
        handle.set_verbose().unwrap();
        assert_eq!(handle.current_directive(), "debug");
        clock.advance(Duration::from_secs(24 * 3600 - 1));
        handle.tick().unwrap();
        assert_eq!(handle.current_directive(), "debug");
        clock.advance(Duration::from_secs(1));
        handle.tick().unwrap();
        assert_eq!(handle.current_directive(), "info");
    });
}

// TC-UNIT-LOG-011
#[test]
fn logs_dir_uses_configured_path_else_local_app_data_default() {
    let custom = PathBuf::from("/custom/logs");
    assert_eq!(
        resolve_logs_dir(Some(&custom), Some(Path::new("/lad"))),
        custom
    );
    assert_eq!(
        resolve_logs_dir(None, Some(Path::new("/lad"))),
        Path::new("/lad/LiteRAW/logs")
    );
    assert!(resolve_logs_dir(None, None).ends_with("LiteRAW/logs"));
}

// TC-UNIT-LOG-011
#[test]
fn log_files_land_in_configured_logs_dir() {
    let dir = tempfile::tempdir().unwrap();
    let (sub, handle) = build_subscriber(opts(dir.path(), None, FakeClock::new())).unwrap();
    with_default(sub, || tracing::info!("logs-dir-marker"));
    drop(handle);
    assert!(read_all(dir.path()).contains("logs-dir-marker"));
}
