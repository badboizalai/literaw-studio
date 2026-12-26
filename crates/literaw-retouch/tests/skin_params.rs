//! TC-UNIT-SKIN-008: skin layer params, schema, level defaults, legacy read (SPEC-R01).
#![allow(clippy::expect_used, clippy::panic)]

use literaw_retouch::skin::{
    DnbManualParams, DnbSign, DnbStroke, SkinLayer, SkinMode, SkinSmoothParams, decode_layer,
    level_defaults, skin_smooth_schema_json,
};
use serde_json::{Value, json};

const CONTRACTS: &str = "../../specs/features";

fn read(rel: &str) -> Value {
    let path = format!("{}/{CONTRACTS}/{rel}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).expect("read contract")).expect("json")
}

fn validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&skin_smooth_schema_json()).expect("json");
    let p02 = read("SPEC-P02-processing-graph-params/contracts/params.schema.json");
    let p13 = read("SPEC-P13-sidecar-history/contracts/sidecar.schema.json");
    let registry = jsonschema::Registry::new()
        .add("https://literaw.app/schema/params/2.json", p02)
        .expect("p02")
        .add("https://literaw.app/schema/sidecar/3.json", p13)
        .expect("p13")
        .prepare()
        .expect("registry");
    jsonschema::options()
        .with_registry(&registry)
        .build(&schema)
        .expect("compile schema")
}

fn ai_layer() -> Value {
    json!({
        "id": "r1", "type": "skin_smooth",
        "ai": { "task": "face_parts", "classes": ["face_skin"], "model": "m@1.0.0", "capability": "full" },
        "face_ref": { "faceId": "0123456789abcdef", "bboxNorm": [0.1, 0.1, 0.5, 0.5] },
        "params": { "mode": "highpass", "amount": 35, "texture": 70 }
    })
}

fn smooth(layer: &Value) -> Option<SkinSmoothParams> {
    match decode_layer(layer).expect("decode") {
        SkinLayer::SkinSmooth(p) => p,
        SkinLayer::DnbManual(_) => panic!("wrong layer type"),
    }
}

