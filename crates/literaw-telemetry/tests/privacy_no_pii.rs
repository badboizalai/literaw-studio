#![allow(clippy::unwrap_used)] // tests

use std::sync::LazyLock;

use literaw_telemetry::privacy::guard::{GuardVerdict, PiiGuard, RuntimeSensitive};
use literaw_telemetry::redact::Redactor;
use proptest::prelude::*;
use regex::Regex;
use serde_json::{Value, json};

fn corpus() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("fixtures/pii_corpus.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split_once('\t').unwrap())
}

fn sample(group: &str) -> &'static str {
    corpus().find(|(tag, _)| *tag == group).unwrap().1
}

fn guard() -> PiiGuard {
    PiiGuard::new(RuntimeSensitive {
        home: Some(sample("home").into()),
        username: Some(sample("user").into()),
        computer_name: Some(sample("host").into()),
        recent_file_stems: corpus()
            .filter(|(tag, _)| *tag == "stem")
            .map(|(_, stem)| stem.to_owned())
            .chain(["AB".to_owned()])
            .collect(),
        license_lid: Some(sample("lid").into()),
        machine_hash: Some(sample("machine_hash").into()),
    })
}

fn report(log: &str, driver: &str) -> Value {
    json!({
        "schema_version": 1,
        "id": "20261201T080000Z-abc123",
        "kind": "panic",
        "at": "2026-12-01T08:00:00Z",
        "app": {"version": "1.2.3.4", "build": "5.6.7.8", "api_version": "1.0"},
        "system": {"gpu_driver": driver, "locale": "vi-VN"},
        "panic": {"message": "AB: export aborted", "location": "crates/io/src/lib.rs:42"},
        "recent_log": [log],
    })
}

// TC-UNIT-TEL-005
#[test]
fn guard_blocks_30_injected_reports_without_logging_pii() {
    let guard = guard();
    let cases: Vec<_> = corpus()
        .filter(|(tag, _)| !tag.starts_with("field/"))
        .collect();
    assert_eq!(cases.len(), 30);

    let warnings = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_ansi(false)
        .with_writer(warnings.reopen().unwrap())
        .finish();
    tracing::subscriber::set_global_default(subscriber).unwrap();

    let categories: Vec<_> = cases
        .iter()
        .map(|(tag, secret)| {
            let verdict = guard.check(&report(&format!("export failed: {secret}"), "32.0.15.6636"));
            let GuardVerdict::Blocked { category } = verdict else {
                panic!("guard allowed fixture group {tag}");
            };
            category
        })
        .collect();

    let log = std::fs::read_to_string(warnings.path()).unwrap();
    assert!(log.contains("WARN"), "blocking must produce a warning");
    for ((tag, secret), category) in cases.into_iter().zip(categories) {
        assert!(!category.is_empty() && log.contains(category));
        let escaped = serde_json::to_string(secret).unwrap();
        assert!(
            !log.contains(secret) && !log.contains(&escaped[1..escaped.len() - 1]),
            "warning leaked fixture group {tag}"
        );
    }
}

// TC-UNIT-TEL-005
#[test]
fn guard_accepts_30_clean_reports_with_numeric_versions() {
    let guard = guard();
    let logs = [
        "export queued",
        "processing",
        "cache hit",
        "write complete",
        r"input ~\<h:0>.ARW",
    ];
    for log in logs {
        for driver in [
            "32.0.15.6636",
            "31.0.15.5222",
            "1.2.3.4",
            "8.9.10.11",
            "0.0.0.0",
            "1.2",
        ] {
            assert!(
                matches!(guard.check(&report(log, driver)), GuardVerdict::Clean),
                "expected a clean report for {log}, driver {driver}"
            );
        }
    }
}

// TC-UNIT-TEL-005
#[test]
fn guard_blocks_ipv6_with_leading_compression() {
    let guard = guard();
    for log in ["peer [::1]:443", "peer=::abcd:1234", "peer ::"] {
        assert!(
            matches!(
                guard.check(&report(log, "32.0.15.6636")),
                GuardVerdict::Blocked { .. }
            ),
            "guard allowed {log}"
        );
    }
    assert!(matches!(
        guard.check(&report("literaw_core::decode", "32.0.15.6636")),
        GuardVerdict::Clean
    ));
}

