//! Integration and unit tests for SPEC-U07 onboarding state & bundled samples (T-U07-01).
//! Covers TC-INT-ONB-001 (state + samples part) and TC-UNIT-ONB-011 (samples manifest validation).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use literaw_app::commands::onboarding::{
    GpuVerdict, MAX_SAMPLES_TOTAL_BYTES, ManifestError, OnboardingAiRuntime, OnboardingGenre,
    OnboardingGpu, OnboardingGpuBackend, OnboardingGpuTier, OnboardingSkill, OnboardingState,
    OnboardingTour, TourStatus, onboarding_get_state_at, onboarding_set_state_at,
    samples_list_from, samples_open_from, validate_samples_dir,
};
use literaw_app::ipc::error::ErrorCode;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn write_sample_file(dir: &Path, name: &str, bytes: &[u8]) -> (u32, String) {
    fs::write(dir.join(name), bytes).unwrap();
    (u32::try_from(bytes.len()).unwrap(), sha256_hex(bytes))
}

// TC-INT-ONB-001: onboarding_get_state returns defaults when missing; onboarding_set_state
// writes atomically (tmp + rename) and roundtrips cleanly.
#[test]
fn onboarding_state_missing_then_atomic_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let state_path = dir.path().join("LiteRAW").join("onboarding.json");

    let initial = onboarding_get_state_at(&state_path).unwrap();
    assert_eq!(initial, OnboardingState::default());
    assert_eq!(initial.schema, 1);
    assert_eq!(initial.setup_version, None);
    assert!(!initial.skipped);
    assert!(initial.genres.is_empty());
    assert!(initial.coach_marks_enabled);
    assert!(initial.coach_marks_seen.is_empty());
    assert!(!state_path.exists());

    let updated = OnboardingState {
        schema: 1,
        setup_version: Some(1),
        skipped: false,
        genres: vec![
            OnboardingGenre::Portrait,
            OnboardingGenre::Wedding,
            OnboardingGenre::Yearbook,
        ],
        skill: Some(OnboardingSkill::Hobbyist),
        gpu: Some(OnboardingGpu {
            verdict: GpuVerdict::Ready,
            tier: Some(OnboardingGpuTier::B),
            adapter_name: Some("NVIDIA GeForce RTX 3060".to_owned()),
            backend: Some(OnboardingGpuBackend::Dx12),
            warp: false,
            selftest_ms: Some(420),
            ai: OnboardingAiRuntime::Directml,
            checked_at: "2026-12-25T10:00:00Z".to_owned(),
        }),
        tour: Some(OnboardingTour {
            status: Some(TourStatus::Finished),
            last_step: Some("export".to_owned()),
            skipped_steps: Some(vec![]),
        }),
        coach_marks_enabled: true,
        coach_marks_seen: vec!["cm01".to_owned(), "cm02".to_owned()],
    };

    onboarding_set_state_at(&state_path, &updated).unwrap();
    assert!(state_path.exists());
    // No leftover temp files in the directory.
    let entries: Vec<String> = fs::read_dir(state_path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["onboarding.json".to_owned()]);

    let loaded = onboarding_get_state_at(&state_path).unwrap();
    assert_eq!(loaded, updated);
}

// TC-INT-ONB-001: corrupt JSON is renamed to `.corrupt-<ts>` and defaults are returned.
#[test]
fn onboarding_state_corrupt_json_is_backed_up_and_returns_default() {
    let dir = tempfile::tempdir().unwrap();
    let state_path = dir.path().join("onboarding.json");
    fs::write(&state_path, "{ not valid json").unwrap();

    let loaded = onboarding_get_state_at(&state_path).unwrap();
    assert_eq!(loaded, OnboardingState::default());
    assert!(!state_path.exists());

    let backups: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("onboarding.json.corrupt-"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        fs::read_to_string(dir.path().join(&backups[0])).unwrap(),
        "{ not valid json"
    );
}

