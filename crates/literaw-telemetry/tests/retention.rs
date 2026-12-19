#![allow(clippy::unwrap_used)]
// TC-UNIT-LOG-007: Startup retention cleanup for logs (REQ-F06-01) and crash reports (REQ-F06-17).
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use literaw_telemetry::retention::{RetentionPolicy, cleanup_on_startup};
use tempfile::tempdir;

const DAY: u64 = 86_400;

/// Fixed "now": 2026-06-15 12:00:00 UTC.
fn fixed_now() -> SystemTime {
    UNIX_EPOCH + Duration::from_hours(494_868)
}

fn write_with_mtime(path: &Path, content: &str, mtime: SystemTime) {
    fs::write(path, content).unwrap();
    let f = File::options().write(true).open(path).unwrap();
    f.set_modified(mtime).unwrap();
}

// TC-UNIT-LOG-007
#[test]
fn crash_retention_keeps_10_newest_and_preserves_ledger() {
    let tmp = tempdir().unwrap();
    let logs = tmp.path().join("logs");
    let crashes = tmp.path().join("crash");
    fs::create_dir_all(&logs).unwrap();
    fs::create_dir_all(&crashes).unwrap();

    // Fixed "now": 2026-06-15 12:00:00 UTC
    let now = fixed_now();

    // 12 crash reports: 10 panic reports + 2 native (.dmp + .dmp.json pairs).
    // Oldest two are idx 0 (panic) and idx 1 (native pair).
    for i in 0..12u64 {
        let mtime = now - Duration::from_secs((12 - i) * 3600);
        if i == 1 || i == 11 {
            write_with_mtime(&crashes.join(format!("c{i:02}.dmp")), "dmp", mtime);
            write_with_mtime(&crashes.join(format!("c{i:02}.dmp.json")), "{}", mtime);
        } else {
            write_with_mtime(&crashes.join(format!("c{i:02}-panic.json")), "{}", mtime);
        }
    }
    // Non-crash file that must never be deleted.
    write_with_mtime(
        &crashes.join("ledger.json"),
        "{}",
        now - Duration::from_secs(90 * DAY),
    );

    let report = cleanup_on_startup(&logs, &crashes, &RetentionPolicy::default(), now);
    assert_eq!(report.logs_removed, 0);
    assert_eq!(report.crashes_removed, 2);

    // Oldest two removed (including both .dmp and .dmp.json for c01).
    assert!(!crashes.join("c00-panic.json").exists());
    assert!(!crashes.join("c01.dmp").exists());
    assert!(!crashes.join("c01.dmp.json").exists());

    // Newest 10 kept (c02..c11).
    for i in 2..12u64 {
        if i == 11 {
            assert!(crashes.join("c11.dmp").exists());
            assert!(crashes.join("c11.dmp.json").exists());
        } else {
            assert!(crashes.join(format!("c{i:02}-panic.json")).exists());
        }
    }
    assert!(crashes.join("ledger.json").exists());
}

// TC-UNIT-LOG-007
#[test]
fn crash_retention_removes_reports_older_than_30_days() {
    let tmp = tempdir().unwrap();
    let logs = tmp.path().join("logs");
    let crashes = tmp.path().join("crash");
    fs::create_dir_all(&crashes).unwrap();

    let now = fixed_now();
    write_with_mtime(
        &crashes.join("old-panic.json"),
        "{}",
        now - Duration::from_secs(31 * DAY),
    );
    write_with_mtime(
        &crashes.join("old-native.dmp"),
        "dmp",
        now - Duration::from_secs(35 * DAY),
    );
    write_with_mtime(
        &crashes.join("old-native.dmp.json"),
        "{}",
        now - Duration::from_secs(35 * DAY),
    );
    write_with_mtime(
        &crashes.join("edge-panic.json"),
        "{}",
        now - Duration::from_secs(30 * DAY),
    );
    write_with_mtime(
        &crashes.join("fresh-panic.json"),
        "{}",
        now - Duration::from_secs(2 * DAY),
    );

    let report = cleanup_on_startup(&logs, &crashes, &RetentionPolicy::default(), now);
    assert_eq!(report.crashes_removed, 2);
    assert!(!crashes.join("old-panic.json").exists());
    assert!(!crashes.join("old-native.dmp").exists());
    assert!(!crashes.join("old-native.dmp.json").exists());
    assert!(crashes.join("edge-panic.json").exists());
    assert!(crashes.join("fresh-panic.json").exists());
}

// TC-UNIT-LOG-007
#[test]
fn log_retention_enforces_7_files_and_7_days_and_ignores_other_files() {
    let tmp = tempdir().unwrap();
    let logs = tmp.path().join("logs");
    let crashes = tmp.path().join("crash");
    fs::create_dir_all(&logs).unwrap();

    // 2026-06-15 12:00:00 UTC
    let now = fixed_now();

    // 1 expired log (> 7 days old: 2026-06-07 is 8 days before 2026-06-15).
    fs::write(logs.join("literaw-20260607-1.jsonl"), "{}\n").unwrap();
    // 1 boundary log (exactly 7 days old: 2026-06-08) + 8 newer logs = 9 within age limit.
    fs::write(logs.join("literaw-20260608-1.jsonl"), "{}\n").unwrap();
    for n in 1..=8u32 {
        fs::write(logs.join(format!("literaw-20260615-{n}.jsonl")), "{}\n").unwrap();
    }
    // Unrelated file must stay.
    fs::write(logs.join("notes.txt"), "keep").unwrap();

    let report = cleanup_on_startup(&logs, &crashes, &RetentionPolicy::default(), now);
    // Removed: 20260607-1 (expired), 20260608-1 (count), 20260615-1 (count) = 3.
    assert_eq!(report.logs_removed, 3);
    assert!(!logs.join("literaw-20260607-1.jsonl").exists());
    assert!(!logs.join("literaw-20260608-1.jsonl").exists());
    assert!(!logs.join("literaw-20260615-1.jsonl").exists());
    for n in 2..=8u32 {
        assert!(logs.join(format!("literaw-20260615-{n}.jsonl")).exists());
    }
    assert!(logs.join("notes.txt").exists());
}

// TC-UNIT-LOG-007
#[test]
fn missing_directories_are_handled_gracefully() {
    let tmp = tempdir().unwrap();
    let logs = tmp.path().join("no-logs");
    let crashes = tmp.path().join("no-crash");
    let now = fixed_now();

    let report = cleanup_on_startup(&logs, &crashes, &RetentionPolicy::default(), now);
    assert_eq!(report.logs_removed, 0);
    assert_eq!(report.crashes_removed, 0);
}
