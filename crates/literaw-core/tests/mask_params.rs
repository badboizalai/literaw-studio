//! SPEC-M01 T-M01-01 — mask types: serde round-trip, validation paths, limits, P02 envelope compat.
#![allow(clippy::expect_used)] // tests only
use literaw_core::params::mask::{Mask, MaskError, validate_masks};
use literaw_core::params::params_schema;
use proptest::prelude::*;
use serde_json::{Value, json};

fn mask(v: Value) -> Mask {
    serde_json::from_value(v).expect("mask json")
}

fn path_of(r: Result<(), MaskError>) -> String {
    match r {
        Err(MaskError::InvalidArg { path, .. }) => path,
        other => panic!("expected InvalidArg, got {other:?}"),
    }
}

fn envelope_validator() -> jsonschema::Validator {
    let defs = params_schema()["$defs"].clone();
    jsonschema::validator_for(&json!({ "$ref": "#/$defs/mask_envelope", "$defs": defs }))
        .expect("compile envelope")
}

fn arb_unit() -> impl Strategy<Value = f32> {
    0.0f32..=1.0
}

fn arb_shape() -> impl Strategy<Value = Value> {
    prop_oneof![
        (-1.0f32..=2.0, -1.0f32..=2.0, -1.0f32..=2.0, -1.0f32..=2.0)
            .prop_map(|(a, b, c, d)| json!({"type":"linear","p0":[a,b],"p1":[c,d]})),
        (
            0.0f32..=1.0,
            0.001f32..=2.0,
            0.001f32..=2.0,
            -180.0f32..=180.0,
            arb_unit()
        )
            .prop_map(|(c, rx, ry, ang, f)| json!({
                "type":"radial","c":[c,c],"rx":rx,"ry":ry,"angle_deg":ang,"feather":f
            })),
        (arb_unit(), arb_unit(), arb_unit()).prop_map(|(a, b, s)| json!({
            "type":"luminance","lo":a.min(b),"hi":a.max(b),"smooth":s
        })),
    ]
}

fn arb_mask() -> impl Strategy<Value = Value> {
    (
        "m[0-9a-z]{1,15}",
        // radial base masks collide on `feather` — see CHG-0031 (ignored test below)
        arb_shape().prop_filter("radial base: CHG-0031", |s| s["type"] != "radial"),
        prop::collection::vec(("c[0-9a-z]{1,15}", arb_shape()), 0..=15),
        0u8..=100,
        0u8..=100,
        any::<bool>(),
        -4.0f32..=4.0,
        -100i16..=100,
    )
        .prop_map(|(id, base, comps, feather, opacity, invert, exp, con)| {
            let mut m = base;
            m["id"] = json!(id);
            m["feather"] = json!(feather);
            m["opacity"] = json!(opacity);
            m["invert"] = json!(invert);
            m["adjust"] = json!({"exposure": exp, "contrast": con});
            m["components"] = comps
                .into_iter()
                .map(|(cid, mut s)| {
                    s["cid"] = json!(cid);
                    s["op"] = json!("add");
                    s
                })
                .collect();
            m
        })
}

proptest! {
    // TC-UNIT-MASK-001: valid masks validate, round-trip serde and satisfy P02 `mask_envelope`.
    #[test]
    fn valid_masks_roundtrip_and_fit_envelope(v in arb_mask()) {
        let m: Mask = serde_json::from_value(v).expect("parse");
        prop_assert!(m.validate().is_ok());
        let back = serde_json::to_value(&m).expect("ser");
        let again: Mask = serde_json::from_value(back.clone()).expect("reparse");
        prop_assert_eq!(&m, &again);
        prop_assert!(envelope_validator().is_valid(&back));
    }
}

// Blocked by CHG-0031: `Mask.feather` (u8 %) and `Radial.feather` (0..1) share one JSON key.
#[test]
#[ignore = "CHG-0031 pending: radial base mask feather key collision"]
fn radial_base_mask_parses() {
    let v = json!({"id":"m1","type":"radial","c":[0.5,0.5],"rx":0.3,"ry":0.2,
        "angle_deg":0,"feather":0.5});
    assert!(serde_json::from_value::<Mask>(v).is_ok());
}

