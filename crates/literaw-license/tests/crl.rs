//! The signed revocation list (DEC-140, plan §2.6).
#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use literaw_license::{KeyRing, LicenseError, canonicalize, verify_crl};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const LID: &str = "01JF8Z3K6Q2W9X4M7N5P0R1T2V";

fn sign(seed: &str, payload: &[u8]) -> String {
    let key = SigningKey::from_bytes(&Sha256::digest(seed).into());
    format!(
        "LRC1.{}.{}",
        B64.encode(payload),
        B64.encode(key.sign(payload).to_bytes())
    )
}

fn payload() -> Value {
    json!({"v": 1, "kid": "kt", "issued": "2026-12-03T00:00:00Z", "lids": [LID]})
}

fn signed(payload: &Value) -> String {
    sign(
        "literaw-test-issuer-kt",
        canonicalize(payload).unwrap().as_bytes(),
    )
}

// TC-UNIT-LIC-010: only the listed lids are revoked.
#[test]
fn signed_list_revokes_its_lids() {
    let crl = verify_crl(&signed(&payload()), &KeyRing::issuer_builtin()).unwrap();
    assert_eq!(crl.issued, "2026-12-03T00:00:00Z");
    assert!(crl.lids.contains(LID));
    assert!(!crl.lids.contains("01JF8Z3K6Q2W9X4M7N5P0R1T2W"));

    let mut empty = payload();
    empty["lids"] = json!([]);
    let crl = verify_crl(&signed(&empty), &KeyRing::issuer_builtin()).unwrap();
    assert!(crl.lids.is_empty());
}

// TC-UNIT-LIC-010: a list that is not exactly what the issuer signed revokes nothing.
#[test]
fn bad_lists_are_refused() {
    let keys = KeyRing::issuer_builtin();
    let refused = |text: &str| verify_crl(text, &keys).err();
    let text = canonicalize(&payload()).unwrap();

    let forged = sign("literaw-test-activation-at", text.as_bytes());
    assert_eq!(refused(&forged), Some(LicenseError::Signature));
    assert_eq!(
        refused(&sign(
            "literaw-test-issuer-kt",
            text.replace(':', ": ").as_bytes()
        )),
        Some(LicenseError::NonCanonical)
    );
    let good = signed(&payload());
    assert_eq!(
        refused(&good.replace("LRC1.", "LRL1.")),
        Some(LicenseError::Format)
    );
    for (field, value, reason) in [
        ("kid", json!("kx"), LicenseError::UnknownKey),
        // The activation key must not be able to revoke (DEC-139).
        ("kid", json!("at"), LicenseError::UnknownKey),
        ("v", json!(2), LicenseError::Format),
        ("issued", json!("2026-12-03"), LicenseError::Format),
        ("lids", json!([LID, LID]), LicenseError::Format),
        ("lids", json!(["nope"]), LicenseError::Format),
        ("extra", json!("x"), LicenseError::Format),
    ] {
        let mut bad = payload();
        bad[field] = value;
        assert_eq!(refused(&signed(&bad)), Some(reason), "{field}");
    }
}
