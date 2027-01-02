//! SPEC-D06 T-D06-03: `ConsentStore` and the local consent log (REQ-D06-01, -04, -06).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use literaw_app::privacy::consent::{ConsentSource, ConsentStore, POLICY_VERSION, PrivacyError};
use literaw_core::settings::SettingsStore;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Fixture {
    dir: tempfile::TempDir,
    settings: Arc<SettingsStore>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let settings = Arc::new(SettingsStore::load(dir.path().join("settings.json")));
        Self { dir, settings }
    }

    fn log(&self) -> PathBuf {
        self.dir.path().join("consent-log.jsonl")
    }

    fn consent(&self, crash_available: bool) -> ConsentStore {
        ConsentStore::open(Arc::clone(&self.settings), self.log(), crash_available)
    }

    fn hand_edit(&self, version: Option<&str>) {
        self.settings
            .update_internal(|s| {
                s.privacy.crash_reports = true;
                s.privacy.consent_version = version.map(str::to_owned);
            })
            .unwrap();
    }
}

/// Every line of the log, validated against the contract schema.
fn records(path: &Path) -> Vec<Value> {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-D06-telemetry-privacy/contracts/consent-record.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap();
    let lines = match fs::read_to_string(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        result => result.unwrap(),
    };
    lines
        .lines()
        .map(|line| {
            let record: Value = serde_json::from_str(line).unwrap();
            assert!(validator.is_valid(&record), "{record}");
            record
        })
        .collect()
}

fn brief(record: &Value) -> Value {
    json!([record["purpose"], record["granted"], record["source"]])
}

// TC-UNIT-TEL-001: a switch without a consent version of the same major grants nothing.
#[test]
fn consent_needs_switch_and_same_major_version() {
    let f = Fixture::new();
    let store = f.consent(true);
    assert!(!store.crash_allowed());
    assert!(store.needs_prompt());
    for version in [None, Some("garbage"), Some("1.invalid.0"), Some("2.0.0")] {
        f.hand_edit(version);
        assert!(!store.crash_allowed(), "{version:?}");
    }
    f.hand_edit(Some("1.9.3"));
    assert!(store.crash_allowed());
    assert!(!f.consent(false).crash_allowed(), "no destination");
    f.settings
        .apply_patch(&json!({"privacy":{"air_gapped":true}}))
        .unwrap();
    assert!(!store.crash_allowed(), "air gapped");
    assert!(f.settings.get().privacy.crash_reports, "choice is kept");
}

// TC-UNIT-TEL-002
#[test]
fn toggles_are_persisted_and_logged_once_each() {
    let f = Fixture::new();
    let store = f.consent(true);

    // "Later": asked, nothing granted, nothing to log.
    let version = store
        .set(false, false, ConsentSource::FirstRunDialog)
        .unwrap();
    assert_eq!(version, POLICY_VERSION);
    assert!(!store.needs_prompt());
    assert!(records(&f.log()).is_empty());

    store.set(true, false, ConsentSource::Settings).unwrap();
    store.set(true, false, ConsentSource::Settings).unwrap();
    assert!(store.crash_allowed());
    let p = f.settings.get().privacy;
    assert_eq!(p.consent_version.as_deref(), Some(POLICY_VERSION));
    assert!(p.consent_at.is_some());
    let log = records(&f.log());
    assert_eq!(log.len(), 1);
    assert_eq!(log[0]["ui_locale"], "vi");
    assert_eq!(log[0]["policy_version"], POLICY_VERSION);
    assert_eq!(log[0]["at"].as_str(), p.consent_at.as_deref());
    let reloaded = SettingsStore::load(f.dir.path().join("settings.json"));
    assert!(ConsentStore::open(Arc::new(reloaded), f.log(), true).crash_allowed());

    f.settings.apply_patch(&json!({"locale":"en"})).unwrap();
    store.set(false, false, ConsentSource::Settings).unwrap();
    assert!(!store.crash_allowed());
    let log = records(&f.log());
    assert_eq!(brief(&log[1]), json!(["crash_reports", false, "settings"]));
    assert_eq!(log[1]["ui_locale"], "en");
}

