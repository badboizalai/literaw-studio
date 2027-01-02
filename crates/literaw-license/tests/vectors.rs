//! Fixed vectors: RFC 8032 and SPEC-D04 `contracts/test-vectors.md` (V1, V2, V9, V11).
#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use literaw_license::{Claims, Edition, Feature, KeyRing, LicenseError, LicenseText, verify};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn vectors() -> Value {
    serde_json::from_str(include_str!("../testdata/vectors.json")).unwrap()
}

fn hex<const N: usize>(s: &Value) -> [u8; N] {
    hex_vec(s).try_into().unwrap()
}

fn hex_vec(s: &Value) -> Vec<u8> {
    let s = s.as_str().unwrap();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// Payload bytes and signature of a license text.
fn split(license: &Value) -> (Vec<u8>, Signature) {
    let parts: Vec<_> = license.as_str().unwrap().split('.').collect();
    assert_eq!((parts.len(), parts[0]), (3, "LRL1"));
    let sig = B64.decode(parts[2]).unwrap();
    (
        B64.decode(parts[1]).unwrap(),
        Signature::from_slice(&sig).unwrap(),
    )
}

// TC-UNIT-LIC-001 (V11): RFC 8032 §7.1 TEST 1-3 through the ed25519 layer.
#[test]
fn rfc8032_vectors_match() {
    let v = vectors();
    let cases = v["rfc8032"].as_array().unwrap();
    assert_eq!(cases.len(), 3);
    for case in cases {
        let key = SigningKey::from_bytes(&hex(&case["seed"]));
        let message = hex_vec(&case["message"]);
        let signature = Signature::from_bytes(&hex(&case["signature"]));
        assert_eq!(
            key.verifying_key().to_bytes(),
            hex(&case["public_key"]),
            "{}",
            case["name"]
        );
        assert_eq!(key.sign(&message), signature, "{}", case["name"]);
        key.verifying_key()
            .verify_strict(&message, &signature)
            .unwrap();
    }
}

// TC-UNIT-LIC-001 (V9): only `verify_strict` rejects small-order points; plain `verify` accepts both.
#[test]
fn strict_mode_rejects_small_order_points() {
    let v = vectors();
    let mut identity = [0; 32];
    identity[0] = 1;
    let weak_key = VerifyingKey::from_bytes(&identity).unwrap();
    let weak_signature = Signature::from_components(identity, [0; 32]);
    weak_key.verify(b"any message", &weak_signature).unwrap();
    assert!(
        weak_key
            .verify_strict(b"any message", &weak_signature)
            .is_err()
    );

    let kt = VerifyingKey::from_bytes(&hex(&v["kt_public_key"])).unwrap();
    let (payload, signature) = split(&v["v9_small_order_r"]);
    kt.verify(&payload, &signature).unwrap();
    assert!(kt.verify_strict(&payload, &signature).is_err());
}

// TC-UNIT-LIC-002: the committed licenses are exactly what the test key `kt` produces.
#[test]
fn project_vectors_are_reproducible() {
    let v = vectors();
    let kt = SigningKey::from_bytes(&Sha256::digest(b"literaw-test-issuer-kt").into());
    assert_eq!(kt.verifying_key().to_bytes(), hex(&v["kt_public_key"]));
    let (payload, _) = split(&v["v1_license"]);
    assert_eq!(payload, v["v1_payload"].as_str().unwrap().as_bytes());
    assert_eq!(payload.len(), 153);
    for name in ["v1_license", "v2_wrong_major", "v3_non_canonical"] {
        let (payload, signature) = split(&v[name]);
        assert_eq!(kt.sign(&payload), signature, "{name}");
    }
}

// TC-UNIT-LIC-002 (V1): a valid license returns its claims; whitespace around pasted text is ignored.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn valid_license_returns_claims() {
    let v = vectors();
    let license = v["v1_license"].as_str().unwrap();
    let keys = KeyRing::issuer_builtin();
    for text in [license.to_owned(), format!(" \r\n{license}\r\n")] {
        let claims = verify(&LicenseText::parse(&text).unwrap(), &keys, 1).unwrap();
        assert_eq!(
            claims,
            Claims {
                v: 1,
                lid: "01JF8Z3K6Q2W9X4M7N5P0R1T2V".into(),
                kid: "kt".into(),
                edition: Edition::Personal,
                features: vec![Feature::Core, Feature::AiRetouch],
                max_major: 1,
                seats: 2,
                issued: "2026-12-01".into(),
            }
        );
    }
}

// TC-UNIT-LIC-002 (V2): a correct signature does not help when the license is for an older major.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn older_major_is_rejected() {
    let v = vectors();
    let keys = KeyRing::issuer_builtin();
    for (name, app_major) in [("v2_wrong_major", 1), ("v1_license", 2)] {
        let text = LicenseText::parse(v[name].as_str().unwrap()).unwrap();
        assert_eq!(
            verify(&text, &keys, app_major),
            Err(LicenseError::WrongMajor),
            "{name}"
        );
    }
}
