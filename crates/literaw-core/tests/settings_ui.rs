//! SPEC-U01 T-U01-05: `settings.ui` types, defaults, width clamping and round-trip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use literaw_core::settings::{SettingsStore, UiLevel, UiModule, ui_settings_schema_json};
use serde_json::{Value, json};

fn temp_path(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "literaw-settings-ui-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("settings.json")
}

// TC-UNIT-SHELL-005
#[test]
fn empty_settings_default_to_basic() {
    let ui = SettingsStore::load(temp_path("default")).get().ui;
    assert_eq!(ui.level, UiLevel::Basic);
    assert_eq!(ui.module, UiModule::Library);
    assert_eq!((ui.panels.left_width, ui.panels.right_width), (280, 320));
    assert!(!ui.panels.left_collapsed);
    assert!(ui.session.clean_exit);
    assert_eq!(ui.last_folder_id, None);
}

// TC-UNIT-SHELL-005
#[test]
fn level_module_panels_round_trip_across_restart() {
    let path = temp_path("roundtrip");
    SettingsStore::load(&path)
        .apply_patch(&json!({"ui": {
            "level": "advanced", "module": "retouch", "font_scale": 1.25,
            "last_folder_id": "folder-7",
            "panels": {"right_width": 400, "left_collapsed": true}
        }}))
        .unwrap();
    let ui = SettingsStore::load(&path).get().ui;
    assert_eq!(ui.level, UiLevel::Advanced);
    assert_eq!(ui.module, UiModule::Retouch);
    assert_eq!(ui.panels.right_width, 400);
    assert!(ui.panels.left_collapsed);
    assert!((ui.font_scale - 1.25).abs() < f32::EPSILON);
    assert_eq!(ui.last_folder_id.as_deref(), Some("folder-7"));
}

// TC-UNIT-SHELL-005
#[test]
fn widths_are_clamped_and_bad_fields_reset_alone() {
    let path = temp_path("clamp");
    std::fs::write(
        &path,
        json!({"schema_version": 2, "ui": {
            "level": "expert", "module": "edit", "font_scale": 3,
            "panels": {"left_width": 10, "right_width": 9000},
            "session": {"clean_exit": false, "open_images": ["a", "b", "c", "d"], "module": "edit"}
        }})
        .to_string(),
    )
    .unwrap();
    let store = SettingsStore::load(&path);
    let ui = store.get().ui;
    assert_eq!(ui.level, UiLevel::Basic);
    assert_eq!(ui.module, UiModule::Edit);
    assert!((ui.font_scale - 1.0).abs() < f32::EPSILON);
    assert_eq!((ui.panels.left_width, ui.panels.right_width), (240, 480));
    assert!(!ui.session.clean_exit);
    assert_eq!(ui.session.open_images, ["b", "c", "d"]);
    let (s, _) = store
        .apply_patch(&json!({"ui": {"panels": {"left_width": 999}}}))
        .unwrap();
    assert_eq!(s.ui.panels.left_width, 480);
    for bad in [json!({"level": "expert"}), json!({"font_scale": 2})] {
        assert!(store.apply_patch(&json!({ "ui": bad })).is_err());
    }
}

#[test]
fn generated_schema_matches_contract() {
    let generated: Value = serde_json::from_str(&ui_settings_schema_json()).unwrap();
    let contract: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-U01-app-shell-modes/contracts/ui-state.schema.json"
    ))
    .unwrap();
    for (name, want) in contract["properties"].as_object().unwrap() {
        let got = &generated["properties"][name];
        assert!(got.is_object(), "{name} missing");
        for key in ["enum", "default"] {
            // The contract states object defaults per child, checked below.
            if let Some(v) = want.get(key) {
                assert!(same_json(got.get(key), v), "{name}.{key}");
            }
        }
        for (child, rules) in want
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            // `session.module` is optional, so its enum sits under `anyOf` and is not compared.
            for key in ["minimum", "maximum", "default", "maxItems"] {
                if let Some(v) = rules.get(key) {
                    let actual = got["properties"][child].get(key);
                    assert_eq!(actual, Some(v), "{name}.{child}.{key}");
                }
            }
        }
    }
}

/// `1` and `1.0` are the same JSON number here; `Value`'s `==` tells them apart.
fn same_json(got: Option<&Value>, want: &Value) -> bool {
    match (got, want) {
        (Some(Value::Array(a)), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_json(Some(x), y))
        }
        (Some(Value::Number(a)), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Some(a), b) => a == b,
        (None, _) => false,
    }
}
