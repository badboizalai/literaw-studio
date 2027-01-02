//! The payload schema and its privacy limits (REQ-D04-04, AC-D04-03).
#![allow(clippy::unwrap_used)]

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use literaw_license::{KeyRing, LicenseError, LicenseText, canonicalize, verify};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const FIELDS: [&str; 8] = [
    "edition",
    "features",
    "issued",
    "kid",
    "lid",
    "max_major",
    "seats",
    "v",
];

fn contract() -> Value {
    serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-D04-license-trial-activation/contracts/license-payload.schema.json"
    ))
    .unwrap()
}

fn v1_payload() -> Value {
    let vectors: Value = serde_json::from_str(include_str!("../testdata/vectors.json")).unwrap();
    serde_json::from_str(vectors["v1_payload"].as_str().unwrap()).unwrap()
}

/// Whether `verify` accepts the shape of a payload signed by the test key `kt`.
fn shape_is_accepted(payload: &Value) -> bool {
    let kt = SigningKey::from_bytes(&Sha256::digest(b"literaw-test-issuer-kt").into());
    let payload = canonicalize(payload).unwrap();
    let signature = kt.sign(payload.as_bytes()).to_bytes();
    let text = format!("LRL1.{}.{}", B64.encode(&payload), B64.encode(signature));
    let result = verify(
        &LicenseText::parse(&text).unwrap(),
        &KeyRing::issuer_builtin(),
        0,
    );
    // A well-formed `kid` that is not built in passes the schema.
    !matches!(result, Err(LicenseError::Format))
}

// TC-UNIT-LIC-005: the contract allows the eight known fields and nothing else.
#[test]
fn schema_has_only_the_eight_fields() {
    let license = &contract()["$defs"]["license"];
    assert_eq!(license["additionalProperties"], json!(false));
    let mut properties: Vec<_> = license["properties"].as_object().unwrap().keys().collect();
    properties.sort();
    assert_eq!(properties, FIELDS);
    let mut required: Vec<_> = license["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    required.sort_unstable();
    assert_eq!(required, FIELDS);
}

// TC-UNIT-LIC-005: `verify` draws the line exactly where the schema does.
#[test]
fn verify_agrees_with_the_schema() {
    let mut schema = contract();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = json!("#/$defs/license");
    let schema = jsonschema::validator_for(&schema).unwrap();
    for (field, value, valid) in [
        ("v", json!(1), true),
        ("v", json!(0), false),
        ("v", json!("1"), false),
        ("lid", json!("0123456789ABCDEFGHJKMNPQRS"), true),
        ("lid", json!("TVWXYZ00000000000000000000"), true),
        ("lid", json!("I1JF8Z3K6Q2W9X4M7N5P0R1T2V"), false),
        ("lid", json!("L1JF8Z3K6Q2W9X4M7N5P0R1T2V"), false),
        ("lid", json!("O1JF8Z3K6Q2W9X4M7N5P0R1T2V"), false),
        ("lid", json!("U1JF8Z3K6Q2W9X4M7N5P0R1T2V"), false),
        ("lid", json!("01jf8z3k6q2w9x4m7n5p0r1t2v"), false),
        ("lid", json!("01JF8Z3K6Q2W9X4M7N5P0R1T2"), false),
        ("lid", json!("01JF8Z3K6Q2W9X4M7N5P0R1T2V0"), false),
        ("kid", json!("k1"), true),
        ("kid", json!("abcdefg8"), true),
        ("kid", json!("k"), false),
        ("kid", json!("1k"), false),
        ("kid", json!("K1"), false),
        ("kid", json!("abcdefgh9"), false),
        ("edition", json!("studio"), true),
        ("edition", json!("beta"), true),
        ("edition", json!("edu"), true),
        ("edition", json!("Personal"), false),
        ("features", json!([]), true),
        (
            "features",
            json!(["preset_pack", "batch", "ai_retouch", "core"]),
            true,
        ),
        ("features", json!(["batch", "core", "batch"]), false),
        ("features", json!(["sky"]), false),
        ("features", json!("core"), false),
        ("max_major", json!(0), true),
        ("max_major", json!(99), true),
        ("max_major", json!(100), false),
        ("max_major", json!(-1), false),
        ("seats", json!(1), true),
        ("seats", json!(50), true),
        ("seats", json!(0), false),
        ("seats", json!(51), false),
        ("seats", json!(256), false),
        ("issued", json!("2026-12-01"), true),
        ("issued", json!("2026-12-1"), false),
        ("issued", json!("2026/12/01"), false),
        ("issued", json!("2026-12-01T00:00:00Z"), false),
        ("issued", json!("２026-12-01"), false),
        ("note", json!("x"), false),
    ] {
        let mut payload = v1_payload();
        payload[field] = value;
        assert_eq!(schema.is_valid(&payload), valid, "schema: {payload}");
        assert_eq!(shape_is_accepted(&payload), valid, "verify: {payload}");
    }
    for field in FIELDS {
        let mut payload = v1_payload();
        payload.as_object_mut().unwrap().remove(field);
        assert!(!schema.is_valid(&payload), "schema without {field}");
        assert!(!shape_is_accepted(&payload), "verify without {field}");
    }
}

// TC-UNIT-LIC-005: no field can carry an email, a phone number, a name or a hash of one.
#[test]
fn personal_data_fits_in_no_field() {
    let hash = "973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b";
    for pii in ["lan@example.com", "0901234567", "Nguyen Thi Lan", hash] {
        for field in FIELDS.into_iter().chain(["name", "email", "phone"]) {
            for value in [json!(pii), json!([pii])] {
                let mut payload = v1_payload();
                payload[field] = value;
                assert!(!shape_is_accepted(&payload), "{field}: {pii}");
            }
        }
    }
}

// TC-UNIT-LIC-005: PII scan of the committed license vectors.
#[test]
fn committed_licenses_hold_no_personal_data() {
    let vectors: Value = serde_json::from_str(include_str!("../testdata/vectors.json")).unwrap();
    let licenses: Vec<_> = vectors
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| v.as_str()?.strip_prefix("LRL1."))
        .collect();
    assert!(!licenses.is_empty());
    for license in licenses {
        let payload = B64.decode(license.split('.').next().unwrap()).unwrap();
        let payload = String::from_utf8(payload).unwrap();
        assert!(!payload.contains('@'), "{payload}");
        let longest_hex = payload
            .split(|c: char| !c.is_ascii_hexdigit())
            .map(str::len)
            .max();
        assert!(longest_hex < Some(64), "{payload}");
    }
}
