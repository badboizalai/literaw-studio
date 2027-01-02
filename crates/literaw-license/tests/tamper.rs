//! Tampered licenses: SPEC-D04 `contracts/test-vectors.md` §6 (V3, V5-V9), AC-D04-02.
#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use literaw_license::{Claims, KeyRing, LicenseError, LicenseText, verify};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

static VECTORS: LazyLock<serde_json::Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../testdata/vectors.json")).unwrap());

fn vector(name: &str) -> &'static str {
    VECTORS[name].as_str().unwrap()
}

fn check(text: &str) -> Result<Claims, LicenseError> {
    verify(&LicenseText::parse(text)?, &KeyRing::issuer_builtin(), 1)
}

fn license(payload: &[u8], signature: &[u8]) -> String {
    format!("LRL1.{}.{}", B64.encode(payload), B64.encode(signature))
}

/// Signs any payload with the public test key `kt`.
fn signed(payload: &str) -> String {
    let kt = SigningKey::from_bytes(&Sha256::digest(b"literaw-test-issuer-kt").into());
    license(payload.as_bytes(), &kt.sign(payload.as_bytes()).to_bytes())
}

/// V1 payload with one edit, signed again.
fn edited(from: &str, to: &str) -> String {
    let payload = vector("v1_payload");
    assert_eq!(payload.matches(from).count(), 1, "{from}");
    signed(&payload.replace(from, to))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-LIC-003 (V5): no single flipped bit in the payload or signature survives.
    #[test]
    #[ignore = "T-D04-02: verify not implemented yet"]
    fn any_flipped_bit_is_rejected(bit in 0..(153 + 64) * 8_usize) {
        let payload = vector("v1_payload").as_bytes();
        let signature = B64.decode(vector("v1_license").rsplit('.').next().unwrap()).unwrap();
        let mut bytes = [payload, &signature].concat();
        bytes[bit / 8] ^= 1 << (bit % 8);
        let (p, s) = bytes.split_at(payload.len());
        let error = check(&license(p, s)).unwrap_err();

        let kid = vector("v1_payload").find("\"kt\"").unwrap() + 1;
        let expected: &[LicenseError] = if bit / 8 >= payload.len() {
            &[LicenseError::Signature]
        } else if (kid..kid + 2).contains(&(bit / 8)) {
            // The flip can name another key, which is rejected before the signature is checked.
            &[LicenseError::Format, LicenseError::UnknownKey]
        } else {
            &[LicenseError::Format, LicenseError::Signature]
        };
        prop_assert!(expected.contains(&error), "bit {}: {:?}", bit, error);
    }
}

// TC-UNIT-LIC-004 (V3): correctly signed JSON that is not in canonical form (RFC 8785).
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn non_canonical_json_is_rejected() {
    let payload = vector("v1_payload");
    let reordered = payload
        .replace(",\"v\":1}", "}")
        .replacen('{', "{\"v\":1,", 1);
    for text in [
        vector("v3_non_canonical").to_owned(),
        signed(&reordered),
        signed(&format!("{payload}\n")),
        edited("\"kt\"", "\"\\u006bt\""),
    ] {
        assert_eq!(check(&text), Err(LicenseError::NonCanonical), "{text}");
    }
}

// TC-UNIT-LIC-004 (V7): correctly signed canonical JSON outside the payload schema.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn payload_outside_the_schema_is_rejected() {
    for (from, to) in [
        ("\"seats\"", "\"name\":\"Lan\",\"seats\""),
        (",\"seats\":2", ""),
        ("\"v\":1", "\"v\":2"),
        ("\"seats\":2", "\"seats\":0"),
        ("\"personal\"", "\"gold\""),
        ("\"ai_retouch\"", "\"core\""),
        ("01JF8Z3K6Q2W9X4M7N5P0R1T2V", "lan@example.com"),
        ("2026-12-01", "1/12/2026"),
    ] {
        assert_eq!(check(&edited(from, to)), Err(LicenseError::Format), "{to}");
    }
}

// TC-UNIT-LIC-004 (V6): a key id that is not built in, whoever signed it.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn unknown_key_id_is_rejected() {
    assert_eq!(
        check(&edited("\"kt\"", "\"kx\"")),
        Err(LicenseError::UnknownKey)
    );
}

// TC-UNIT-LIC-004 (V8): broken envelope.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn malformed_text_is_rejected() {
    let v1 = vector("v1_license");
    let (body, signature) = v1.rsplit_once('.').unwrap();
    for text in [
        String::new(),
        v1.replacen("LRL1.", "", 1),
        v1.replacen("LRL1.", "LRL2.", 1),
        body.to_owned(),
        format!("{v1}.AAAA"),
        format!("{v1}=="),
        format!("{body}.+{}", &signature[1..]),
        format!("{body}.{}", &signature[..84]),
        // Same 64 signature bytes, but the unused low bits of the last character are set.
        format!("{body}.{}B", &signature[..85]),
    ] {
        assert_eq!(check(&text), Err(LicenseError::Format), "{text}");
    }
}

// TC-UNIT-LIC-004 (V9): S + L, and a small-order R that only `verify_strict` rejects.
#[test]
#[ignore = "T-D04-02: verify not implemented yet"]
fn malleable_signatures_are_rejected() {
    for name in ["v9_s_plus_l", "v9_small_order_r"] {
        assert_eq!(check(vector(name)), Err(LicenseError::Signature), "{name}");
    }
}

// TC-UNIT-LIC-004 (REQ-D04-03): the reason strings the UI and IPC rely on.
#[test]
#[ignore = "T-D04-02: reason not implemented yet"]
fn reasons_match_the_ipc_contract() {
    for (error, reason) in [
        (LicenseError::Format, "format"),
        (LicenseError::Signature, "signature"),
        (LicenseError::UnknownKey, "unknown_key"),
        (LicenseError::NonCanonical, "non_canonical"),
        (LicenseError::WrongMajor, "wrong_major"),
        (LicenseError::Revoked, "revoked"),
    ] {
        assert_eq!(error.reason(), reason);
    }
}
