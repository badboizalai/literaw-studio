#![allow(clippy::unwrap_used, clippy::expect_used)] // tests
use std::fs;
use std::sync::Arc;

use literaw_telemetry::panic::{PanicContext, SystemSummary, install_panic_hook};
use literaw_telemetry::redact::Redactor;
use regex::Regex;
use serde_json::Value;

const SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-F06-logging-crash-diagnostics/contracts/crash-report.schema.json"
);

fn sys() -> SystemSummary {
    SystemSummary {
        app_version: "0.1.0".into(),
        build: "abc1234".into(),
        api_version: "1".into(),
        safe_mode: false,
        os: "Windows 11".into(),
        cpu: "Test CPU".into(),
        ram_bucket_gb: 16,
        gpu: Some("Test GPU".into()),
        gpu_driver: Some("1.2.3.4".into()),
        backend: Some("vulkan".into()),
        locale: "vi-VN".into(),
    }
}

// TC-UNIT-LOG-005: panic in a side thread -> schema-valid file, PII scan = 0, unwinding continues.
#[test]
fn tc_unit_log_005_panic_in_worker_thread_writes_valid_redacted_report() {
    let dir = tempfile::tempdir().unwrap();
    let crash_dir = dir.path().join("crash");
    let redactor = Redactor::new([7; 16], Some("minhnguyen".into()));
    let recent: Vec<String> = (0..80)
        .map(|i| format!("line {i} opened /home/minh/anh/a.CR3 for lan@example.com"))
        .collect();
    install_panic_hook(PanicContext {
        crash_dir: crash_dir.clone(),
        system: sys(),
        redactor,
        recent_log: Arc::new(move || recent.clone()),
    });

    let joined = std::thread::Builder::new()
        .name("worker-1".into())
        .spawn(|| {
            // Message carries PII on purpose.
            panic!(
                "cannot read C:\\Users\\Hạnh\\Pictures\\Cuoi2026\\ChiLan.ARW from 192.168.1.5 \
                 by minhnguyen lan@example.com /home/minh/anh/a.CR3"
            );
        })
        .unwrap()
        .join();
    assert!(joined.is_err(), "hook must let the panic keep unwinding");

    let files: Vec<_> = fs::read_dir(&crash_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(
        files.len(),
        1,
        "exactly one report, no leftover tmp: {files:?}"
    );
    let name = files[0].file_name().unwrap().to_str().unwrap().to_owned();
    assert!(name.ends_with("-panic.json"), "{name}");
    let raw = fs::read(&files[0]).unwrap();
    assert!(
        raw.len() <= 64 * 1024,
        "REQ-F06-07: <= 64 KB, got {}",
        raw.len()
    );

    let report: Value = serde_json::from_slice(&raw).unwrap();
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&report)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}");

    assert_eq!(report["kind"], "panic");
    assert_eq!(report["panic"]["thread"], "worker-1");
    assert_eq!(report["recent_log"].as_array().unwrap().len(), 50);
    assert_eq!(
        report["id"].as_str().unwrap(),
        name.trim_end_matches("-panic.json")
    );

    // PII scan per redaction-rules.md §3 over the whole file.
    let text = String::from_utf8(raw).unwrap();
    for pat in [
        r"(?i)\b[a-z]:\\(?:[^<]|<[^h])",
        r"\\\\(?:[^<]|<[^h])",
        r"/(?:home|Users|mnt/[a-z])/(?:[^<~]|<[^h])",
        r"[\w.+-]+@[\w-]+\.[\w.]+",
        r"\b(?:\d{1,3}\.){3}\d{1,3}\b",
        "minhnguyen",
        "Hạnh",
        "ChiLan",
    ] {
        let hits: Vec<&str> = Regex::new(pat)
            .unwrap()
            .find_iter(&text)
            .map(|m| m.as_str())
            .filter(|h| *h != "1.2.3.4") // driver version, whitelisted by key
            .collect();
        assert!(hits.is_empty(), "PII pattern {pat} matched {hits:?}");
    }
}