// TC-INT-ONB-001: onboarding_set_state rejects invalid payloads with E_INVALID_ARG.
#[test]
fn onboarding_set_state_rejects_invalid_state() {
    let dir = tempfile::tempdir().unwrap();
    let state_path = dir.path().join("onboarding.json");

    // Wrong schema version.
    let bad_schema = OnboardingState {
        schema: 2,
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &bad_schema)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    // setupVersion == 0 (minimum is 1).
    let bad_setup = OnboardingState {
        setup_version: Some(0),
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &bad_setup)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    // More than 3 genres.
    let too_many_genres = OnboardingState {
        genres: vec![
            OnboardingGenre::Portrait,
            OnboardingGenre::Wedding,
            OnboardingGenre::Yearbook,
            OnboardingGenre::Studio,
        ],
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &too_many_genres)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    // Duplicate genres.
    let dup_genres = OnboardingState {
        genres: vec![OnboardingGenre::Portrait, OnboardingGenre::Portrait],
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &dup_genres)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    // Invalid coach mark id.
    let bad_cm = OnboardingState {
        coach_marks_seen: vec!["cm08".to_owned()],
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &bad_cm)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    // Duplicate coach mark id.
    let dup_cm = OnboardingState {
        coach_marks_seen: vec!["cm01".to_owned(), "cm01".to_owned()],
        ..OnboardingState::default()
    };
    assert_eq!(
        onboarding_set_state_at(&state_path, &dup_cm)
            .unwrap_err()
            .code,
        ErrorCode::InvalidArg
    );

    assert!(!state_path.exists());
}

// TC-INT-ONB-001: samples_list reads manifest; samples_open copies atomically, is idempotent
// via SHA-256, repairs corrupted copies, and rejects unknown IDs with E_NOT_FOUND.
#[test]
fn samples_list_and_open_are_idempotent_and_reject_unknown_id() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();

    let payload = b"DUMMY-RAW-CONTENT-FOR-TEST-0123456789";
    let (bytes, sha) = write_sample_file(src.path(), "portrait_window_light.dng", payload);
    let manifest = serde_json::json!({
        "version": 1,
        "samples": [
            {
                "id": "portrait_window_light",
                "file": "portrait_window_light.dng",
                "bytes": bytes,
                "sha256": sha,
                "hasFace": true,
                "license": "CC0-1.0",
                "source": "https://example.invalid/cc0-portrait",
                "modelRelease": "MR-2026-001"
            }
        ]
    });
    fs::write(
        src.path().join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let listed = samples_list_from(src.path()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "portrait_window_light");
    assert_eq!(listed[0].file, "portrait_window_light.dng");
    assert_eq!(listed[0].bytes, bytes);
    assert!(listed[0].has_face);

    // Unknown id is rejected with E_NOT_FOUND.
    let err = samples_open_from(src.path(), dst.path(), "../secret").unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    let err2 = samples_open_from(src.path(), dst.path(), "nonexistent").unwrap_err();
    assert_eq!(err2.code, ErrorCode::NotFound);

    // First open copies the file.
    let first = samples_open_from(src.path(), dst.path(), "portrait_window_light").unwrap();
    let copied_path = PathBuf::from(&first.path);
    assert!(copied_path.starts_with(dst.path()));
    assert_eq!(fs::read(&copied_path).unwrap(), payload);

    // Second open is idempotent (same path, does not rewrite when SHA-256 matches).
    let mtime_before = fs::metadata(&copied_path).unwrap().modified().unwrap();
    let second = samples_open_from(src.path(), dst.path(), "portrait_window_light").unwrap();
    assert_eq!(second.path, first.path);
    let mtime_after = fs::metadata(&copied_path).unwrap().modified().unwrap();
    assert_eq!(mtime_before, mtime_after);

    // If the cached copy is corrupted, samples_open detects SHA-256 mismatch and restores it.
    fs::write(&copied_path, b"corrupted").unwrap();
    let repaired = samples_open_from(src.path(), dst.path(), "portrait_window_light").unwrap();
    assert_eq!(repaired.path, first.path);
    assert_eq!(fs::read(&copied_path).unwrap(), payload);
}

// TC-UNIT-ONB-011: real repo `resources/samples/` manifest passes validation (initially empty).
#[test]
fn repo_samples_manifest_is_valid() {
    let repo_samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/samples");
    let manifest =
        validate_samples_dir(&repo_samples).expect("repo samples manifest must be valid");
    assert_eq!(manifest.version, 1);
}

