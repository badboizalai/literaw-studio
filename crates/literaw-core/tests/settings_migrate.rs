//! SPEC-U09 T-U09-01: settings v2 types, schema and v1 -> v2 migration.
#![allow(clippy::expect_used)]

use literaw_core::settings::{
    CanvasBg, Settings, SettingsStore, StoreError, TooltipMode, migrate_file, migrate_v1,
    settings_schema_json,
};
use serde_json::{Value, json};
use std::fs;

const V1: &str = include_str!("fixtures/settings/v1.json");

fn assert_valid(doc: &Value) {
    let schema: Value = serde_json::from_str(&settings_schema_json()).expect("schema");
    let validator = jsonschema::validator_for(&schema).expect("compile");
    let errors: Vec<String> = validator.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
}

// TC-UNIT-SET-001 (AC-U09-01)
#[test]
fn v1_fixture_migrates_to_valid_v2() {
    let mut doc: Value = serde_json::from_str(V1).expect("fixture");
    assert!(migrate_v1(&mut doc));
    assert_valid(&doc);
    assert_eq!(doc["schema_version"], 2);
    assert!(doc["color"].get("work_space").is_none());
    assert_eq!(
        doc["tooltip"],
        json!({"mode":"off","delay_ms":400,"detail_level":"rich"})
    );
    assert_eq!(doc["cache"]["thumbs_max_gb"], 5);
    assert!(doc["paths"].get("cache_max_gb").is_none());
    assert_eq!(doc["gpu"]["adapter"], "10de:2684:0");
    assert_eq!(doc["ai"]["provider"], "cpu");
    assert_eq!(
        doc["performance"],
        json!({"max_sessions":2,"preview_quality":"low"})
    );

    let settings: Settings = serde_json::from_value(doc).expect("typed");
    assert_eq!(settings.tooltip.mode, TooltipMode::Off);
    assert_eq!(settings.ui.canvas_bg, CanvasBg::Dark);
    // Unknown and not-yet-typed fields survive a rewrite.
    let out = serde_json::to_value(&settings).expect("serialize");
    assert_eq!(out["ui_level"], "basic");
    assert_eq!(out["export"]["quality"], 92);
    assert_eq!(out["privacy"]["crash_reports"], false);
}

// TC-UNIT-SET-001: a user-chosen delay is kept; `enabled: true` becomes `on`.
#[test]
fn only_the_old_default_delay_changes() {
    let mut doc = json!({"schema_version":1,"tooltip":{"enabled":true,"delay_ms":700}});
    assert!(migrate_v1(&mut doc));
    assert_eq!(doc["tooltip"], json!({"mode":"on","delay_ms":700}));
}

// TC-UNIT-SET-001: v2 and newer documents are left alone.
#[test]
fn other_versions_are_untouched() {
    for version in [2, 3] {
        let mut doc = json!({"schema_version": version, "color": {"work_space": "x"}});
        let before = doc.clone();
        assert!(!migrate_v1(&mut doc));
        assert_eq!(doc, before);
    }
}

