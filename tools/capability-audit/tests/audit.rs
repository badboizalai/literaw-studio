//! TC-INT-IPC-009: capability allowlist audit.
use capability_audit::{Violation, audit};

const MOD_RS: &str = "collect_commands![commands::app_ping, commands::app_get_info]";
const BUILD_RS: &str = r#"AppManifest::new().commands(&["app_ping", "app_get_info"])"#;
const GOOD: &str = r#"{"identifier":"main","windows":["main"],
 "permissions":["core:default","allow-app-ping","allow-app-get-info","dialog:allow-open","dialog:allow-save","updater:default"]}"#;

fn run(cap: &str, build: &str) -> Vec<Violation> {
    audit(MOD_RS, build, cap).unwrap_or_else(|e| panic!("parse: {e}"))
}

// TC-INT-IPC-009
#[test]
fn good_capability_passes() {
    assert!(run(GOOD, BUILD_RS).is_empty());
}

// TC-INT-IPC-009
#[test]
fn fs_default_fails() {
    let cap = GOOD.replace("core:default", "fs:default");
    assert!(!run(&cap, BUILD_RS).is_empty());
}

// TC-INT-IPC-009
#[test]
fn shell_wildcard_fails() {
    let cap = GOOD.replace("updater:default", "shell:allow-execute");
    assert!(!run(&cap, BUILD_RS).is_empty());
}

// TC-INT-IPC-009
#[test]
fn command_outside_allowlist_fails() {
    let cap = GOOD.replace("allow-app-ping", "allow-evil-cmd");
    let v = run(&cap, BUILD_RS);
    assert!(v.iter().any(|x| x.to_string().contains("allow-evil-cmd")));
}

// TC-INT-IPC-009
#[test]
fn build_manifest_must_match_collect_commands() {
    let build = r#"AppManifest::new().commands(&["app_ping"])"#;
    assert!(!run(GOOD, build).is_empty());
}

// TC-INT-IPC-009
#[test]
fn malformed_json_is_error() {
    assert!(audit(MOD_RS, BUILD_RS, "{").is_err());
}
