//! `DiagnosticsBundle` (SPEC-F06 T-F06-10, REQ-F06-13/14, AC-F06-09): TC-INT-LOG-004, -005.
#![allow(clippy::case_sensitive_file_extension_comparisons, clippy::unwrap_used)] // tests: exact-case names
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Instant, SystemTime};

use literaw_telemetry::bundle::{BundleInput, MAX_BUNDLE_BYTES, create, preview};
use literaw_telemetry::redact::Redactor;
use serde_json::{Value, json};

const SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-F06-logging-crash-diagnostics/contracts/diagnostics-manifest.schema.json"
);
const SECRETS: &[&str] = &[
    "minhnguyen",
    "Chị Lan",
    "Cưới",
    "khach",
    "lan@example.com",
    "192.168.1.5",
];

fn input(root: &Path, include_minidump: bool) -> BundleInput {
    BundleInput {
        logs_dir: root.join("logs"),
        crash_dir: root.join("crash"),
        app_version: "1.0.0".into(),
        system: json!({ "os": "windows", "gpu_driver": "31.0.15.5222" }),
        settings: json!({
            "paths": { "cache_dir": r"D:\khach\Cưới\Chị Lan", "logs_dir": "/home/minhnguyen/khach" },
            "license": { "key": "SECRET-KEY" },
        }),
        redactor: Redactor::new([7; 16], Some("minhnguyen".into())),
        include_minidump,
    }
}

fn seed(root: &Path) {
    let (logs, crash) = (root.join("logs"), root.join("crash"));
    fs::create_dir_all(&logs).unwrap();
    fs::create_dir_all(&crash).unwrap();
    // Unredacted on purpose: the second pass alone must clean it.
    let line = json!({ "msg": r"open C:\Users\minhnguyen\khach\a.ARW", "fields": {
        "file": r"C:\Users\minhnguyen\Pictures\Cưới\Chị Lan.ARW",
        "mail": "lan@example.com", "ip": "192.168.1.5", "nas": r"\\nas01\khach\x.NEF",
    }});
    for n in 1..=9 {
        let name = format!("literaw-20261201-{n}.jsonl");
        // The second line is not valid JSON, as when layer 2 cut an escape.
        let text = format!("{line}\n{{\"msg\":\"~\\<h:00000000> lan@example.com\"}}\n");
        fs::write(logs.join(name), text).unwrap();
    }
    for id in ["20261201T000000Z-aaaaaa", "20261201T000001Z-bbbbbb"] {
        let report = json!({ "id": id, "panic": { "message": r"bad D:\khach\b.CR3" } });
        fs::write(crash.join(format!("{id}-panic.json")), report.to_string()).unwrap();
    }
    fs::write(crash.join("20261201T000002Z-cccccc.dmp"), b"MDMP\0\0").unwrap();
    fs::write(crash.join("20261201T000002Z-cccccc.dmp.json"), "{}").unwrap();
    // Things that must never be packed.
    for name in ["photo.ARW", "a.literaw.json", "app.lic", "ledger.json"] {
        fs::write(crash.join(name), "x").unwrap();
        fs::write(logs.join(name), "x").unwrap();
    }
}

