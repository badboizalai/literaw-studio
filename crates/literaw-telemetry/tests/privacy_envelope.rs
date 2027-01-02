#![allow(clippy::unwrap_used)] // tests

use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use flate2::read::GzDecoder;
use literaw_telemetry::privacy::crash_envelope::{
    CrashEnvelope, MAX_BYTES, PrivacyError, SessionOutcome, session_envelope,
};
use literaw_telemetry::privacy::guard::{PiiGuard, RuntimeSensitive};
use serde_json::{Value, json};

const ID: &str = "20261226T093742Z-abc123";
const AT: &str = "2026-12-26T09:37:42Z";

fn write_report(dir: &Path, id: &str, native: bool, message: &str) {
    let mut report = json!({
        "schema_version": 1, "id": id, "at": AT,
        "app": {"version": "0.1.0", "build": "dev", "api_version": "1.0"},
        "system": {"gpu_driver": "32.0.15.6636", "camera_serial": "private-serial"},
        "recent_log": ["opened <h:deadbeef>"],
        "user": {"id": "private-user"},
        "server_name": "private-host",
        "sent_at": AT
    });
    let suffix = if native {
        report["kind"] = json!("native");
        report["native"] =
            json!({"minidump_file": format!("{id}.dmp"), "exception_code": "0xC0000005"});
        ".dmp.json"
    } else {
        report["kind"] = json!("panic");
        report["panic"] = json!({"message": message, "backtrace": ["<h:0123abcd>:9"]});
        "-panic.json"
    };
    fs::write(dir.join(format!("{id}{suffix}")), report.to_string()).unwrap();
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut output).unwrap();
    output
}

// TC-INT-TEL-004
#[test]
fn panic_envelope_contains_only_the_redacted_f06_report_and_event_metadata() {
    let dir = tempfile::tempdir().unwrap();
    write_report(dir.path(), ID, false, "Cannot open <h:3f1a9c02>");
    let guard = PiiGuard::new(RuntimeSensitive::default());
    let envelope = CrashEnvelope::build(dir.path(), ID, false, &guard).unwrap();
    assert!(envelope.minidump.is_none());
    let wire = gunzip(&envelope.to_gzip().unwrap());
    let lines: Vec<_> = wire.split(|byte| *byte == b'\n').collect();
    assert_eq!(lines.len(), 4);
    let header: Value = serde_json::from_slice(lines[0]).unwrap();
    let item: Value = serde_json::from_slice(lines[1]).unwrap();
    let event: Value = serde_json::from_slice(lines[2]).unwrap();
    assert_eq!(header.as_object().unwrap().len(), 1);
    assert_eq!(
        header["event_id"].as_str().unwrap().replace('-', ""),
        envelope.event_id
    );
    assert_eq!(item["type"], "event");
    assert_eq!(item["length"], lines[2].len());
    assert_eq!(event["event_id"], envelope.event_id);
    let report = &event["extra"]["crash_report"];
    assert_eq!(report["system"], json!({"gpu_driver": "32.0.15.6636"}));
    assert_eq!(report["panic"]["message"], "Cannot open <h:0>");
    assert_eq!(report["panic"]["backtrace"], json!(["<h:0>:9"]));
    assert_eq!(report["recent_log"], json!(["opened <h:0>"]));
    let wire = std::str::from_utf8(&wire).unwrap();
    for forbidden in ["\"user\"", "\"server_name\"", "\"sent_at\"", "private-"] {
        assert!(!wire.contains(forbidden), "{forbidden}");
    }
}

// TC-INT-TEL-004
#[test]
fn native_attachment_is_opt_in_and_scrubbed_without_touching_the_file() {
    let dir = tempfile::tempdir().unwrap();
    write_report(dir.path(), ID, true, "");
    let username = "TestPhotographer";
    let home = r"C:\Users\TestPhotographer";
    let mut dump = b"MDMP\0\n".to_vec();
    dump.extend(home.to_ascii_uppercase().bytes());
    dump.extend(username.encode_utf16().flat_map(u16::to_le_bytes));
    let dump_path = dir.path().join(format!("{ID}.dmp"));
    fs::write(&dump_path, &dump).unwrap();
    let guard = PiiGuard::new(RuntimeSensitive {
        home: Some(home.to_owned()),
        username: Some(username.to_owned()),
        ..Default::default()
    });

    let unchecked = CrashEnvelope::build(dir.path(), ID, false, &guard).unwrap();
    assert_eq!(gunzip(&unchecked.to_gzip().unwrap()), unchecked.json);
    assert!(unchecked.minidump.is_none());

    let checked = CrashEnvelope::build(dir.path(), ID, true, &guard).unwrap();
    let wire = gunzip(&checked.to_gzip().unwrap());
    assert_eq!(unchecked.json, checked.json);
    let suffix = wire.strip_prefix(checked.json.as_slice()).unwrap();
    let mut item = suffix.splitn(2, |byte| *byte == b'\n');
    let header: Value = serde_json::from_slice(item.next().unwrap()).unwrap();
    assert_eq!(header["type"], "attachment");
    assert_eq!(header["attachment_type"], "event.minidump");
    assert_eq!(header["length"], dump.len());
    let payload = item.next().unwrap().strip_suffix(b"\n").unwrap();
    assert_eq!(checked.minidump.as_deref(), Some(payload));
    assert_eq!(&payload[..6], b"MDMP\0\n");
    assert_eq!(payload.len(), dump.len());
    assert!(payload[6..].iter().all(|byte| *byte == b'*'));
    assert_eq!(fs::read(dump_path).unwrap(), dump);
}