fn redacted_groups() -> impl Strategy<Value = (&'static str, &'static str)> {
    prop::sample::select(
        corpus()
            .filter(|(tag, _)| matches!(*tag, "path" | "text" | "user"))
            .collect::<Vec<_>>(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-TEL-005
    #[test]
    fn f06_redacted_reports_are_clean(
        (tag, secret) in redacted_groups(),
        (runtime_tag, runtime_secret) in prop::sample::select(
            corpus().filter(|(tag, _)| matches!(*tag, "stem" | "lid" | "machine_hash")).collect::<Vec<_>>(),
        ),
        salt in any::<[u8; 16]>(),
        operation in prop::sample::select(vec!["open", "decode", "export"]),
        count in 1..=3usize,
    ) {
        static HASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<h:[0-9a-f]{8}>").unwrap());
        let redactor = Redactor::new(salt, Some(sample("user").into()));
        let redacted = if tag == "path" {
            redactor.redact_path(secret)
        } else {
            redactor.redact_text(secret)
        };
        // Provide the guard with the outbound form. T-D06-07 owns hash replacement in the envelope.
        let redacted = HASHES.replace_all(&redacted, "<h:0>");
        let mut clean = report("", "32.0.15.6636");
        clean["recent_log"] = json!(vec![format!("{operation}: {redacted}"); count]);
        let payload = clean.to_string();
        prop_assert!(!HASHES.is_match(&payload));

        let without_extension = secret.rsplit_once('.').map_or(secret, |(stem, _)| stem);
        let (path, basename) = without_extension.rsplit_once(['/', '\\']).unwrap_or(("", without_extension));
        if tag == "path" {
            for part in path.split(['/', '\\']).chain([basename]) {
                if part.chars().count() >= 3 {
                    prop_assert!(!payload.contains(part), "path component survived: {}", part);
                }
            }
        } else {
            prop_assert!(!payload.contains(secret), "F06 redaction missed fixture group {}", tag);
        }

        let guard = guard();
        prop_assert!(matches!(guard.check(&clean), GuardVerdict::Clean), "redacted report was blocked");

        let runtime = redactor.redact_text(runtime_secret);
        clean["recent_log"][0] = json!(format!("{operation}: {runtime}"));
        prop_assert!(
            matches!(guard.check(&clean), GuardVerdict::Blocked { .. }),
            "runtime fixture group {} survived F06 redaction and passed the guard", runtime_tag
        );
    }
}

fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

// TC-UNIT-TEL-005
#[test]
fn minidump_scrubs_every_encoding_in_place() {
    let secret = sample("host");
    let lowercase = secret.to_ascii_lowercase();
    let patterns = [
        secret.as_bytes().to_vec(),
        lowercase.as_bytes().to_vec(),
        utf16le(secret),
        utf16le(&lowercase),
        utf16le(sample("user")),
    ];
    let mut dump = b"MDMP".to_vec();
    let ranges = patterns
        .iter()
        .chain(&patterns)
        .map(|pattern| {
            let start = dump.len();
            dump.extend(pattern);
            let end = dump.len();
            dump.push(0xA5);
            start..end
        })
        .collect::<Vec<_>>();

    let mut copy = dump.clone();
    guard().scrub_minidump(&mut copy);
    assert_eq!(copy.len(), dump.len());
    for (range, pattern) in ranges.into_iter().zip(patterns.iter().cycle()) {
        assert_ne!(&copy[range.clone()], pattern);
        assert_eq!(copy[range.end], 0xA5);
        assert!(!copy.windows(pattern.len()).any(|bytes| bytes == pattern));
    }
    assert_eq!(&copy[..4], b"MDMP");
}

// TC-UNIT-TEL-005
#[test]
fn runtime_values_are_case_insensitive_overlap_safe_and_at_least_3_chars() {
    let guard = PiiGuard::new(RuntimeSensitive {
        username: Some("abcd".into()),
        computer_name: Some("cdef".into()),
        home: Some("AB".into()),
        // Upper-case non-ASCII whose UTF-16LE low byte is an ASCII capital.
        recent_file_stems: vec!["\u{141}an".into()],
        ..Default::default()
    });
    assert!(matches!(
        guard.check(&json!({"log": ["x ABCD y"]})),
        GuardVerdict::Blocked {
            category: "username"
        }
    ));
    // Keys are not scanned, and "AB" is too short to count.
    assert!(matches!(
        guard.check(&json!({"abcd": "ab"})),
        GuardVerdict::Clean
    ));

    let mut dump = b"ab-abcdef-ab".to_vec();
    guard.scrub_minidump(&mut dump);
    assert_eq!(dump, b"ab-******-ab");
    let mut dump = utf16le("\u{141}AN");
    guard.scrub_minidump(&mut dump);
    assert_eq!(dump, b"******");
}

// TC-UNIT-TEL-005
#[test]
fn minidump_only_folds_ascii_characters_in_utf16() {
    let guard = PiiGuard::new(RuntimeSensitive {
        username: Some("Łan".into()),
        ..Default::default()
    });
    // š and Ł differ by the ASCII case bit in the low byte of their UTF-16 code unit.
    let lookalike = utf16le("šan");
    let mut dump = lookalike.clone();
    dump.push(0xa5); // The real value starts at an odd offset.
    dump.extend(utf16le("ŁAN"));
    guard.scrub_minidump(&mut dump);
    assert_eq!(&dump[..lookalike.len()], lookalike);
    assert_eq!(&dump[lookalike.len()..], b"\xa5******");
}

// TC-UNIT-TEL-005
#[test]
fn crash_report_schema_excludes_image_metadata_and_user_fields() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-F06-logging-crash-diagnostics/contracts/crash-report.schema.json"
    )).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut value = report("export failed", "32.0.15.6636");
    assert!(validator.is_valid(&value));

    for (tag, secret) in corpus() {
        if let Some(field) = tag.strip_prefix("field/") {
            value["state"] = json!({field: secret});
            assert!(
                !validator.is_valid(&value),
                "unexpected state field {field}"
            );
            value["state"] = json!({});
            value[field] = json!(secret);
            assert!(
                !validator.is_valid(&value),
                "unexpected report field {field}"
            );
            value.as_object_mut().unwrap().remove(field);
        }
    }
}
