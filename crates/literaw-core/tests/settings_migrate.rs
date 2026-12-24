//! SPEC-U09 T-U09-01: settings v2 types, schema and v1 -> v2 migration.
#![allow(clippy::expect_used)]

use literaw_core::settings::{
    CanvasBg, Settings, TooltipMode, migrate_file, migrate_v1, settings_schema_json,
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
