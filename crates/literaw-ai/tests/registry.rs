//! SPEC-M02 T-M02-04: model registry, integrity check, signed lock updates.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ed25519_dalek::{Signer, SigningKey};
use literaw_ai::{
    registry::{ModelRegistry, ModelState, Policy},
    runtime::{AiError, BuildProfile, Date, GateReason, ModelLock, Precision},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const FP32: &[u8] = b"fp32 weights";
const FP16: &[u8] = b"fp16 weights";
const ID: &str = "test-model";

/// Test-only keys; no production key is used here.
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn sign(bytes: &[u8]) -> Vec<u8> {
    key(1).sign(bytes).to_bytes().to_vec()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digits: Vec<String> = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    digits.concat()
}

/// A GREEN, shipped entry with one fp32 and one fp16 file.
fn entry() -> Value {
    let license = json!({"id": "Apache-2.0", "evidence": [{"ref": "test", "grade": "primary"}]});
    json!({
        "id": ID, "version": "1.0.0", "task": "other",
        "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
        "licenses": {"code": license, "weights": license, "dataset": license},
        "verdict": "GREEN", "commercial": "yes",
        "files": [
            {"name": "m.fp32.onnx", "sha256": sha256_hex(FP32), "size": FP32.len(),
             "format": "onnx", "precision": "fp32"},
            {"name": "m.fp16.onnx", "sha256": sha256_hex(FP16), "size": FP16.len(),
             "format": "onnx", "precision": "fp16"},
        ],
        "notice_files": [], "ship": true, "dev_only": false,
    })
}

fn lock(seq: u64, entries: &[Value]) -> Vec<u8> {
    json!({
        "schema_version": 2, "lock_seq": seq, "generated_by": "test", "models": entries,
    })
    .to_string()
    .into_bytes()
}

fn today() -> Result<Date, String> {
    "2026-12-22".parse()
}

struct Fixture {
    dir: TempDir,
    policy: Policy,
}

impl Fixture {
    fn new(bundled_lock: Vec<u8>) -> Self {
        Self {
            dir: TempDir::new().unwrap(),
            policy: Policy {
                profile: BuildProfile::Release,
                dev_models: false,
                app_version: "1.2.0".into(),
                bundled_lock,
                pubkeys: vec![
                    key(1).verifying_key().to_bytes(),
                    key(2).verifying_key().to_bytes(),
                ],
                today,
            },
        }
    }

    fn bundled(&self) -> PathBuf {
        self.dir.path().join("bundled")
    }

    fn store(&self) -> PathBuf {
        self.dir.path().join("store")
    }

    /// Starts a new "process": nothing is cached in memory.
    fn open(&self) -> ModelRegistry {
        ModelRegistry::open(self.bundled(), self.store(), self.policy.clone()).unwrap()
    }
}

fn put(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = root.join(ID).join("1.0.0");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

/// Why a lock was refused.
fn lock_error<T: std::fmt::Debug>(result: Result<T, AiError>) -> String {
    match result {
        Err(AiError::Lock(reason)) => reason,
        other => panic!("expected AiError::Lock, got {other:?}"),
    }
}

fn state(r: &ModelRegistry) -> ModelState {
    r.list()[0].state
}

// TC-UNIT-AIRT-002
#[test]
fn update_with_a_bad_signature_is_dropped() {
    let fx = Fixture::new(lock(1, &[entry()]));
    let reg = fx.open();
    let bytes = lock(2, &[]);
    let sig = sign(&bytes);

    let mut tampered = bytes.clone();
    tampered.push(b' ');
    let mut flipped = sig.clone();
    flipped[0] ^= 1;
    let mut long = sig.clone();
    long.push(0);
    for (name, bytes, sig) in [
        ("changed bytes", &tampered, sig),
        ("changed signature", &bytes, flipped),
        (
            "foreign key",
            &bytes,
            key(3).sign(&bytes).to_bytes().to_vec(),
        ),
        ("empty signature", &bytes, vec![]),
        ("trailing byte", &bytes, long),
    ] {
        let err = lock_error(reg.apply_signed_lock(bytes, &sig));
        assert!(err.contains("signature"), "{name}: {err}");
    }
    assert_eq!(reg.list().len(), 1, "the active lock must stay");
    assert!(!fx.store().join("models.lock.json").exists());
}

// TC-UNIT-AIRT-002
#[test]
fn update_must_increase_lock_seq() {
    let fx = Fixture::new(lock(5, &[entry()]));
    let reg = fx.open();
    for seq in [4, 5] {
        let bytes = lock(seq, &[]);
        let err = lock_error(reg.apply_signed_lock(&bytes, &sign(&bytes)));
        assert!(err.contains("rollback"), "{err}");
    }
    assert_eq!(reg.list().len(), 1);
}

// TC-UNIT-AIRT-002: either embedded key signs; the update survives a restart.
#[test]
fn valid_update_is_applied_and_reloaded() {
    for signer in [1, 2] {
        let fx = Fixture::new(lock(1, &[entry()]));
        let bytes = lock(2, &[]);
        let sig = key(signer).sign(&bytes).to_bytes();
        let reg = fx.open();
        assert_eq!(reg.apply_signed_lock(&bytes, &sig).unwrap(), 2);
        assert!(reg.list().is_empty());
        assert!(fx.open().list().is_empty());
        // Replaying the same update is a rollback.
        assert!(reg.apply_signed_lock(&bytes, &sig).is_err());
    }
}

// TC-UNIT-AIRT-002: the cached copy is not trusted more than the network one.
#[test]
fn cached_update_is_verified_again_at_startup() {
    let good = lock(9, &[]);
    let old = lock(2, &[]);
    for (name, bytes, sig) in [
        ("tampered", lock(10, &[]), Some(sign(&good))),
        ("no signature", good.clone(), None),
        ("older than bundled", old.clone(), Some(sign(&old))),
    ] {
        let fx = Fixture::new(lock(3, &[entry()]));
        fs::create_dir_all(fx.store()).unwrap();
        fs::write(fx.store().join("models.lock.json"), bytes).unwrap();
        if let Some(sig) = sig {
            fs::write(fx.store().join("models.lock.json.sig"), sig).unwrap();
        }
        assert_eq!(fx.open().list().len(), 1, "{name}: bundled lock expected");
    }
}

// TC-UNIT-AIRT-002
#[test]
fn update_respects_min_app_version() {
    let fx = Fixture::new(lock(1, &[]));
    let reg = fx.open();
    let apply = |seq: u64, min: &str| {
        let mut v: Value = serde_json::from_slice(&lock(seq, &[])).unwrap();
        v["min_app_version"] = json!(min);
        let bytes = v.to_string().into_bytes();
        reg.apply_signed_lock(&bytes, &sign(&bytes))
    };
    for min in ["1.2.1", "1.10.0", "2.0.0"] {
        let err = lock_error(apply(2, min));
        assert!(err.contains("needs app version"), "{err}");
    }
    assert!(lock_error(apply(2, "soon")).contains("bad version"));
    assert_eq!(apply(2, "1.2.0").unwrap(), 2);
    assert_eq!(apply(3, "0.9.9").unwrap(), 3);
}

// TC-UNIT-AIRT-002: until real keys are embedded, production refuses every update.
#[test]
fn no_embedded_key_means_no_update() {
    let mut fx = Fixture::new(lock(1, &[]));
    fx.policy.pubkeys.clear();
    let bytes = lock(2, &[]);
    let err = lock_error(fx.open().apply_signed_lock(&bytes, &sign(&bytes)));
    assert!(err.contains("signature"), "{err}");
}

// TC-UNIT-AIRT-002: a signed update can revoke, but cannot enable dev_only entries.
#[test]
fn update_entries_are_gated_as_release_even_in_dev_builds() {
    let mut dev = entry();
    dev["ship"] = json!(false);
    dev["dev_only"] = json!(true);
    let mut fx = Fixture::new(lock(1, &[dev.clone()]));
    fx.policy.profile = BuildProfile::Dev;
    fx.policy.dev_models = true;
    put(&fx.store(), "m.fp32.onnx", FP32);
    let reg = fx.open();
    assert_eq!(state(&reg), ModelState::Ready);

    let bytes = lock(2, &[dev]);
    reg.apply_signed_lock(&bytes, &sign(&bytes)).unwrap();
    assert_eq!(state(&reg), ModelState::Blocked);
    assert!(matches!(
        reg.resolve(ID, Precision::Fp32),
        Err(AiError::Gate(GateReason::DevOnlyInRelease))
    ));
}

// TC-INT-AIRT-002, TC-INT-AI-009
#[test]
fn one_changed_byte_quarantines_the_file() {
    for in_bundle in [false, true] {
        let fx = Fixture::new(lock(1, &[entry()]));
        let root = if in_bundle { fx.bundled() } else { fx.store() };
        let mut bad = FP32.to_vec();
        bad[3] ^= 1;
        let path = put(&root, "m.fp32.onnx", &bad);
        let reg = fx.open();

        let err = reg.resolve(ID, Precision::Fp32).unwrap_err();
        assert!(matches!(err, AiError::Integrity { .. }), "{err:?}");
        assert!(!path.exists());
        let quarantined = path.with_file_name("m.fp32.onnx.quarantine");
        assert_eq!(fs::read(quarantined).unwrap(), bad);
        // Now the file is missing, so the feature can ask for a new download.
        assert!(matches!(
            reg.resolve(ID, Precision::Fp32),
            Err(AiError::ModelRequired { .. })
        ));

        put(&root, "m.fp32.onnx", FP32);
        assert_eq!(reg.resolve(ID, Precision::Fp32).unwrap().path, path);
        assert_eq!(state(&reg), ModelState::Ready);
    }
}

// TC-INT-AIRT-002: a bad bundled copy that cannot be moved away (read-only install folder) must
// not hide a good copy in the store.
#[test]
fn stuck_corrupt_bundled_file_does_not_hide_the_stored_one() {
    let mut same_size = FP32.to_vec();
    same_size[3] ^= 1;
    for bad in [same_size, b"truncated".to_vec()] {
        let fx = Fixture::new(lock(1, &[entry()]));
        let bundled = put(&fx.bundled(), "m.fp32.onnx", &bad);
        // A non-empty folder in the way makes the quarantine rename fail on every OS.
        fs::create_dir_all(bundled.with_file_name("m.fp32.onnx.quarantine/x")).unwrap();
        let reg = fx.open();
        assert!(matches!(
            reg.resolve(ID, Precision::Fp32),
            Err(AiError::Integrity { .. })
        ));
        assert!(bundled.exists(), "the test needs the quarantine to fail");

        let stored = put(&fx.store(), "m.fp32.onnx", FP32);
        assert_eq!(state(&reg), ModelState::Ready);
        for _ in 0..2 {
            assert_eq!(reg.resolve(ID, Precision::Fp32).unwrap().path, stored);
        }
    }
}

// TC-INT-AI-009: a verified file is checked again once it changes on disk.
#[test]
fn a_file_changed_after_verification_is_rejected() {
    let fx = Fixture::new(lock(1, &[entry()]));
    let path = put(&fx.store(), "m.fp32.onnx", FP32);
    let reg = fx.open();
    reg.resolve(ID, Precision::Fp32).unwrap();

    let mut bad = FP32.to_vec();
    bad[0] ^= 1;
    fs::write(&path, bad).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    drop(file);
    assert!(matches!(
        reg.resolve(ID, Precision::Fp32),
        Err(AiError::Integrity { .. })
    ));
}

// TC-INT-AI-009: lookup order and precision fallback.
#[test]
fn resolve_prefers_bundled_and_falls_back_to_fp32() {
    let fx = Fixture::new(lock(1, &[entry()]));
    let reg = fx.open();
    let Err(AiError::ModelRequired { size_bytes, .. }) = reg.resolve(ID, Precision::Fp16) else {
        panic!("expected ModelRequired");
    };
    assert_eq!(size_bytes, (FP32.len() + FP16.len()) as u64);
    assert_eq!(state(&reg), ModelState::Absent);
    assert!(matches!(
        reg.resolve("nope", Precision::Fp32),
        Err(AiError::Runtime(_))
    ));

    let stored = put(&fx.store(), "m.fp32.onnx", FP32);
    let got = reg.resolve(ID, Precision::Fp16).unwrap();
    assert_eq!(got.path, stored);
    assert_eq!(got.file.precision, Some(Precision::Fp32));

    let bundled = put(&fx.bundled(), "m.fp32.onnx", FP32);
    assert_eq!(reg.resolve(ID, Precision::Fp32).unwrap().path, bundled);

    let fp16 = put(&fx.store(), "m.fp16.onnx", FP16);
    assert_eq!(reg.resolve(ID, Precision::Fp16).unwrap().path, fp16);
}

// TC-INT-AI-009: an older installed version shows as an available update.
#[test]
fn older_installed_version_reports_update() {
    let mut new = entry();
    new["version"] = json!("1.1.0");
    let fx = Fixture::new(lock(1, &[new]));
    put(&fx.store(), "m.fp32.onnx", FP32);
    assert_eq!(state(&fx.open()), ModelState::Update);
}

// TC-INT-AIRT-010
#[test]
fn revocation_blocks_new_runs_and_keeps_user_files() {
    let fx = Fixture::new(lock(1, &[entry()]));
    let model = put(&fx.store(), "m.fp32.onnx", FP32);
    let mask = fx.dir.path().join("cache/ai/ab/abcd.lrai");
    fs::create_dir_all(mask.parent().unwrap()).unwrap();
    fs::write(&mask, b"cached mask").unwrap();
    let reg = fx.open();
    reg.resolve(ID, Precision::Fp32).unwrap();

    let mut revoked = entry();
    revoked["revoked"] = json!(true);
    revoked["revoked_reason_key"] = json!("common.error.model_revoked");
    let bytes = lock(2, &[revoked]);
    reg.apply_signed_lock(&bytes, &sign(&bytes)).unwrap();

    for reg in [reg, fx.open()] {
        assert_eq!(state(&reg), ModelState::Revoked);
        assert!(matches!(
            reg.resolve(ID, Precision::Fp32),
            Err(AiError::Gate(GateReason::Revoked))
        ));
    }
    assert_eq!(fs::read(mask).unwrap(), b"cached mask");
    assert_eq!(fs::read(model).unwrap(), FP32);
}

// TC-UNIT-AIRT-009
#[test]
fn face_embed_without_license_approval_is_never_ready() {
    let mut e = entry();
    e["task"] = json!("face_embed");
    e["verdict"] = json!("YELLOW");
    let mut fx = Fixture::new(lock(1, &[e.clone()]));
    put(&fx.store(), "m.fp32.onnx", FP32);
    for (profile, dev_models) in [(BuildProfile::Release, false), (BuildProfile::Dev, true)] {
        fx.policy.profile = profile;
        fx.policy.dev_models = dev_models;
        assert_eq!(state(&fx.open()), ModelState::Blocked);
    }

    e["approval"] = json!({"by": "Legal", "on": "2026-12-01", "ref": "ADR-x"});
    fx.policy.bundled_lock = lock(1, &[e]);
    assert_eq!(state(&fx.open()), ModelState::Ready);
}

type Mutation = fn(&mut Value);

// TC-UNIT-AIRT-002: lock names become paths, so anything unusual is refused.
#[test]
fn rejects_unsafe_names_and_duplicate_ids() {
    let cases: [(&str, Mutation); 7] = [
        ("path in file name", |e| {
            e["files"][0]["name"] = json!("../../evil.onnx");
        }),
        ("backslash in file name", |e| {
            e["files"][0]["name"] = json!("..\\evil.onnx");
        }),
        ("alternate data stream", |e| {
            e["files"][0]["name"] = json!("m.onnx:x");
        }),
        ("empty file name", |e| e["files"][0]["name"] = json!("")),
        ("parent as version", |e| e["version"] = json!("..")),
        ("drive as id", |e| e["id"] = json!("C:")),
        ("absolute id", |e| e["id"] = json!("/etc")),
    ];
    let refused = |name: &str, entries: &[Value], reason: &str| {
        // Both ways in: the embedded lock and a correctly signed update.
        let bytes = lock(2, entries);
        let fx = Fixture::new(bytes.clone());
        let opened = ModelRegistry::open(fx.bundled(), fx.store(), fx.policy.clone());
        let updated = Fixture::new(lock(1, &[]))
            .open()
            .apply_signed_lock(&bytes, &sign(&bytes));
        for err in [lock_error(opened), lock_error(updated)] {
            assert!(err.contains(reason), "{name}: {err}");
        }
    };
    for (name, mutate) in cases {
        let mut e = entry();
        mutate(&mut e);
        refused(name, &[e], "unsafe name");
    }
    refused("duplicate id", &[entry(), entry()], "duplicate id");
}

// TC-UNIT-AIRT-009: REQ-M02-01, release binaries embed shipped entries only.
#[test]
fn embedded_lock_is_valid_and_release_embeds_only_shipped_entries() {
    let policy = Policy::production();
    let lock = ModelLock::parse(&policy.bundled_lock).unwrap();
    if cfg!(debug_assertions) {
        assert_eq!(policy.profile, BuildProfile::Dev);
        assert!(!lock.models.is_empty());
    } else {
        assert_eq!(policy.profile, BuildProfile::Release);
        assert!(lock.models.iter().all(|m| m.ship));
    }
}
