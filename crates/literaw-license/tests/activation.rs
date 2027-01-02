//! `machine_hash`, activation token and the LRQ1/LRA1 codecs (SPEC-D04, plan §2.5).
#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use literaw_license::{
    ActivationClaims, Claims, KeyRing, LicenseError, LicenseText, OfflineRequest, canonicalize,
    decode_offline_response, encode_offline_response, machine_hash, verify, verify_token,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const LID: &str = "01JF8Z3K6Q2W9X4M7N5P0R1T2V";
const GUID: &str = "4c4c4544-0042-3510-8051-b4c04f4e4b32";
const MH: &str = "TS62DY2G5XLZKZB6W35ONI54UC";
const V4_TOKEN: &str = "LRT1.eyJha2lkIjoiYXQiLCJpYXQiOiIyMDI2LTEyLTAyVDA4OjAwOjAwWiIsImxpZCI6IjAxSkY4WjNLNlEyVzlYNE03TjVQMFIxVDJWIiwibWgiOiJUUzYyRFkyRzVYTFpLWkI2VzM1T05JNTRVQyIsInYiOjF9.EeIPwCF2G_ijwAlnOswcITf16u5Kp4A3JV0n6deN4XIBB02_k8ED2tq7Ua2HMk4uHZtyduPufBYw9JCkcSEUAQ";

fn license() -> Claims {
    let vectors: Value = serde_json::from_str(include_str!("../testdata/vectors.json")).unwrap();
    let text = LicenseText::parse(vectors["v1_license"].as_str().unwrap()).unwrap();
    verify(&text, &KeyRing::issuer_builtin(), 1).unwrap()
}

fn sign_token(seed: &str, payload: &[u8]) -> String {
    let key = SigningKey::from_bytes(&Sha256::digest(seed).into());
    format!(
        "LRT1.{}.{}",
        B64.encode(payload),
        B64.encode(key.sign(payload).to_bytes())
    )
}

fn token_payload() -> Value {
    json!({"v": 1, "lid": LID, "mh": MH, "akid": "at", "iat": "2026-12-02T08:00:00Z"})
}

fn check(token: &str, mh: &str) -> Result<ActivationClaims, LicenseError> {
    verify_token(token, &KeyRing::activation_builtin(), &license(), mh)
}

fn request() -> OfflineRequest {
    OfflineRequest {
        lid_bytes: [
            0x01, 0x93, 0x50, 0xfc, 0x7c, 0xd7, 0x17, 0x0f, 0x4a, 0x50, 0x75, 0x15, 0x0b, 0x00,
            0x68, 0x5b,
        ],
        mh: MH.into(),
        nonce: [0, 1, 2, 3, 0xfc, 0xfd, 0xfe, 0xff],
        app_major: 1,
    }
}

// TC-UNIT-LIC-008 (V4): the committed vector; the guid's case does not matter.
#[test]
fn machine_hash_matches_the_vector_and_differs_per_license() {
    assert_eq!(machine_hash(LID, GUID), MH);
    assert_eq!(machine_hash(LID, &GUID.to_ascii_uppercase()), MH);
    let other = machine_hash("01JF8Z3K6Q2W9X4M7N5P0R1T2W", GUID);
    assert_ne!(other, MH);
    assert_eq!(other.len(), 26);
    assert!(
        other
            .bytes()
            .all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7'))
    );
}

// TC-UNIT-LIC-008 (V4): the committed token is accepted for this license and machine.
#[test]
fn token_vector_is_accepted() {
    assert_eq!(
        check(V4_TOKEN, MH).unwrap(),
        ActivationClaims {
            v: 1,
            lid: LID.into(),
            mh: MH.into(),
            akid: "at".into(),
            iat: "2026-12-02T08:00:00Z".into(),
        }
    );
}

