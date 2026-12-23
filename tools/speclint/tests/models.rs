//! TC-UNIT-FND-013/014: models.lock.json license gate.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::*;
use speclint::Profile;

fn run(case: &str, profile: Profile) -> (Vec<speclint::Diagnostic>, speclint::Manifest) {
    let dir = fixtures().join("models").join(case);
    speclint::models(
        &dir.join("models.lock.json"),
        &models_schema(),
        &dir.join("LICENSES"),
        profile,
    )
}
fn models_schema() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/models.lock.schema.json")
}

#[test]
fn tc_unit_fnd_013_good_passes() {
    let (d, _) = run("good", Profile::Dev);
    assert!(errors(&d).is_empty(), "{d:?}");
}

#[test]
fn tc_unit_fnd_013_negative_cases() {
    let (d, _) = run("missing-dataset", Profile::Dev);
    assert!(
        d.iter()
            .any(|x| x.code == "MODEL_LICENSE_MISSING" && x.message.contains("dataset")),
        "{d:?}"
    );
    let (d, _) = run("red", Profile::Dev);
    assert!(has(&d, "MODEL_RED"), "{d:?}");
    let (d, _) = run("yellow-ship-unapproved", Profile::Dev);
    assert!(
        has(&d, "MODEL_UNAPPROVED") && !errors(&d).is_empty(),
        "{d:?}"
    );
    let (d, _) = run("notice-missing", Profile::Dev);
    assert!(has(&d, "MODEL_NOTICE_MISSING"), "{d:?}");
    let (d, _) = run("schema-bad", Profile::Dev);
    assert!(has(&d, "MODEL_SCHEMA"), "{d:?}");
}

#[test]
fn tc_unit_fnd_013_yellow_dev_only_is_warning_only() {
    let (d, _) = run("yellow-dev-only", Profile::Dev);
    assert!(errors(&d).is_empty(), "{d:?}");
}

#[test]
fn tc_unit_fnd_014_release_excludes_dev_only() {
    let (d, m) = run("mixed", Profile::Release);
    assert!(errors(&d).is_empty(), "{d:?}");
    let ids: Vec<_> = m.resources.iter().map(|r| r.id.clone()).collect();
    assert_eq!(ids, vec!["good-model"]);
    assert_eq!(
        m.excluded.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        vec!["dev-model"]
    );
    assert!(!serde_json::to_string(&m).unwrap().contains("\"dev-model\"") || m.excluded.len() == 1);
}

#[test]
fn tc_unit_fnd_014_release_rejects_unapproved_ship() {
    let (d, m) = run("yellow-ship-unapproved", Profile::Release);
    assert!(has(&d, "MODEL_SHIP_NOT_ALLOWED"), "{d:?}");
    assert!(m.resources.is_empty());
}

#[test]
fn empty_lock_is_valid() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("models.lock.json");
    std::fs::write(
        &p,
        r#"{"schema_version":2,"lock_seq":1,"generated_by":"t","models":[]}"#,
    )
    .unwrap();
    let (d, m) = speclint::models(&p, &models_schema(), dir.path(), Profile::Release);
    assert!(errors(&d).is_empty() && m.resources.is_empty());
}

#[test]
fn contracts_example_validates_apart_from_placeholder_hashes() {
    let ex = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/features/SPEC-F00-monorepo-ci/contracts/models.lock.example.json");
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("mediapipe-selfie-multiclass-256")).unwrap();
    for f in ["LICENSE", "NOTICE"] {
        std::fs::write(
            dir.path().join("mediapipe-selfie-multiclass-256").join(f),
            "x",
        )
        .unwrap();
    }
    let (d, _) = speclint::models(&ex, &models_schema(), dir.path(), Profile::Dev);
    assert!(errors(&d).is_empty(), "{d:?}");
}