// TC-UNIT-SKIN-008
#[test]
fn committed_schema_matches_generator() {
    let path = format!(
        "{}/{CONTRACTS}/SPEC-R01-skin-smoothing/contracts/skin_smooth.schema.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let committed = std::fs::read_to_string(path).expect("read schema");
    assert_eq!(committed, skin_smooth_schema_json(), "run gen-contracts");
}

// TC-UNIT-SKIN-008
#[test]
fn params_round_trip_and_optional_defaults() {
    for mode in [
        SkinMode::Highpass,
        SkinMode::Freqsep,
        SkinMode::NeutralGray,
        SkinMode::Ai,
    ] {
        let p = SkinSmoothParams {
            mode,
            fs_radius: 1.05,
            ..SkinSmoothParams::default()
        };
        let v = serde_json::to_value(&p).expect("ser");
        assert_eq!(
            serde_json::from_value::<SkinSmoothParams>(v).expect("de"),
            p
        );
    }
    assert_eq!(smooth(&ai_layer()), Some(SkinSmoothParams::default()));

    let dnb = DnbManualParams {
        skin_only: false,
        strokes: vec![DnbStroke {
            sign: DnbSign::Burn,
            flow_pct: 2.0,
            radius: 0.02,
            feather: 80,
            pts: "lrs1:AbC_-9".into(),
        }],
    };
    let layer = json!({ "id": "r2", "type": "dnb_manual", "params": dnb });
    assert_eq!(
        decode_layer(&layer).expect("dnb"),
        SkinLayer::DnbManual(dnb)
    );
    assert!(validator().is_valid(&layer));
}

// TC-UNIT-SKIN-008
#[test]
fn percent_range_and_radius_step() {
    let v = validator();
    for key in [
        "amount",
        "texture",
        "dnb",
        "fs_low",
        "fs_high",
        "dnb_burn",
        "dnb_contour",
    ] {
        for value in [0, 100, 101, -1] {
            let mut layer = ai_layer();
            layer["params"][key] = json!(value);
            assert_eq!(
                v.is_valid(&layer),
                (0..=100).contains(&value),
                "schema {key}={value}"
            );
            // -1 does not fit the type (identity); 101 is out of range (error).
            match value {
                101 => assert!(decode_layer(&layer).is_err(), "{key}=101"),
                -1 => assert_eq!(smooth(&layer), None, "{key}=-1"),
                _ => assert!(smooth(&layer).is_some(), "{key}={value}"),
            }
        }
    }
    for (radius, ok) in [
        (0.5, true),
        (1.05, true),
        (2.0, true),
        (0.45, false),
        (2.05, false),
        (1.02, false),
    ] {
        let mut layer = ai_layer();
        layer["params"]["fs_radius"] = json!(radius);
        assert_eq!(decode_layer(&layer).is_ok(), ok, "fs_radius={radius}");
    }
}

// TC-UNIT-SKIN-008
#[test]
fn dnb_stroke_limits() {
    let base = json!({ "id": "r2", "type": "dnb_manual", "params": { "strokes": [
        { "sign": "dodge", "flow_pct": 2, "radius": 0.25, "feather": 80, "pts": "lrs1:AA" }
    ] } });
    match decode_layer(&base).expect("ok") {
        SkinLayer::DnbManual(p) => assert!(p.skin_only, "skin_only defaults to true"),
        SkinLayer::SkinSmooth(_) => panic!("wrong layer type"),
    }
    let v = validator();
    for (key, bad) in [
        ("flow_pct", json!(0.4)),
        ("flow_pct", json!(10.5)),
        ("radius", json!(0)),
        ("radius", json!(0.26)),
        ("feather", json!(101)),
        ("pts", json!("abc")),
        ("pts", json!("lrs1:")),
        ("pts", json!("lrs1:a b")),
    ] {
        let mut layer = base.clone();
        layer["params"]["strokes"][0][key] = bad.clone();
        assert!(decode_layer(&layer).is_err(), "{key}={bad}");
        assert!(!v.is_valid(&layer), "schema {key}={bad}");
    }
}

// TC-UNIT-SKIN-008
#[test]
fn ai_skin_requires_face_ref() {
    let v = validator();
    assert!(v.is_valid(&ai_layer()));
    assert!(decode_layer(&ai_layer()).is_ok());

    let mut no_face = ai_layer();
    no_face.as_object_mut().expect("obj").remove("face_ref");
    let mut both = ai_layer();
    both["mask"] = json!({ "ref": "m1" });
    let mut wrong_class = ai_layer();
    wrong_class["ai"]["classes"] = json!(["hair"]);
    let mut neither = no_face.clone();
    neither.as_object_mut().expect("obj").remove("ai");
    for (name, layer) in [
        ("no face_ref", no_face),
        ("ai+mask", both),
        ("class", wrong_class),
        ("no source", neither),
    ] {
        assert!(!v.is_valid(&layer), "schema: {name}");
        assert!(decode_layer(&layer).is_err(), "decode: {name}");
    }
}

// TC-UNIT-SKIN-008
#[test]
fn level_defaults_follow_table() {
    assert_eq!(level_defaults(0, None), None);
    assert_eq!(level_defaults(4, None), None);
    let row = |level, ctx| {
        let p = level_defaults(level, ctx).expect("layer");
        (p.mode, p.amount, p.texture, p.dnb)
    };
    assert_eq!(row(1, None), (SkinMode::Highpass, 20, 85, 0));
    assert_eq!(row(2, None), (SkinMode::Highpass, 35, 70, 30));
    assert_eq!(row(3, None), (SkinMode::Freqsep, 50, 55, 50));
    assert_eq!(row(2, Some(45)).1, 35);
    assert_eq!(row(2, Some(10)).1, 10);
}

// TC-UNIT-SKIN-008
#[test]
fn legacy_fixture_reads_45_65_without_changing_data() {
    let v1 = read("SPEC-P13-sidecar-history/contracts/fixtures/v1-full.literaw.json");
    let (doc, _) = literaw_io::sidecar::migrate_to_current(v1).expect("migrate");
    let layer = &doc["retouch"]["layers"][0];
    let before = layer.clone();
    let p = smooth(layer).expect("readable");
    assert_eq!(
        (p.mode, p.amount, p.texture, p.dnb),
        (SkinMode::Highpass, 45, 65, 0)
    );
    assert_eq!(layer, &before);
}

// TC-UNIT-SKIN-008
#[test]
fn legacy_aliases_and_identity_fallback() {
    let layer = |algo: &str, params: Value| json!({ "id": "r1", "type": "skin_smooth", "algo": algo, "mask": { "ref": "m1" }, "params": params });
    let p = smooth(&layer("studio", json!({}))).expect("studio");
    assert_eq!(
        (p.mode, p.amount, p.texture, p.dnb),
        (SkinMode::Freqsep, 0, 100, 0)
    );
    let p = smooth(&layer(
        "light",
        json!({ "smooth": 45, "amount": 10, "mode": "neutral_gray" }),
    ))
    .expect("canonical wins");
    assert_eq!((p.mode, p.amount), (SkinMode::NeutralGray, 10));
    let mut aliases_only = layer("light", json!({ "smooth": 45 }));
    aliases_only.as_object_mut().expect("obj").remove("algo");
    assert_eq!(
        smooth(&aliases_only).expect("aliases").mode,
        SkinMode::Highpass
    );

    assert_eq!(smooth(&layer("magic", json!({ "smooth": 45 }))), None);
    assert_eq!(smooth(&layer("light", json!({ "smooth": 0.45 }))), None);
    assert_eq!(smooth(&layer("light", json!({ "mode": "future" }))), None);

    let mut missing = ai_layer();
    missing["params"]
        .as_object_mut()
        .expect("obj")
        .remove("texture");
    assert!(
        decode_layer(&missing).is_err(),
        "canonical layer requires texture"
    );
}