// TC-INT-TEL-004
#[test]
fn report_with_runtime_pii_or_ip_is_blocked() {
    let dir = tempfile::tempdir().unwrap();
    let guard = PiiGuard::new(RuntimeSensitive {
        recent_file_stems: vec!["PortraitSession".to_owned()],
        ..Default::default()
    });
    for (message, expected) in [
        ("Could not read PortraitSession", "file_name"),
        ("Address 192.168.1.5", "f06_pattern"),
    ] {
        write_report(dir.path(), ID, false, message);
        assert!(matches!(
            CrashEnvelope::build(dir.path(), ID, false, &guard),
            Err(PrivacyError::PiiBlocked { category }) if category == expected
        ));
    }
}

// TC-INT-TEL-004
#[test]
fn envelope_enforces_the_raw_dump_and_compressed_body_limits() {
    use proptest::prelude::Rng;
    use proptest::test_runner::{RngAlgorithm, TestRng};

    let dir = tempfile::tempdir().unwrap();
    write_report(dir.path(), ID, true, "");
    let dump_path = dir.path().join(format!("{ID}.dmp"));
    let guard = PiiGuard::new(RuntimeSensitive::default());
    let mut dump = vec![0; MAX_BYTES + 1];
    dump[..4].copy_from_slice(b"MDMP");
    fs::write(&dump_path, &dump).unwrap();
    assert!(matches!(
        CrashEnvelope::build(dir.path(), ID, true, &guard),
        Err(PrivacyError::TooLarge)
    ));

    dump.truncate(MAX_BYTES);
    fs::write(&dump_path, &dump).unwrap();
    let compressible = CrashEnvelope::build(dir.path(), ID, true, &guard).unwrap();
    assert!(compressible.to_gzip().unwrap().len() <= MAX_BYTES);

    TestRng::deterministic_rng(RngAlgorithm::ChaCha).fill_bytes(&mut dump[4..]);
    fs::write(&dump_path, &dump).unwrap();
    let incompressible = CrashEnvelope::build(dir.path(), ID, true, &guard).unwrap();
    assert!(matches!(
        incompressible.to_gzip(),
        Err(PrivacyError::TooLarge)
    ));
}

// TC-INT-TEL-006
#[test]
fn rebuilding_preserves_preview_bytes_and_event_id() {
    let dir = tempfile::tempdir().unwrap();
    write_report(dir.path(), ID, false, "Decode failed");
    let other_id = "20261226T093742Z-def456";
    write_report(dir.path(), other_id, false, "Decode failed");
    let guard = PiiGuard::new(RuntimeSensitive::default());

    let preview = CrashEnvelope::build(dir.path(), ID, false, &guard).unwrap();
    let send = CrashEnvelope::build(dir.path(), ID, false, &guard).unwrap();
    let other = CrashEnvelope::build(dir.path(), other_id, false, &guard).unwrap();
    assert_eq!(preview.event_id, send.event_id);
    assert_ne!(preview.event_id, other.event_id);
    assert_eq!(
        blake3::hash(&preview.json),
        blake3::hash(&gunzip(&send.to_gzip().unwrap()))
    );
}

// TC-INT-TEL-005 (serialization only)
#[test]
fn session_envelope_rounds_to_the_hour_and_counts_one_outcome_without_ids() {
    let started = UNIX_EPOCH + Duration::from_secs(4 * 3_600 + 2_175);
    for (outcome, key) in [
        (SessionOutcome::Exited, "exited"),
        (SessionOutcome::Crashed, "crashed"),
        (SessionOutcome::Abnormal, "abnormal"),
    ] {
        let wire = gunzip(&session_envelope(started, outcome, "0.1.0", "beta").unwrap());
        let lines: Vec<_> = wire.split(|byte| *byte == b'\n').collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], b"{}");
        let header: Value = serde_json::from_slice(lines[1]).unwrap();
        assert_eq!(header["type"], "sessions");
        assert_eq!(header["length"], lines[2].len());
        let payload: Value = serde_json::from_slice(lines[2]).unwrap();
        assert_eq!(
            payload,
            json!({
                "attrs": {"release": "0.1.0", "environment": "beta"},
                "aggregates": [{"started": "1970-01-01T04:00:00Z", (key): 1}]
            })
        );
    }
}
