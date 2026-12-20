//! T-P12-06 — export presets: built-in set, user CRUD, last settings, `strip_gps` migration.
//! REQ-P12-24, REQ-P12-27, AC-P12-20 (`contracts/export-presets.default.json`).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use literaw_app::export::presets::{self, PresetEntry};
use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_io::export::{ExportSettings, Format, MetadataPolicy};
use std::fs;
use std::path::PathBuf;

/// Unique temp dir (stands in for `%APPDATA%/LiteRAW/export-presets`), removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "literaw-preset-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn builtin(id: &str) -> PresetEntry {
    presets::builtin_presets()
        .expect("builtin parses")
        .into_iter()
        .find(|p| p.id == id)
        .expect("builtin id present")
}

fn user_entry(id: &str) -> PresetEntry {
    PresetEntry {
        id: id.to_owned(),
        builtin: false,
        name_key: None,
        settings: builtin("web").settings,
    }
}

fn code(e: &IpcError) -> ErrorCode {
    e.code
}

// TC-UNIT-EXP-005
#[test]
fn builtin_set_has_five_presets_and_web_matches_contract() {
    let all = presets::builtin_presets().expect("builtin parses");
    let ids: Vec<&str> = all.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["web", "print", "zalo", "facebook", "instagram"]);
    assert!(all.iter().all(|p| p.builtin));

    let web = builtin("web").settings;
    assert_eq!(
        web.format,
        Format::Jpeg {
            quality: 85,
            subsampling: literaw_io::export::Subsampling::Auto,
            progressive: false,
        }
    );
    assert_eq!(web.metadata.policy, MetadataPolicy::AllExceptGps);
}

// TC-UNIT-EXP-005
#[test]
fn save_then_list_then_load_round_trips_exactly() {
    let dir = TempDir::new("roundtrip");
    let saved = presets::save(&dir.0, user_entry("my-look")).expect("save");
    assert_eq!(saved, user_entry("my-look"));

    let listed = presets::list(&dir.0).expect("list");
    assert_eq!(listed.len(), 6, "5 built-in + 1 user");
    assert!(listed.contains(&user_entry("my-look")));

    let loaded = presets::load(&dir.0, "my-look").expect("load");
    assert_eq!(loaded, user_entry("my-look"));
}

// TC-UNIT-EXP-005
#[test]
fn save_leaves_no_temp_file_and_overwrites_existing() {
    let dir = TempDir::new("atomic");
    presets::save(&dir.0, user_entry("p")).expect("first save");
    let mut changed = user_entry("p");
    changed.settings.overwrite = literaw_io::export::Overwrite::Skip;
    presets::save(&dir.0, changed.clone()).expect("overwrite");

    assert_eq!(presets::load(&dir.0, "p").expect("load"), changed);
    let names: Vec<String> = fs::read_dir(&dir.0)
        .expect("read dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["p.json"], "no .tmp left behind");
}

// TC-UNIT-EXP-005
#[test]
fn corrupt_or_schema_invalid_user_file_is_rejected_with_preset_invalid() {
    let dir = TempDir::new("invalid");
    fs::write(dir.0.join("broken.json"), "{ not json").expect("write");
    let err = presets::load(&dir.0, "broken").expect_err("corrupt JSON");
    assert_eq!(code(&err), ErrorCode::PresetInvalid);

    // quality 101 violates the schema range.
    let bad = serde_json::json!({
        "version": 1,
        "id": "bad",
        "settings": {
            "format": {"kind": "jpeg", "quality": 101},
            "colorSpace": "srgb",
            "destination": {"kind": "sameAsSource"}
        }
    });
    fs::write(dir.0.join("bad.json"), bad.to_string()).expect("write");
    let err = presets::load(&dir.0, "bad").expect_err("range violation");
    assert_eq!(code(&err), ErrorCode::PresetInvalid);
    assert!(err.params.is_some(), "reason + pointer attached");
}

// TC-UNIT-EXP-005
#[test]
fn list_skips_broken_user_files_but_keeps_valid_ones() {
    let dir = TempDir::new("skip");
    presets::save(&dir.0, user_entry("good")).expect("save");
    fs::write(dir.0.join("junk.json"), "[]").expect("write");
    let ids: Vec<String> = presets::list(&dir.0)
        .expect("list")
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert!(ids.contains(&"good".to_owned()));
    assert!(!ids.contains(&"junk".to_owned()));
}

// TC-UNIT-EXP-005
#[test]
fn builtin_ids_cannot_be_saved_or_deleted() {
    let dir = TempDir::new("builtin");
    let err = presets::save(&dir.0, user_entry("web")).expect_err("builtin id");
    assert_eq!(code(&err), ErrorCode::PresetInvalid);
    let err = presets::delete(&dir.0, "web").expect_err("builtin delete");
    assert_eq!(code(&err), ErrorCode::InvalidArg);
}

// TC-UNIT-EXP-005
#[test]
fn delete_removes_user_preset_and_missing_is_not_found() {
    let dir = TempDir::new("delete");
    presets::save(&dir.0, user_entry("tmp")).expect("save");
    presets::delete(&dir.0, "tmp").expect("delete");
    assert!(presets::load(&dir.0, "tmp").is_err());
    let err = presets::delete(&dir.0, "tmp").expect_err("already gone");
    assert_eq!(code(&err), ErrorCode::NotFound);
}

// TC-UNIT-EXP-005
#[test]
fn unsafe_ids_are_rejected_before_touching_disk() {
    let dir = TempDir::new("ids");
    for id in ["../escape", "a/b", "", "UPPER", ".hidden"] {
        let err = presets::save(&dir.0, user_entry(id)).expect_err(id);
        assert_eq!(code(&err), ErrorCode::PresetInvalid, "id {id:?}");
    }
    assert!(fs::read_dir(&dir.0).expect("read dir").next().is_none());
}

// TC-UNIT-EXP-005
#[test]
fn last_settings_round_trip_and_missing_file_is_none() {
    let dir = TempDir::new("last");
    let path = dir.0.join("last.json");
    assert_eq!(presets::load_last(&path).expect("missing ok"), None);

    let s: ExportSettings = builtin("print").settings;
    presets::remember_last(&path, &s).expect("remember");
    assert_eq!(presets::load_last(&path).expect("load"), Some(s));
}

// TC-UNIT-EXP-005
#[test]
fn legacy_strip_gps_migrates_to_metadata_policy() {
    let dir = TempDir::new("migrate");
    let path = dir.0.join("last.json");
    let legacy = |strip: bool| {
        let mut v = serde_json::to_value(builtin("web").settings).expect("to value");
        let obj = v.as_object_mut().expect("object");
        obj.remove("metadata");
        obj.insert("strip_gps".into(), serde_json::Value::Bool(strip));
        v.to_string()
    };

    fs::write(&path, legacy(true)).expect("write");
    let s = presets::load_last(&path).expect("load").expect("some");
    assert_eq!(s.metadata.policy, MetadataPolicy::AllExceptGps);

    fs::write(&path, legacy(false)).expect("write");
    let s = presets::load_last(&path).expect("load").expect("some");
    assert_eq!(s.metadata.policy, MetadataPolicy::All);
}