// TC-UNIT-ONB-011: manifest validator enforces empty OR 3..=5 RAWs, <= 40 MB, CC0 + source,
// and hasFace -> modelRelease.
#[test]
#[allow(clippy::too_many_lines)]
fn samples_manifest_validator_enforces_all_rules() {
    // 1. Valid 3-sample bundle passes.
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("LICENSE"), "CC0-1.0 Public Domain\n").unwrap();
    let (b1, s1) = write_sample_file(dir.path(), "portrait_window_light.dng", b"raw1");
    let (b2, s2) = write_sample_file(dir.path(), "street_night.cr3", b"raw2");
    let (b3, s3) = write_sample_file(dir.path(), "landscape_dawn.nef", b"raw3");

    let valid_manifest = serde_json::json!({
        "version": 1,
        "samples": [
            {
                "id": "portrait_window_light",
                "file": "portrait_window_light.dng",
                "bytes": b1,
                "sha256": s1,
                "hasFace": true,
                "license": "CC0-1.0",
                "source": "https://example.invalid/1",
                "modelRelease": "MR-2026-001"
            },
            {
                "id": "street_night",
                "file": "street_night.cr3",
                "bytes": b2,
                "sha256": s2,
                "hasFace": false,
                "license": "CC0-1.0",
                "source": "https://example.invalid/2"
            },
            {
                "id": "landscape_dawn",
                "file": "landscape_dawn.nef",
                "bytes": b3,
                "sha256": s3,
                "hasFace": false,
                "license": "CC0-1.0",
                "source": "https://example.invalid/3"
            }
        ]
    });
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&valid_manifest).unwrap(),
    )
    .unwrap();
    assert!(validate_samples_dir(dir.path()).is_ok());

    // 2. Only 2 samples -> rejected (must be empty or 3..=5).
    let mut two = valid_manifest.clone();
    two["samples"].as_array_mut().unwrap().pop();
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&two).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        validate_samples_dir(dir.path()),
        Err(ManifestError::InvalidCount(2))
    ));

    // 3. hasFace=true without modelRelease -> rejected.
    let mut missing_release = valid_manifest.clone();
    missing_release["samples"][0]
        .as_object_mut()
        .unwrap()
        .remove("modelRelease");
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&missing_release).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        validate_samples_dir(dir.path()),
        Err(ManifestError::MissingModelRelease(_))
    ));

    // 4. Non-CC0 license -> rejected.
    let mut bad_license = valid_manifest.clone();
    bad_license["samples"][1]["license"] = serde_json::json!("CC-BY-4.0");
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&bad_license).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        validate_samples_dir(dir.path()),
        Err(ManifestError::InvalidLicense(_))
    ));

    // 5. Missing source -> rejected.
    let mut missing_source = valid_manifest.clone();
    missing_source["samples"][1]["source"] = serde_json::json!("   ");
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&missing_source).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        validate_samples_dir(dir.path()),
        Err(ManifestError::MissingSource(_))
    ));

    // 6. Total size > 40 MB -> rejected.
    let mut oversized = valid_manifest;
    oversized["samples"][0]["bytes"] = serde_json::json!(MAX_SAMPLES_TOTAL_BYTES + 1);
    fs::write(
        dir.path().join("manifest.json"),
        serde_json::to_vec_pretty(&oversized).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        validate_samples_dir(dir.path()),
        Err(ManifestError::TotalSizeExceeded(_))
    ));
}

// TC-INT-ONB-001 (REQ-U07-23): corrupt state / sample errors never log user paths.
#[test]
fn onboarding_logs_never_contain_user_paths() {
    use std::sync::{Arc, Mutex};
    use tracing::Subscriber;
    use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

    struct Capture(Arc<Mutex<Vec<String>>>);
    impl<S: Subscriber> Layer<S> for Capture {
        fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
            struct Msg(String);
            impl tracing::field::Visit for Msg {
                fn record_debug(
                    &mut self,
                    field: &tracing::field::Field,
                    value: &dyn std::fmt::Debug,
                ) {
                    use std::fmt::Write as _;
                    let _ = write!(self.0, "{}={value:?} ", field.name());
                }
            }
            let mut m = Msg(String::new());
            event.record(&mut m);
            self.0.lock().unwrap().push(m.0);
        }
    }

    let logs = Arc::new(Mutex::new(Vec::new()));
    let subscriber = tracing_subscriber::registry().with(Capture(Arc::clone(&logs)));

    let dir = tempfile::tempdir().unwrap();
    let secret_dir = dir.path().join("SecretUser_98765");
    fs::create_dir_all(&secret_dir).unwrap();
    let state_path = secret_dir.join("onboarding.json");
    fs::write(&state_path, "{ broken").unwrap();

    tracing::subscriber::with_default(subscriber, || {
        let _ = onboarding_get_state_at(&state_path).unwrap();
    });

    let captured = logs.lock().unwrap();
    assert!(!captured.is_empty());
    for line in captured.iter() {
        assert!(
            !line.contains("SecretUser_98765"),
            "log leaked user path: {line}"
        );
    }
}
