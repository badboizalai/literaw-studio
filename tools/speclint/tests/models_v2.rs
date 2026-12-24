//! TC-UNIT-AIRT-007: models.lock schema v2 (CHG-0034).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::*;
use serde_json::{Value, json};
use speclint::{Diagnostic, Profile};

fn repo(p: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(p)
}

/// The SPEC-M02 v2 example with its placeholder hashes made valid.
fn v2() -> Value {
    let raw = std::fs::read_to_string(repo(
        "specs/features/SPEC-M02-ai-runtime-model-registry/contracts/models.lock.m02.example.json",
    ))
    .unwrap()
    .replace("TODO-placeholder", &"a".repeat(64));
    serde_json::from_str(&raw).unwrap()
}

fn run(lock: &Value, profile: Profile) -> Vec<Diagnostic> {
    let dir = tempfile::tempdir().unwrap();
    let lic = dir.path().join("example-segmenter");
    std::fs::create_dir_all(&lic).unwrap();
    for f in ["LICENSE", "NOTICE"] {
        std::fs::write(lic.join(f), "x").unwrap();
    }
    let p = dir.path().join("models.lock.json");
    std::fs::write(&p, serde_json::to_string_pretty(lock).unwrap()).unwrap();
    speclint::models(
        &p,
        &repo("models/models.lock.schema.json"),
        dir.path(),
        profile,
    )
    .0
}

#[test]
fn tc_unit_airt_007_v1_dev_lock_is_valid() {
    let (d, _) = speclint::models(
        &repo("models/models.lock.json"),
        &repo("models/models.lock.schema.json"),
        &repo("models/LICENSES"),
        Profile::Dev,
    );
    assert!(errors(&d).is_empty(), "{d:?}");
}

#[test]
fn tc_unit_airt_007_v2_is_valid_in_both_profiles() {
    for profile in [Profile::Dev, Profile::Release] {
        let d = run(&v2(), profile);
        assert!(errors(&d).is_empty(), "{d:?}");
    }
}

#[test]
fn tc_unit_airt_007_v2_ship_entry_needs_io_requirements_adapter_and_location() {
    for key in ["io", "requirements", "pre_post_impl", "url_path"] {
        let mut lock = v2();
        let m = &mut lock["models"][0];
        let obj = if key == "url_path" {
            &mut m["files"][0]
        } else {
            m
        };
        obj.as_object_mut().unwrap().remove(key);
        let d = run(&lock, Profile::Dev);
        assert!(has(&d, "MODEL_IO_MISSING"), "{key}: {d:?}");
    }
}

#[test]
fn tc_unit_airt_007_v2_needs_lock_seq() {
    let mut lock = v2();
    lock.as_object_mut().unwrap().remove("lock_seq");
    let d = run(&lock, Profile::Dev);
    assert!(has(&d, "MODEL_SCHEMA"), "{d:?}");
}

#[test]
fn tc_unit_airt_007_v2_rejects_unknown_provider() {
    let mut lock = v2();
    lock["models"][0]["requirements"]["providers"] = json!(["winml"]);
    let d = run(&lock, Profile::Dev);
    assert!(has(&d, "MODEL_SCHEMA"), "{d:?}");
}

#[test]
fn tc_unit_airt_007_release_rejects_v1() {
    let d = run(
        &json!({"schema_version": 1, "generated_by": "t", "models": []}),
        Profile::Release,
    );
    assert!(has(&d, "MODEL_SCHEMA"), "{d:?}");
}

#[test]
fn tc_unit_airt_007_migrate_v2_keeps_layout_and_lists_gaps() {
    // The repo lock is v2 since T-M03-01; rebuild its v1 header as the migration input.
    let v1 = std::fs::read_to_string(repo("models/models.lock.json"))
        .unwrap()
        .replacen("\"schema_version\": 2,", "\"schema_version\": 1,", 1)
        .replacen("\n  \"lock_seq\": 1,", "", 1);
    let (out, d) = speclint::migrate_v2(std::path::Path::new("lock"), &v1).unwrap();
    let doc: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["schema_version"], 2);
    assert_eq!(doc["lock_seq"], 1);
    assert_eq!(out.lines().count(), v1.lines().count() + 1);
    assert!(d.is_empty(), "dev entries do not ship: {d:?}");
    assert_eq!(
        speclint::migrate_v2(std::path::Path::new("lock"), &out)
            .unwrap()
            .0,
        out
    );

    let ship = r#"{"schema_version": 1, "generated_by": "t", "models": [{"id": "m", "ship": true, "files": []}]}"#;
    let (_, d) = speclint::migrate_v2(std::path::Path::new("lock"), ship).unwrap();
    assert!(
        has(&d, "MODEL_IO_MISSING") && errors(&d).is_empty(),
        "{d:?}"
    );

    assert!(speclint::migrate_v2(std::path::Path::new("lock"), "{}").is_err());
}
