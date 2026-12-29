//! Manifest validation tests for SPEC-R02 T-R02-14 (`TC-INT-BLM-006`).
#![allow(clippy::expect_used)]

use beauty_eval::{
    BlemishManifest, FaceEntry, Lighting, ManifestError, MonkGroup, ReleaseScope, ReleaseStatus,
    SampleEntry, SourceType, Split, SpotEntry, SpotKind, validate_manifest,
};

fn valid_sample(idx: usize, subject_idx: usize, split: Split, monk_score: u8) -> SampleEntry {
    let monk_group = MonkGroup::from_score(monk_score).expect("valid monk score");
    SampleEntry {
        sample_id: format!("smpl_{idx:04}"),
        subject_id: format!("subj_{subject_idx:04}"),
        split,
        sha256: format!("{idx:064x}"),
        source_type: SourceType::VolunteerShoot,
        release_id: format!("REL-2026-{subject_idx:04}"),
        release_scopes: vec![ReleaseScope::Testing],
        release_status: ReleaseStatus::Active,
        lighting: Lighting::Studio,
        annotators: vec!["qa_alice".to_string(), "qa_bob".to_string()],
        had_disagreement: false,
        adjudicator: None,
        faces: vec![FaceEntry {
            face_id: 0,
            monk_score,
            monk_group,
            valid_metrics: true,
            spots: vec![SpotEntry {
                x: 0.45,
                y: 0.52,
                r: 0.012,
                kind: SpotKind::Acne,
            }],
        }],
    }
}

fn valid_manifest(samples: Vec<SampleEntry>) -> BlemishManifest {
    BlemishManifest {
        schema_version: 1,
        dataset_version: "testdata-r02-v1.0".to_string(),
        purpose: "qa_eval_only_no_v1_training".to_string(),
        samples,
    }
}

// TC-INT-BLM-006
#[test]
fn rejects_sample_missing_testing_release() {
    let mut missing_id = valid_sample(1, 1, Split::Holdout40, 4);
    missing_id.release_id.clear();
    let err = validate_manifest(&valid_manifest(vec![missing_id]))
        .expect_err("empty release_id must be rejected");
    assert_eq!(
        err,
        ManifestError::MissingReleaseId {
            sample_id: "smpl_0001".to_string()
        }
    );

    let mut missing_scope = valid_sample(2, 2, Split::Holdout40, 4);
    missing_scope.release_scopes = vec![ReleaseScope::DocsMarketing];
    let err = validate_manifest(&valid_manifest(vec![missing_scope]))
        .expect_err("release without testing scope must be rejected");
    assert_eq!(
        err,
        ManifestError::MissingTestingScope {
            sample_id: "smpl_0002".to_string()
        }
    );

    let mut revoked = valid_sample(3, 3, Split::Holdout40, 4);
    revoked.release_status = ReleaseStatus::Revoked;
    let err = validate_manifest(&valid_manifest(vec![revoked]))
        .expect_err("revoked release must be rejected");
    assert_eq!(
        err,
        ManifestError::InactiveRelease {
            sample_id: "smpl_0003".to_string(),
            status: ReleaseStatus::Revoked,
        }
    );
}

// TC-INT-BLM-006
#[test]
fn rejects_user_photos_and_filesystem_paths() {
    let mut user_photo = valid_sample(1, 1, Split::Tune60, 5);
    user_photo.source_type = SourceType::UserPhoto;
    let err = validate_manifest(&valid_manifest(vec![user_photo]))
        .expect_err("user photos must be rejected");
    assert_eq!(
        err,
        ManifestError::UserPhotoForbidden {
            sample_id: "smpl_0001".to_string()
        }
    );

    let mut path_leak = valid_sample(2, 2, Split::Tune60, 5);
    path_leak.sample_id = "/home/user/photos/face.raf".to_string();
    let err = validate_manifest(&valid_manifest(vec![path_leak]))
        .expect_err("filesystem path in sample_id must be rejected");
    assert_eq!(
        err,
        ManifestError::PathLeakage {
            sample_id: "/home/user/photos/face.raf".to_string()
        }
    );
}

// TC-INT-BLM-006
#[test]
fn rejects_subject_leakage_across_60_40_split() {
    let s1 = valid_sample(1, 42, Split::Tune60, 3);
    let s2 = valid_sample(2, 42, Split::Holdout40, 3);
    let err = validate_manifest(&valid_manifest(vec![s1, s2]))
        .expect_err("same subject in both tune_60 and holdout_40 must be rejected");
    assert_eq!(
        err,
        ManifestError::SubjectSplitLeakage {
            subject_id: "subj_0042".to_string()
        }
    );
}

// TC-INT-BLM-006
#[test]
fn enforces_two_annotators_and_third_adjudicator_on_disagreement() {
    let mut one_annotator = valid_sample(1, 1, Split::Holdout40, 6);
    one_annotator.annotators = vec!["qa_alice".to_string()];
    let err = validate_manifest(&valid_manifest(vec![one_annotator]))
        .expect_err("single annotator must be rejected");
    assert_eq!(
        err,
        ManifestError::InsufficientAnnotators {
            sample_id: "smpl_0001".to_string()
        }
    );

    let mut unresolved = valid_sample(2, 2, Split::Holdout40, 6);
    unresolved.had_disagreement = true;
    unresolved.adjudicator = Some("qa_alice".to_string());
    let err = validate_manifest(&valid_manifest(vec![unresolved]))
        .expect_err("adjudicator must be a 3rd independent person");
    assert_eq!(
        err,
        ManifestError::MissingAdjudicator {
            sample_id: "smpl_0002".to_string()
        }
    );
}

// TC-INT-BLM-006
#[test]
fn reports_section8_holdout_coverage_and_insufficient_monk_groups() {
    // 150 tune_60 + 120 holdout_40 (30 per Monk group) => meets §8 minimums.
    let mut samples = Vec::new();
    let monk_scores = [2u8, 4, 6, 9];
    for i in 0..150 {
        samples.push(valid_sample(i, i, Split::Tune60, monk_scores[i % 4]));
    }
    for i in 0..120 {
        samples.push(valid_sample(
            150 + i,
            150 + i,
            Split::Holdout40,
            monk_scores[i % 4],
        ));
    }
    let cov = validate_manifest(&valid_manifest(samples)).expect("valid manifest");
    assert_eq!(cov.total_images, 270);
    assert_eq!(cov.holdout_images, 120);
    assert!(cov.insufficient_monk_groups.is_empty());
    assert!(cov.meets_section8_minimums);

    // Small manifest: valid structurally, but reports insufficient Monk groups.
    let small = valid_manifest(vec![valid_sample(1, 1, Split::Holdout40, 2)]);
    let cov = validate_manifest(&small).expect("structurally valid");
    assert!(!cov.meets_section8_minimums);
    assert_eq!(cov.insufficient_monk_groups.len(), 4);
}

// TC-INT-BLM-006
#[test]
fn schema_file_is_valid_json_and_requires_release_fields() {
    let raw = include_str!("../labeling/blemish_manifest.schema.json");
    let schema: serde_json::Value =
        serde_json::from_str(raw).expect("blemish_manifest.schema.json must be valid JSON");
    let required = schema["$defs"]["sample"]["required"]
        .as_array()
        .expect("sample.required array");
    for field in [
        "subject_id",
        "split",
        "sha256",
        "release_id",
        "release_scopes",
        "release_status",
        "annotators",
    ] {
        assert!(
            required.iter().any(|v| v.as_str() == Some(field)),
            "schema missing required field {field}"
        );
    }
}