// TC-UNIT-LIC-008 (V10): another machine, license, key or shape is refused.
#[test]
fn token_for_something_else_is_refused() {
    let other = machine_hash(LID, "00000000-0000-0000-0000-000000000000");
    assert_eq!(check(V4_TOKEN, &other), Err(LicenseError::Signature));

    let at = "literaw-test-activation-at";
    let signed = |field: &str, value: Value| {
        let mut payload = token_payload();
        payload[field] = value;
        check(
            &sign_token(at, canonicalize(&payload).unwrap().as_bytes()),
            MH,
        )
    };
    assert!(signed("v", json!(1)).is_ok());
    assert_eq!(
        signed("lid", json!("01JF8Z3K6Q2W9X4M7N5P0R1T2W")),
        Err(LicenseError::Signature)
    );
    assert_eq!(signed("akid", json!("ax")), Err(LicenseError::UnknownKey));
    // The issuer key is not an activation key (DEC-139).
    assert_eq!(signed("akid", json!("kt")), Err(LicenseError::UnknownKey));
    for (field, value) in [
        ("v", json!(2)),
        ("iat", json!("2026-12-02")),
        ("iat", json!("2026-12-02T08:00:00+0")),
        ("name", json!("x")),
    ] {
        assert_eq!(signed(field, value), Err(LicenseError::Format), "{field}");
    }

    let payload = canonicalize(&token_payload()).unwrap();
    let forged = sign_token("literaw-test-issuer-kt", payload.as_bytes());
    assert_eq!(check(&forged, MH), Err(LicenseError::Signature));
    let spaced = payload.replace(':', ": ");
    assert_eq!(
        check(&sign_token(at, spaced.as_bytes()), MH),
        Err(LicenseError::NonCanonical)
    );
    for text in ["", "LRT1.", &V4_TOKEN.replace("LRT1.", "LRL1.")] {
        assert_eq!(check(text, MH), Err(LicenseError::Format), "{text}");
    }
}

// TC-UNIT-LIC-009: fixed length, grouping and a lossless round trip of all 130 bits.
#[test]
fn offline_request_has_the_canonical_shape() {
    let code = request().encode().unwrap();
    assert_eq!(code.len(), 88);
    assert!(code.starts_with("LRQ1-"));
    let groups: Vec<_> = code[5..].split('-').collect();
    assert_eq!(groups.len(), 14);
    assert!(groups.iter().all(|g| {
        g.len() == 5
            && g.bytes()
                .all(|b| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&b))
    }));
    assert!(code.ends_with(['0', 'G']));
    let decoded = OfflineRequest::decode(&format!(" {code}\r\n")).unwrap();
    assert_eq!(decoded, request());
}

// TC-UNIT-LIC-009: CRC-16/CCITT-FALSE over the data plus six zero bits, checked from outside.
#[test]
fn offline_request_layout_is_fixed() {
    let zero = OfflineRequest {
        lid_bytes: [0; 16],
        mh: "A".repeat(26),
        nonce: [0; 8],
        app_major: 0,
    };
    // 330 zero bits, then CRC 0x0E10 of 42 zero bytes, then four pad bits.
    let mut crc = 0xffff_u16;
    for _ in 0..42 * 8 {
        crc = (crc << 1) ^ if crc & 0x8000 == 0 { 0 } else { 0x1021 };
    }
    let mut bits = "0".repeat(330) + &format!("{crc:016b}") + "0000";
    let alphabet = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut expected = "LRQ1".to_owned();
    while !bits.is_empty() {
        expected.push('-');
        for symbol in bits.drain(..25).collect::<Vec<_>>().chunks(5) {
            let index = symbol.iter().fold(0, |n, &b| n * 2 + usize::from(b == '1'));
            expected.push(char::from(alphabet[index]));
        }
    }
    assert_eq!(zero.encode().unwrap(), expected);
}