fn unzip(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            (f.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

// TC-INT-LOG-004
#[test]
fn bundle_lists_its_content_and_holds_no_pii() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let out = tempfile::tempdir().unwrap();
    let path = create(&input(dir.path(), false), out.path(), SystemTime::now()).unwrap();
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("literaw-diagnostics-") && name.ends_with(".zip"));

    let files = unzip(&path);
    let manifest: Value =
        serde_json::from_slice(&files.iter().find(|(n, _)| n == "manifest.json").unwrap().1)
            .unwrap();
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    assert!(jsonschema::is_valid(&schema, &manifest), "{manifest}");

    let mut listed: Vec<&str> = manifest["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["path"].as_str().unwrap())
        .collect();
    listed.push("manifest.json");
    listed.sort_unstable();
    let mut packed: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    packed.sort_unstable();
    assert_eq!(packed, listed);

    // 7 newest logs, 2 panic reports, system, settings, manifest.
    assert_eq!(packed.len(), 12, "{packed:?}");
    assert!(packed.contains(&"logs/literaw-20261201-9.jsonl"));
    assert!(!packed.contains(&"logs/literaw-20261201-2.jsonl"));
    for (name, bytes) in &files {
        let text = String::from_utf8(bytes.clone()).unwrap();
        for secret in SECRETS.iter().chain(&["SECRET-KEY"]) {
            assert!(!text.contains(secret), "{secret} in {name}: {text}");
        }
        for line in text.lines().filter(|_| name.ends_with(".jsonl")) {
            serde_json::from_str::<Value>(line).unwrap();
        }
    }
    let system = &files.iter().find(|(n, _)| n == "system.json").unwrap().1;
    assert!(String::from_utf8_lossy(system).contains("31.0.15.5222"));

    // The preview shows the same files, with text.
    let items = preview(&input(dir.path(), false), SystemTime::now()).unwrap();
    let mut shown: Vec<&str> = items.iter().map(|i| i.path_in_zip.as_str()).collect();
    shown.sort_unstable();
    assert_eq!(shown, packed);
    assert!(items.iter().all(|i| i.text_preview.is_some()));
}

// TC-INT-LOG-004: the minidump is opt-in.
#[test]
fn minidump_only_when_ticked() {
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let out = tempfile::tempdir().unwrap();
    let with = unzip(&create(&input(dir.path(), true), out.path(), SystemTime::now()).unwrap());
    assert!(
        with.iter()
            .any(|(n, b)| n.ends_with(".dmp") && b == b"MDMP\0\0")
    );
    // A second bundle in the same second never overwrites the first.
    let now = SystemTime::now();
    let a = create(&input(dir.path(), false), out.path(), now).unwrap();
    let b = create(&input(dir.path(), false), out.path(), now).unwrap();
    assert_ne!(a, b);
    assert!(unzip(&a).iter().all(|(n, _)| !n.contains(".dmp")));
}

// TC-INT-LOG-005
#[test]
fn bundle_stays_under_the_size_and_time_budget() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("logs");
    fs::create_dir_all(&logs).unwrap();
    let line = format!(
        "{}\n",
        json!({ "ts": "2026-12-01T00:00:00Z", "level": "INFO", "msg": "render done ".repeat(20) })
    );
    let full = line.repeat(10 * 1024 * 1024 / line.len());
    for n in 1..=7 {
        fs::write(logs.join(format!("literaw-20261201-{n}.jsonl")), &full).unwrap();
    }
    let out = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let path = create(&input(dir.path(), false), out.path(), SystemTime::now()).unwrap();
    let took = started.elapsed();

    let files = unzip(&path);
    let total: usize = files.iter().map(|(_, b)| b.len()).sum();
    assert!(total as u64 <= MAX_BUNDLE_BYTES, "{total}");
    assert!(fs::metadata(&path).unwrap().len() <= MAX_BUNDLE_BYTES);
    // Oldest cut first: the newest file is whole, the next one keeps its last lines.
    let log = |n: u32| {
        files
            .iter()
            .find(|(name, _)| *name == format!("logs/literaw-20261201-{n}.jsonl"))
    };
    let (newest, cut) = (log(7).unwrap(), log(6).unwrap());
    assert!(cut.1.len() < newest.1.len());
    assert!(total as u64 > MAX_BUNDLE_BYTES - 128 * 1024, "{total}");
    assert!(cut.1.starts_with(b"{") && cut.1.ends_with(b"}\n"));
    assert!(log(5).is_none());
    // Debug builds are too slow to time; the limit is checked in release.
    if !cfg!(debug_assertions) {
        assert!(took.as_secs() < 5, "{took:?}");
    }
    eprintln!("bundle of {total} bytes in {took:?}");
}
