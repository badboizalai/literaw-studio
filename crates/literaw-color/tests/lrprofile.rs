#![allow(clippy::expect_used)]
//! SPEC-P04 T-P04-14: `.lrprofile.json` schema contract and validation.
use literaw_color::ColorError;
use literaw_color::lrprofile::{LrProfile, SCHEMA_VERSION};
use std::collections::BTreeSet;

const CONTRACT: &str =
    include_str!("../../../specs/features/SPEC-P04-color-pipeline/contracts/lrprofile.schema.json");

const VALID: &str = r#"{
  "schema_version": 1,
  "id": "camera_matrix",
  "name_key": "edit.profile.name.camera_matrix",
  "source": "builtin",
  "license": "LicenseRef-LiteRAW-Project",
  "provenance": "test"
}"#;

fn keys(v: &serde_json::Value, field: &str) -> BTreeSet<String> {
    v[field]
        .as_object()
        .map_or_else(BTreeSet::new, |o| o.keys().cloned().collect())
}

fn required(v: &serde_json::Value) -> BTreeSet<String> {
    v["required"]
        .as_array()
        .expect("required array")
        .iter()
        .map(|s| s.as_str().expect("string").to_owned())
        .collect()
}

#[test]
fn schemars_schema_matches_contract_top_level() {
    let generated = serde_json::to_value(schemars::schema_for!(LrProfile)).expect("json");
    let contract: serde_json::Value = serde_json::from_str(CONTRACT).expect("contract json");
    assert_eq!(required(&generated), required(&contract));
    assert_eq!(
        keys(&generated, "properties"),
        keys(&contract, "properties")
    );
    assert_eq!(
        generated["properties"]["schema_version"]["const"],
        contract["properties"]["schema_version"]["const"]
    );
    assert_eq!(
        u64::from(SCHEMA_VERSION),
        contract["properties"]["schema_version"]["const"]
            .as_u64()
            .unwrap()
    );
}

#[test]
fn valid_profile_parses_and_round_trips() {
    let p = LrProfile::from_json(VALID.as_bytes()).expect("valid");
    let json = serde_json::to_vec(&p).expect("serialize");
    assert_eq!(LrProfile::from_json(&json).expect("round trip"), p);
}

#[test]
fn rejects_unknown_field() {
    let bad = VALID.replace("\"license\"", "\"extra\": 1, \"license\"");
    assert!(matches!(
        LrProfile::from_json(bad.as_bytes()),
        Err(ColorError::ProfileInvalid(_))
    ));
}

#[test]
fn rejects_bad_schema_version_and_id() {
    let v2 = VALID.replace("\"schema_version\": 1", "\"schema_version\": 2");
    assert!(LrProfile::from_json(v2.as_bytes()).is_err());
    let dcp = VALID.replace("\"camera_matrix\"", "\"dcp:abcd\"");
    assert!(LrProfile::from_json(dcp.as_bytes()).is_err());
    let upper = VALID.replace("\"camera_matrix\"", "\"camera_Matrix\"");
    assert!(LrProfile::from_json(upper.as_bytes()).is_err());
}

#[test]
fn rejects_out_of_range_ev_and_bad_name_key() {
    let ev = VALID.replace("\"license\"", "\"base_ev_offset\": 3.0, \"license\"");
    assert!(LrProfile::from_json(ev.as_bytes()).is_err());
    let key = VALID.replace("edit.profile.name.camera_matrix", "Edit..x");
    assert!(LrProfile::from_json(key.as_bytes()).is_err());
}

#[test]
fn rejects_table_dims_out_of_bounds() {
    let hsm = VALID.replace(
        "\"license\"",
        r#""hsm": {"hue_divs": 91, "sat_divs": 2, "val_divs": 1, "encoding": "linear", "data_b64": ""}, "license""#,
    );
    assert!(LrProfile::from_json(hsm.as_bytes()).is_err());
}