// TC-UNIT-LIC-009: a machine hash that is not 26 RFC 4648 characters has no code.
#[test]
fn offline_request_needs_a_well_formed_machine_hash() {
    for mh in [
        "",
        "AAAA",
        &"1".repeat(26),
        &"a".repeat(26),
        &"A".repeat(27),
    ] {
        let bad = OfflineRequest {
            mh: mh.into(),
            ..request()
        };
        assert_eq!(bad.encode(), Err(LicenseError::Format), "{mh}");
    }
}

// TC-UNIT-LIC-009: every single-character change is caught.
#[test]
fn offline_request_detects_any_one_changed_character() {
    let code = request().encode().unwrap();
    for i in 0..code.len() {
        for c in "0123456789ABCDEFGHJKMNPQRSTVWXYZILOUa- =".chars() {
            let mut bad = code.clone();
            bad.replace_range(i..=i, &c.to_string());
            // A trailing space is the only change that trimming removes.
            if bad != code && bad.trim() == bad {
                assert_eq!(
                    OfflineRequest::decode(&bad),
                    Err(LicenseError::Format),
                    "{bad}"
                );
            }
        }
    }
    for bad in [
        &code[..87],
        &format!("{code}0"),
        &code.replace('-', ""),
        &code.replace("LRQ1", "LRA1"),
        "",
    ] {
        assert_eq!(
            OfflineRequest::decode(bad),
            Err(LicenseError::Format),
            "{bad}"
        );
    }
}

proptest! {
    // TC-UNIT-LIC-009
    #[test]
    fn offline_request_round_trips(
        lid_bytes: [u8; 16], mh in "[A-Z2-7]{26}", nonce: [u8; 8], app_major: u8,
    ) {
        let request = OfflineRequest { lid_bytes, mh, nonce, app_major };
        let code = request.encode().unwrap();
        prop_assert_eq!(code.len(), 88);
        prop_assert_eq!(OfflineRequest::decode(&code).unwrap(), request);
    }

    // TC-UNIT-LIC-009
    #[test]
    fn decoders_never_panic(s in "(LRQ1|LRA1)?[-0-9A-Z é]{0,120}") {
        let _ = OfflineRequest::decode(&s);
        let _ = decode_offline_response(&s);
    }
}

// TC-UNIT-LIC-009: the response carries the token, and pasted spaces and lost hyphens do not matter.
#[test]
fn offline_response_round_trips_the_token() {
    let code = encode_offline_response(V4_TOKEN);
    assert!(code.starts_with("LRA1-"));
    assert!(code[5..].split('-').all(|g| {
        (1..=5).contains(&g.len())
            && g.bytes()
                .all(|b| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&b))
    }));
    for pasted in [
        code.clone(),
        format!(" {}\r\n", code.replace('-', " - ")),
        format!("LRA1{}", code[4..].replace('-', "")),
    ] {
        assert_eq!(decode_offline_response(&pasted).unwrap(), V4_TOKEN);
    }
    assert!(check(&decode_offline_response(&code).unwrap(), MH).is_ok());
}

// TC-UNIT-LIC-009: a damaged response never turns into an accepted token.
#[test]
fn damaged_offline_response_is_refused() {
    let code = encode_offline_response(V4_TOKEN);
    for bad in [
        "",
        "LRA1",
        "LRA1-",
        V4_TOKEN,
        &code.replace("LRA1", "LRQ1"),
        &format!("{code}-00"),
        &code.to_lowercase(),
        &format!("{code}U"),
    ] {
        assert_eq!(
            decode_offline_response(bad),
            Err(LicenseError::Format),
            "{bad}"
        );
    }
    for i in (5..code.len()).filter(|&i| code.as_bytes()[i] != b'-') {
        let mut bad = code.clone();
        let other = if &bad[i..=i] == "0" { "1" } else { "0" };
        bad.replace_range(i..=i, other);
        if let Ok(token) = decode_offline_response(&bad) {
            // Base64 of the signature has spare bits; strict decoding refuses them.
            assert!(check(&token, MH).is_err(), "{bad}");
        }
    }
}