// TC-UNIT-SET-001: the file is rewritten once and the original is kept as `.v1.bak`.
#[test]
fn file_migration_keeps_backup_and_runs_once() {
    let dir = std::env::temp_dir().join(format!("literaw-settings-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("settings.json");
    fs::write(&path, V1).expect("write");

    assert!(migrate_file(&path).expect("migrate"));
    let bak = dir.join("settings.v1.bak");
    assert_eq!(fs::read_to_string(bak).expect("bak"), V1);
    let written = fs::read_to_string(&path).expect("v2");
    assert_valid(&serde_json::from_str(&written).expect("json"));

    assert!(!migrate_file(&path).expect("second run"));
    assert_eq!(fs::read_to_string(&path).expect("v2"), written);
    assert_eq!(
        fs::read_dir(&dir).expect("list").count(),
        2,
        "no temp file left"
    );

    fs::write(&path, "{ not json").expect("write");
    assert!(migrate_file(&path).is_err());
    assert_eq!(fs::read_to_string(&path).expect("kept"), "{ not json");
    fs::remove_dir_all(&dir).expect("cleanup");
}

// REQ-U09-01: every block names its owner, defaults match the contract, the file is current.
#[test]
fn schema_matches_committed_contract() {
    let generated = settings_schema_json();
    assert_eq!(
        generated,
        include_str!(
            "../../../specs/features/SPEC-U09-settings-gpu-cache-shortcuts/contracts/settings.schema.json"
        ),
        "run `cargo run -p gen-contracts`"
    );
    let schema: Value = serde_json::from_str(&generated).expect("schema");
    for (name, prop) in schema["properties"].as_object().expect("properties") {
        assert!(
            name == "schema_version" || prop["x-owner"].is_string(),
            "{name}"
        );
    }
    assert_eq!(schema["required"], json!(["schema_version"]));

    let default = serde_json::to_value(Settings::default()).expect("default");
    assert_valid(&default);
    assert_eq!(default["tooltip"]["delay_ms"], 400);
    assert_eq!(
        default["cache"],
        json!({"thumbs_max_gb":2.0,"ai_max_mb":2048})
    );
    assert_eq!(default["performance"]["max_sessions"], 3);
    assert_eq!(
        default["ai"],
        json!({"provider":"auto","adapter":"follow_pipeline","force_fp32":true})
    );
}

// TC-UNIT-TEL-001 (REQ-D06-01): typed consent fields default to off; schema stays 2.
#[test]
fn privacy_consent_fields_default_off() {
    let s = Settings::default();
    assert_eq!(s.schema_version, 2);
    let json = serde_json::to_value(&s).expect("serialize");
    assert_eq!(
        json["privacy"],
        json!({"air_gapped":false,"telemetry":false,"crash_reports":false,
               "consent_version":null,"consent_at":null})
    );
}

// TC-UNIT-TEL-002 (REQ-D06-04): the UI cannot write the consent fields; reset revokes
// the switches but keeps the record of having been asked.
#[test]
fn consent_fields_are_read_only_to_patches_and_survive_reset() {
    let dir = std::env::temp_dir().join(format!("literaw-consent-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("settings.json");
    let store = SettingsStore::load(&path);
    for (patch, at) in [
        (
            json!({"privacy":{"crash_reports":true}}),
            "/privacy/crash_reports",
        ),
        (json!({"privacy":{"telemetry":true}}), "/privacy/telemetry"),
        (
            json!({"privacy":{"consent_version":"1.0.0"}}),
            "/privacy/consent_version",
        ),
        (
            json!({"privacy":{"consent_at":null}}),
            "/privacy/consent_at",
        ),
        (json!({"privacy":null}), "/privacy"),
    ] {
        match store.apply_patch(&patch) {
            Err(StoreError::InvalidArg { path }) => assert_eq!(path, at),
            other => panic!("{patch}: {other:?}"),
        }
    }
    store
        .apply_patch(&json!({"privacy":{"air_gapped":true}}))
        .expect("air_gapped stays writable");

    store
        .update_internal(|s| {
            s.privacy.crash_reports = true;
            s.privacy.consent_version = Some("1.0.0".into());
            s.privacy.consent_at = Some("2027-01-02T00:00:00Z".into());
        })
        .expect("internal");
    assert!(SettingsStore::load(&path).get().privacy.crash_reports);

    let (after, _) = store.reset_section("privacy").expect("reset");
    assert!(!after.privacy.crash_reports && !after.privacy.air_gapped);
    assert_eq!(after.privacy.consent_version.as_deref(), Some("1.0.0"));
    assert_eq!(
        after.privacy.consent_at.as_deref(),
        Some("2027-01-02T00:00:00Z")
    );
    fs::remove_dir_all(&dir).expect("cleanup");
}
