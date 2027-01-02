#![allow(clippy::unwrap_used)] // tests

use literaw_core::settings::{SETTINGS_SCHEMA_VERSION, Settings, SettingsStore};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;

fn assert_privacy_off(privacy: &Value) {
    let privacy = privacy.as_object().unwrap();
    for field in ["crash_reports", "telemetry"] {
        // T-D06-03 adds the typed false defaults. An absent flag grants nothing today.
        assert!(
            privacy
                .get(field)
                .is_none_or(|value| value.as_bool() == Some(false))
        );
    }
    assert!(privacy.get("consent_version").is_none_or(Value::is_null));
}

// TC-UNIT-TEL-001
#[test]
fn new_install_privacy_defaults_are_off() {
    const CHILD: &str = "LITERAW_PRIVACY_DEFAULTS_TEST_CHILD";

    let root = tempfile::tempdir().unwrap();
    assert_privacy_off(&serde_json::to_value(Settings::default()).unwrap()["privacy"]);
    let fresh = SettingsStore::load(root.path().join("settings.json")).get();
    assert_privacy_off(&serde_json::to_value(fresh).unwrap()["privacy"]);
    if std::env::var_os(CHILD).is_some() {
        return;
    }

    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "new_install_privacy_defaults_are_off"])
        .env(CHILD, "1")
        .env("LITERAW_TELEMETRY", "true")
        .env("LITERAW_CRASH_REPORTS", "true")
        .env("LITERAW_SENTRY_DSN", "https://public@example.invalid/1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

// TC-UNIT-TEL-001
#[test]
fn hand_edited_flags_do_not_supply_a_consent_version() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings.json");
    for version in [json!({}), json!({"consent_version": null})] {
        let mut privacy = version;
        privacy["air_gapped"] = json!(true);
        privacy["crash_reports"] = json!(true);
        privacy["telemetry"] = json!(true);
        fs::write(
            &path,
            json!({"schema_version": SETTINGS_SCHEMA_VERSION, "privacy": privacy}).to_string(),
        )
        .unwrap();
        let loaded = serde_json::to_value(SettingsStore::load(&path).get()).unwrap();
        assert_eq!(loaded["privacy"]["air_gapped"], true);
        assert!(loaded["privacy"]["consent_version"].is_null());
    }
}

// TC-UNIT-TEL-001
#[test]
fn production_rust_has_no_true_privacy_flag_initializer() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for name in ["literaw-app", "literaw-core", "literaw-telemetry"] {
        scan_privacy_defaults(&crates.join(name).join("src"));
    }
}

fn scan_privacy_defaults(path: &Path) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            scan_privacy_defaults(&entry.unwrap().path());
        }
    } else if path.extension().is_some_and(|ext| ext == "rs") {
        let code = fs::read_to_string(path).unwrap();
        for flag in ["telemetry", "crash_reports"] {
            for (at, _) in code.match_indices(flag) {
                let prefix = &code[..at];
                if prefix.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = code[at + flag.len()..].trim_start();
                if let Some(value) = rest.strip_prefix(':') {
                    let token = value
                        .trim_start()
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .next();
                    assert_ne!(token, Some("true"), "{} enables {flag}", path.display());
                }
            }
        }
    }
}