// TC-UNIT-TEL-002
#[test]
fn unavailable_purposes_cannot_be_enabled() {
    let f = Fixture::new();
    for (available, crash, telemetry) in [(false, true, false), (true, false, true)] {
        let err = f
            .consent(available)
            .set(crash, telemetry, ConsentSource::Settings)
            .unwrap_err();
        assert!(matches!(err, PrivacyError::Unavailable));
    }
    assert!(!f.consent(false).needs_prompt());
    assert_eq!(f.settings.get().privacy.consent_version, None);
    assert!(!f.log().exists());
}

// TC-UNIT-TEL-002: a settings file the app cannot update cannot record a grant.
#[test]
fn newer_settings_schema_cannot_grant_consent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let document = r#"{"schema_version":3}"#;
    fs::write(&path, document).unwrap();
    let log = dir.path().join("consent-log.jsonl");
    let consent = ConsentStore::open(Arc::new(SettingsStore::load(&path)), log.clone(), true);
    assert!(matches!(
        consent.set(true, false, ConsentSource::Settings),
        Err(PrivacyError::ReadOnly)
    ));
    assert!(!consent.crash_allowed());
    assert!(!log.exists());
    assert_eq!(fs::read_to_string(path).unwrap(), document);
}

// TC-UNIT-TEL-002: the log is written before a grant takes effect, after a revocation.
#[test]
fn log_write_failure_blocks_grants_but_not_revocations() {
    let f = Fixture::new();
    fs::create_dir(f.log()).unwrap();
    let store = f.consent(true);
    assert!(matches!(
        store.set(true, false, ConsentSource::Settings),
        Err(PrivacyError::Io(_))
    ));
    assert!(!f.settings.get().privacy.crash_reports);

    f.hand_edit(Some(POLICY_VERSION));
    store.set(false, false, ConsentSource::Settings).unwrap();
    assert!(!f.settings.get().privacy.crash_reports);
}

// TC-UNIT-TEL-002: failure to log a new grant cannot prevent another revocation.
#[test]
fn mixed_change_revokes_before_trying_to_grant() {
    let f = Fixture::new();
    f.settings
        .update_internal(|s| s.privacy.telemetry = true)
        .unwrap();
    fs::create_dir(f.log()).unwrap();
    let store = f.consent(true);
    assert!(matches!(
        store.set(true, false, ConsentSource::Settings),
        Err(PrivacyError::Io(_))
    ));
    let p = f.settings.get().privacy;
    assert!(!p.telemetry && !p.crash_reports);
}

// TC-UNIT-TEL-002
#[test]
fn reset_revokes_keeps_version_and_logs() {
    let f = Fixture::new();
    let store = f.consent(true);
    store.set(true, false, ConsentSource::Settings).unwrap();
    let (after, paths) = store.reset().unwrap();
    assert!(!after.privacy.crash_reports);
    assert_eq!(
        after.privacy.consent_version.as_deref(),
        Some(POLICY_VERSION)
    );
    assert!(paths.contains(&"/privacy/crash_reports".to_owned()));
    assert_eq!(
        brief(&records(&f.log())[1]),
        json!(["crash_reports", false, "settings"])
    );
    store.reset().unwrap();
    assert_eq!(records(&f.log()).len(), 2, "nothing on to revoke");
}

// TC-UNIT-TEL-002 (REQ-D06-06)
#[test]
fn newer_policy_major_turns_switches_off_and_asks_again() {
    let f = Fixture::new();
    f.hand_edit(Some("0.9.0"));
    let store = f.consent(true);
    assert!(!f.settings.get().privacy.crash_reports);
    assert!(store.needs_prompt());
    let log = records(&f.log());
    assert_eq!(log.len(), 1);
    assert_eq!(
        brief(&log[0]),
        json!(["crash_reports", false, "policy_major_reset"])
    );
}
