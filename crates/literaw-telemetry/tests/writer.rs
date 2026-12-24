#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::duration_suboptimal_units,
    clippy::unchecked_time_subtraction,
    clippy::case_sensitive_file_extension_comparisons
)] // tests
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::{
    Clock, LineSink, LogLevel, QUEUE_CAPACITY, QueuedLogger, RETRY_INTERVAL, RotatingJsonWriter,
    SUMMARY_INTERVAL, WriterConfig,
};

struct FakeClock(Mutex<SystemTime>);
impl FakeClock {
    fn new() -> Arc<Self> {
        // 2026-12-18 00:00:00 UTC
        Arc::new(Self(Mutex::new(
            UNIX_EPOCH + Duration::from_secs(1_797_552_000),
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

fn redactor() -> Redactor {
    Redactor::new([1; 16], None)
}

fn logs(dir: &Path) -> Vec<(String, u64)> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().into_string().unwrap(),
                e.metadata().unwrap().len(),
            )
        })
        .collect();
    v.sort();
    v
}

fn line(i: usize) -> String {
    format!(
        r#"{{"level":"INFO","msg":"record {i:06} {}"}}"#,
        "x".repeat(80)
    )
}

// TC-UNIT-LOG-003
#[test]
fn rotates_and_retains_at_most_seven_files_of_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = WriterConfig::new(dir.path().join("logs"));
    cfg.max_file_bytes = 10_000; // scaled-down 10 MB
    let clock = FakeClock::new();
    let mut w = RotatingJsonWriter::new(cfg.clone(), redactor(), clock);
    // 80 "MB" scaled: 8× 10 000 B budget at ~120 B per line, plus margin -> many rotations.
    for i in 0..1_000 {
        w.write_line(LogLevel::Info, &line(i));
    }
    let files = logs(&cfg.dir);
    assert!(files.len() <= 7, "{files:?}");
    assert!(files.len() > 1);
    for (name, size) in &files {
        assert!(
            name.starts_with("literaw-20261218-") && name.ends_with(".jsonl"),
            "{name}"
        );
        assert!(*size <= cfg.max_file_bytes, "{name} {size}");
        let text = fs::read_to_string(cfg.dir.join(name)).unwrap();
        for l in text.lines() {
            serde_json::from_str::<serde_json::Value>(l).unwrap();
        }
    }
    // Newest record survives (file names sort lexically, so scan all files).
    assert!(files.iter().any(|(n, _)| {
        fs::read_to_string(cfg.dir.join(n))
            .unwrap()
            .contains("record 000999")
    }));
}

// TC-UNIT-LOG-003
#[test]
fn prunes_files_older_than_seven_days() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = WriterConfig::new(dir.path().to_path_buf());
    fs::write(dir.path().join("literaw-20261201-1.jsonl"), "{}\n").unwrap();
    fs::write(dir.path().join("literaw-20261212-1.jsonl"), "{}\n").unwrap();
    fs::write(dir.path().join("other.txt"), "keep").unwrap();
    let mut w = RotatingJsonWriter::new(cfg, redactor(), FakeClock::new());
    w.write_line(LogLevel::Info, "{}");
    let names: Vec<_> = logs(dir.path()).into_iter().map(|f| f.0).collect();
    assert_eq!(
        names,
        [
            "literaw-20261212-1.jsonl",
            "literaw-20261218-1.jsonl",
            "other.txt"
        ]
    );
}

// TC-UNIT-LOG-003 (layer-2 redaction before disk)
#[test]
fn redacts_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = RotatingJsonWriter::new(
        WriterConfig::new(dir.path().to_path_buf()),
        redactor(),
        FakeClock::new(),
    );
    w.write_line(LogLevel::Info, r#"{"msg":"mail lan@example.com"}"#);
    let (name, _) = &logs(dir.path())[0];
    let text = fs::read_to_string(dir.path().join(name)).unwrap();
    assert!(!text.contains("lan@example.com"), "{text}");
}

struct SlowSink {
    stall: Duration,
    first: bool,
    written: Arc<Mutex<Vec<String>>>,
}
impl LineSink for SlowSink {
    fn write_line(&mut self, _l: LogLevel, line: &str) {
        if std::mem::take(&mut self.first) {
            std::thread::sleep(self.stall);
        }
        self.written.lock().unwrap().push(line.to_owned());
    }
}

