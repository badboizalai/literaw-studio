//! SPEC-M05 T-M05-01: license gate of the Segmenter in the main model lock.
//!
//! Approvals and ONNX files below are test fixtures only; they are not Legal verdicts.

#![allow(clippy::unwrap_used)]

use std::{fs, sync::Arc};

use literaw_ai::{
    download::{ByteStream, FetchError, ModelDownloader, ModelFetcher},
    registry::{ModelRegistry, ModelState, Policy},
    runtime::{AiError, BuildProfile, Date, GateReason, Precision},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const LOCK: &str = include_str!("../../../models/models.lock.json");
const ID: &str = "mediapipe-selfie-segmenter";
const ONNX: &str = "fixture.fp32.onnx";
const WEIGHTS: &[u8] = b"fixture weights";
const PROFILES: [BuildProfile; 2] = [BuildProfile::Dev, BuildProfile::Release];

/// A gated model must never reach the network.
struct NoNetwork;

impl ModelFetcher for NoNetwork {
    fn get_range(
        &self,
        _: &str,
        _: u64,
        _: Option<&str>,
    ) -> Result<Box<dyn ByteStream>, FetchError> {
        panic!("a gated model was requested from the network")
    }

    fn is_offline(&self) -> bool {
        false
    }
}

fn today() -> Result<Date, String> {
    "2026-12-26".parse()
}

fn open(dir: &TempDir, lock: &Value, profile: BuildProfile) -> Arc<ModelRegistry> {
    let policy = Policy {
        profile,
        dev_models: false,
        app_version: "1.0.0".into(),
        bundled_lock: lock.to_string().into_bytes(),
        pubkeys: Vec::new(),
        today,
    };
    let registry =
        ModelRegistry::open(dir.path().join("bundled"), dir.path().join("store"), policy);
    Arc::new(registry.unwrap())
}

fn main_lock() -> Value {
    serde_json::from_str(LOCK).unwrap()
}

fn segmenter(lock: &mut Value) -> &mut Value {
    let models = lock["models"].as_array_mut().unwrap();
    models.iter_mut().find(|m| m["id"] == ID).unwrap()
}

/// The real entry with a fixture approval and one small fixture file.
fn approved_lock() -> Value {
    let mut lock = main_lock();
    let entry = segmenter(&mut lock);
    entry["approval"] = json!({"by": "test fixture", "on": "2026-12-26", "ref": "test fixture"});
    entry["ship"] = json!(true);
    let digits: Vec<String> = Sha256::digest(WEIGHTS)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let sha256 = digits.concat();
    entry["files"] = json!([{
        "name": ONNX, "sha256": sha256, "size": WEIGHTS.len(), "format": "onnx",
        "precision": "fp32", "url_path": "v1/fixture.fp32.onnx",
    }]);
    lock
}

fn install(dir: &TempDir, lock: &mut Value) {
    let version = segmenter(lock)["version"].as_str().unwrap().to_owned();
    let dir = dir.path().join("store").join(ID).join(version);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(ONNX), WEIGHTS).unwrap();
}

fn state(registry: &ModelRegistry) -> ModelState {
    let list = registry.list();
    list.iter().find(|s| s.entry.id == ID).unwrap().state
}

/// No session (`resolve`) and no download for a model the gate refuses.
fn assert_denied(registry: &Arc<ModelRegistry>, reason: GateReason) {
    match registry.resolve(ID, Precision::Fp32) {
        Err(AiError::Gate(got)) => assert_eq!(got, reason),
        other => panic!("expected gate {reason:?}, got {other:?}"),
    }
    let downloader = ModelDownloader::new(
        Arc::clone(registry),
        Arc::new(NoNetwork),
        "https://example.invalid".into(),
        |_| Ok(u64::MAX),
    );
    match downloader.download(ID, &|_| {}, &CancellationToken::new()) {
        Err(AiError::Gate(got)) => assert_eq!(got, reason),
        other => panic!("expected gate {reason:?}, got {other:?}"),
    }
}

// TC-INT-SEG-001
#[test]
fn main_lock_segmenter_is_approved_and_only_lacks_its_file() {
    for profile in PROFILES {
        let dir = TempDir::new().unwrap();
        let registry = open(&dir, &main_lock(), profile);
        assert_eq!(state(&registry), ModelState::Absent);
        assert!(matches!(
            registry.resolve(ID, Precision::Fp32),
            Err(AiError::ModelRequired { .. })
        ));
    }
}

// TC-INT-SEG-001
#[test]
fn ship_flag_alone_or_approval_alone_does_not_open_the_gate() {
    for profile in PROFILES {
        let dir = TempDir::new().unwrap();

        let mut lock = approved_lock();
        segmenter(&mut lock)
            .as_object_mut()
            .unwrap()
            .remove("approval");
        install(&dir, &mut lock);
        assert_denied(&open(&dir, &lock, profile), GateReason::YellowUnapproved);

        let mut lock = approved_lock();
        segmenter(&mut lock)["ship"] = json!(false);
        assert_denied(&open(&dir, &lock, profile), GateReason::NotShipped);

        let mut lock = approved_lock();
        segmenter(&mut lock)["approval"]["expires"] = json!("2026-12-25");
        assert_denied(&open(&dir, &lock, profile), GateReason::ApprovalExpired);
    }
}

// TC-INT-SEG-001
#[test]
fn approved_fixture_reports_a_missing_file_then_resolves_it() {
    for profile in PROFILES {
        let dir = TempDir::new().unwrap();
        let mut lock = approved_lock();
        let registry = open(&dir, &lock, profile);
        assert_eq!(state(&registry), ModelState::Absent);
        match registry.resolve(ID, Precision::Fp32) {
            Err(AiError::ModelRequired {
                model_id,
                size_bytes,
            }) => assert_eq!((model_id.as_str(), size_bytes), (ID, WEIGHTS.len() as u64)),
            other => panic!("expected ModelRequired, got {other:?}"),
        }

        install(&dir, &mut lock);
        assert_eq!(state(&registry), ModelState::Ready);
        registry.resolve(ID, Precision::Fp32).unwrap();
    }
}

// TC-INT-SEG-001
#[test]
fn revoked_segmenter_is_denied_even_when_approved_and_installed() {
    for profile in PROFILES {
        let dir = TempDir::new().unwrap();
        let mut lock = approved_lock();
        segmenter(&mut lock)["revoked"] = json!(true);
        install(&dir, &mut lock);
        let registry = open(&dir, &lock, profile);
        assert_eq!(state(&registry), ModelState::Revoked);
        assert_denied(&registry, GateReason::Revoked);
    }
}