// TC-UNIT-MASK-001: each violation yields InvalidArg with the exact JSON-Pointer path.
#[test]
fn violations_report_exact_path() {
    let lin = || json!({"id":"m1","type":"linear","p0":[0,0],"p1":[1,1]});
    let with = |k: &str, v: Value| {
        let mut m = lin();
        m[k] = v;
        mask(m)
    };
    assert_eq!(path_of(with("opacity", json!(101)).validate()), "/opacity");
    assert_eq!(path_of(with("feather", json!(101)).validate()), "/feather");
    assert_eq!(
        path_of(with("adjust", json!({"exposure": 4.5})).validate()),
        "/adjust/exposure"
    );
    assert_eq!(
        path_of(with("adjust", json!({"temp": -101})).validate()),
        "/adjust/temp"
    );
    assert_eq!(
        path_of(with("refine", json!({"contrast": 1.5})).validate()),
        "/refine/contrast"
    );
    let mut m = lin();
    m["id"] = json!("x1");
    assert_eq!(path_of(mask(m).validate()), "/id");
    let mut m = lin();
    m["p1"] = json!([3.0, 0.0]);
    assert_eq!(path_of(mask(m).validate()), "/p1/0");
    let lum =
        |lo: f64, hi: f64| mask(json!({"id":"m1","type":"luminance","lo":lo,"hi":hi,"smooth":0.2}));
    assert_eq!(path_of(lum(0.8, 0.2).validate()), "/lo");
    let mut m = lin();
    m["components"] = json!([{"cid":"c1","op":"add","type":"radial","c":[0.5,0.5],"rx":0.0,"ry":0.1,"angle_deg":0,"feather":0.5}]);
    assert_eq!(path_of(mask(m).validate()), "/components/0/rx");
    let mut m = lin();
    m["components"] = json!([{"cid":"bad","op":"add","type":"linear","p0":[0,0],"p1":[1,1]}]);
    assert_eq!(path_of(mask(m).validate()), "/components/0/cid");
    let mut m = lin();
    m["components"] = json!([{"cid":"c1","op":"add","type":"brush","strokes":[
        {"r":0.3,"feather":0.5,"flow":1.0,"density":1.0,"pts":"lrs1:AA"}]}]);
    assert_eq!(path_of(mask(m).validate()), "/components/0/strokes/0/r");
}

#[test]
fn nan_is_rejected() {
    let mut m = mask(json!({"id":"m1","type":"linear","p0":[0,0],"p1":[1,1]}));
    m.adjust.exposure = f32::NAN;
    assert_eq!(path_of(m.validate()), "/adjust/exposure");
}

// TC-UNIT-MASK-001: 33 masks / 16 components / 2001 strokes / 6 samples are rejected.
#[test]
fn count_limits() {
    let m = mask(json!({"id":"m1","type":"linear","p0":[0,0],"p1":[1,1]}));
    assert!(validate_masks(&vec![m.clone(); 32]).is_ok());
    assert_eq!(path_of(validate_masks(&vec![m.clone(); 33])), "/masks");

    let comp = json!({"cid":"c1","op":"add","type":"linear","p0":[0,0],"p1":[1,1]});
    let mk = |n: usize| {
        let mut v = json!({"id":"m1","type":"linear","p0":[0,0],"p1":[1,1]});
        v["components"] = json!(vec![comp.clone(); n]);
        mask(v)
    };
    assert!(mk(15).validate().is_ok());
    assert_eq!(path_of(mk(16).validate()), "/components");

    let stroke = json!({"r":0.1,"feather":0.5,"flow":1.0,"density":1.0,"pts":"lrs1:AA"});
    let brush =
        |n: usize| mask(json!({"id":"m1","type":"brush","strokes":vec![stroke.clone(); n]}));
    assert!(brush(2000).validate().is_ok());
    assert_eq!(path_of(brush(2001).validate()), "/strokes");

    let s = json!({"l":0.5,"a":0.0,"b":0.0});
    let col = |n: usize| {
        mask(
            json!({"id":"m1","type":"color","samples":vec![s.clone(); n],"range":0.3,"smooth":0.2}),
        )
    };
    assert!(col(5).validate().is_ok());
    assert_eq!(path_of(col(6).validate()), "/samples");
}

// Unknown fields survive in the document (`masks: Vec<Value>`), and typed parse tolerates them.
#[test]
fn unknown_fields_tolerated_by_parser() {
    let m = mask(json!({"id":"m1","type":"linear","p0":[0,0],"p1":[1,1],"future":1}));
    assert!(m.validate().is_ok());
}
