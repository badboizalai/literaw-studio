// TC-UNIT-TEL-007 — REQ-D06-20, AC-D06-12: privacy consent copy (vi/en), legal citations,
// tool-leaf structure, and user-guide anchors.
#![allow(clippy::expect_used)]

use serde_json::Value;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn load_locale(lang: &str) -> Value {
    let path = repo_root().join("locales").join(format!("{lang}.json"));
    let raw = std::fs::read_to_string(&path).expect("read locale json");
    serde_json::from_str(&raw).expect("parse locale json")
}

fn get_path<'a>(root: &'a Value, dotted: &str) -> Option<&'a Value> {
    let mut cur = root;
    for seg in dotted.split('.') {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

fn collect_strings<'a>(val: &'a Value, prefix: &str, out: &mut Vec<(String, &'a str)>) {
    match val {
        Value::String(s) => out.push((prefix.to_string(), s.as_str())),
        Value::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                collect_strings(v, &next, out);
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                collect_strings(v, &format!("{prefix}[{i}]"), out);
            }
        }
        _ => {}
    }
}

const PRIVACY_KEYS: &[&str] = &[
    "dialog_title",
    "dialog_body",
    "send_list",
    "never_send_list",
    "later",
    "save",
    "policy_link",
    "legal_basis",
    "transfer_notice",
    "retention",
    "telemetry_unavailable",
    "crash_unavailable",
    "air_gapped_note",
    "transparency_title",
    "pending_empty",
    "session_sample",
    "sent_list",
    "sent_empty",
    "delete_confirm",
    "delete_done",
    "contact",
    "minidump_warning",
    "enable_crash_link",
    "sent",
    "failed_too_large",
    "failed_pii",
    "failed_network",
];

const SETTINGS_PRIVACY_TOOL_LEAVES: &[&str] = &["crash_reports", "view_data", "delete_data"];

const TOOL_LEAF_FIELDS: &[&str] = &["label", "tooltip_short", "tooltip_long", "guide_anchor"];

const GUIDE_ANCHORS: &[&str] = &["{#quyen-rieng-tu}", "{#du-lieu-gui-di}", "{#xoa-du-lieu}"];

// TC-UNIT-TEL-007
#[test]
fn privacy_keys_exist_in_both_locales_and_meet_legal_requirements() {
    for lang in ["vi", "en"] {
        let root = load_locale(lang);

        // All common.privacy.* keys must exist and be non-empty strings.
        for key in PRIVACY_KEYS {
            let full = format!("common.privacy.{key}");
            let val = get_path(&root, &full)
                .unwrap_or_else(|| panic!("{lang}: missing key {full}"))
                .as_str()
                .unwrap_or_else(|| panic!("{lang}: key {full} must be a string"));
            assert!(!val.trim().is_empty(), "{lang}: key {full} is empty");
        }

        // Section label in settings.
        let section = get_path(&root, "common.settings.section.privacy")
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{lang}: missing common.settings.section.privacy"));
        assert!(!section.trim().is_empty());

        // Tool-leaf keys under common.settings.privacy.* must have all 4 fields.
        for leaf in SETTINGS_PRIVACY_TOOL_LEAVES {
            for field in TOOL_LEAF_FIELDS {
                let full = format!("common.settings.privacy.{leaf}.{field}");
                let val = get_path(&root, &full)
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("{lang}: missing {full}"));
                assert!(!val.trim().is_empty(), "{lang}: {full} is empty");
            }
        }

        // Legal citations: must cite 91/2025/QH15 and 356/2025; no key may mention 13/2023.
        let legal_basis = get_path(&root, "common.privacy.legal_basis")
            .and_then(Value::as_str)
            .expect("legal_basis");
        assert!(
            legal_basis.contains("91/2025/QH15"),
            "{lang}: common.privacy.legal_basis must cite 91/2025/QH15"
        );
        assert!(
            legal_basis.contains("356/2025"),
            "{lang}: common.privacy.legal_basis must cite 356/2025"
        );

        // Contact placeholder until Legal supplies data controller contact info.
        let contact = get_path(&root, "common.privacy.contact")
            .and_then(Value::as_str)
            .expect("contact");
        assert!(
            contact.contains("{contact}"),
            "{lang}: common.privacy.contact must use {{contact}} placeholder"
        );

        // Retention must mention 90 (DEC-146).
        let retention = get_path(&root, "common.privacy.retention")
            .and_then(Value::as_str)
            .expect("retention");
        assert!(
            retention.contains("90"),
            "{lang}: common.privacy.retention must mention 90 days"
        );

        // No key anywhere in the locale may reference Decree 13/2023.
        let mut all_strings = Vec::new();
        collect_strings(&root, "", &mut all_strings);
        for (k, v) in all_strings {
            assert!(
                !v.contains("13/2023"),
                "{lang}: key {k} must not reference repealed Decree 13/2023"
            );
        }
    }
}

// TC-UNIT-TEL-007
#[test]
fn privacy_user_guide_anchors_exist_in_both_locales() {
    for lang in ["vi", "en"] {
        let path = repo_root()
            .join("docs/05-ux/user-guide")
            .join(lang)
            .join("12-cau-hoi-thuong-gap.md");
        let content = std::fs::read_to_string(&path).expect("read user guide");
        for anchor in GUIDE_ANCHORS {
            assert!(
                content.contains(anchor),
                "{lang}: 12-cau-hoi-thuong-gap.md missing anchor {anchor}"
            );
        }
        assert!(
            !content.contains("13/2023"),
            "{lang}: 12-cau-hoi-thuong-gap.md must not reference 13/2023"
        );
    }
}