// TC-UNIT-LOG-004
#[test]
fn stalled_disk_never_blocks_callers() {
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = SlowSink {
        stall: Duration::from_secs(2),
        first: true,
        written: Arc::clone(&written),
    };
    let q = QueuedLogger::spawn(sink, FakeClock::new(), QUEUE_CAPACITY).unwrap();
    let lines: Vec<String> = (0..100_000).map(line).collect();
    let mut costs = Vec::with_capacity(lines.len());
    let t0 = Instant::now();
    for l in lines {
        let t = Instant::now();
        q.submit(LogLevel::Info, l);
        costs.push(t.elapsed());
    }
    assert!(t0.elapsed() < Duration::from_secs(1), "caller was blocked");
    costs.sort();
    let p99 = costs[costs.len() * 99 / 100];
    assert!(
        p99 <= Duration::from_micros(if cfg!(debug_assertions) { 50 } else { 5 }),
        "p99 = {p99:?}"
    );
    assert!(q.dropped_count() > 0);
    drop(q);
    assert!(!written.lock().unwrap().is_empty());
}

// TC-UNIT-LOG-004
#[test]
fn full_queue_drops_debug_and_counts() {
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = SlowSink {
        stall: Duration::from_millis(300),
        first: true,
        written,
    };
    let q = QueuedLogger::spawn(sink, FakeClock::new(), 4).unwrap();
    for i in 0..20 {
        q.submit(LogLevel::Debug, line(i));
    }
    assert!(q.dropped_count() >= 14, "{}", q.dropped_count());
}

// TC-UNIT-LOG-004
#[test]
fn emits_dropped_summary_after_a_minute() {
    let written = Arc::new(Mutex::new(Vec::new()));
    let sink = SlowSink {
        stall: Duration::from_millis(200),
        first: true,
        written: Arc::clone(&written),
    };
    let clock = FakeClock::new();
    let q = QueuedLogger::spawn(sink, clock.clone(), 2).unwrap();
    for i in 0..10 {
        q.submit(LogLevel::Debug, line(i));
    }
    let dropped = q.dropped_count();
    assert!(dropped > 0);
    std::thread::sleep(Duration::from_millis(400));
    clock.advance(SUMMARY_INTERVAL + Duration::from_secs(1));
    q.submit(LogLevel::Error, line(99));
    drop(q);
    let w = written.lock().unwrap();
    let s = w
        .iter()
        .find(|l| l.contains("log records dropped"))
        .expect("summary");
    assert!(s.contains(&format!(r#""dropped":{dropped}"#)), "{s}");
    serde_json::from_str::<serde_json::Value>(s).unwrap();
}

// TC-UNIT-LOG-004
#[test]
fn removed_directory_is_recreated_within_30s_without_losing_lines() {
    let dir = tempfile::tempdir().unwrap();
    let logs_dir = dir.path().join("logs");
    let clock = FakeClock::new();
    let mut w = RotatingJsonWriter::new(
        WriterConfig::new(logs_dir.clone()),
        redactor(),
        clock.clone(),
    );
    w.write_line(LogLevel::Info, r#"{"msg":"before"}"#);
    fs::remove_dir_all(&logs_dir).unwrap();

    w.write_line(LogLevel::Info, r#"{"msg":"during"}"#); // must not panic
    assert!(!logs_dir.exists());
    assert_eq!(w.buffered_lines().len(), 1);

    clock.advance(RETRY_INTERVAL - Duration::from_secs(1));
    w.tick();
    assert!(!logs_dir.exists(), "retried too early");

    clock.advance(Duration::from_secs(1));
    w.tick();
    assert!(logs_dir.exists());
    assert!(w.buffered_lines().is_empty());
    let (name, _) = &logs(&logs_dir)[0];
    let text = fs::read_to_string(logs_dir.join(name)).unwrap();
    assert!(text.contains("during"), "{text}");
}

// TC-UNIT-LOG-004
#[test]
fn ring_buffer_keeps_last_1000_lines_when_disk_unusable() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    fs::write(&blocker, "x").unwrap(); // a file where the directory should be
    let mut w = RotatingJsonWriter::new(
        WriterConfig::new(blocker.join("logs")),
        redactor(),
        FakeClock::new(),
    );
    for i in 0..1_500 {
        w.write_line(LogLevel::Info, &line(i));
    }
    let b = w.buffered_lines();
    assert_eq!(b.len(), 1_000);
    assert!(b[0].contains("record 000500"));
    assert!(b[999].contains("record 001499"));
}
