//! TC-UNIT-SKIN-071: R03 layer params, schema, preset table, level defaults, legacy read.
#![allow(clippy::expect_used)]

use literaw_io::sidecar::SidecarDoc;
use literaw_retouch::tone::{
    ApplyTo, IMPL_VERSION, PresetDef, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneCaps,
    ToneLayer, ToneParamsError, TonePreset, decode_layer, level_defaults, preset_def,
    skin_tone_schema_json,
};
use serde_json::{Value, json};

const CONTRACTS: &str = "../../specs/features";

fn read_text(rel: &str) -> String {
    let path = format!("{}/{CONTRACTS}/{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("read contract")
}

fn read(rel: &str) -> Value {
    serde_json::from_str(&read_text(rel)).expect("json")
}

fn validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&skin_tone_schema_json()).expect("json");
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

fn layer(kind: &str, params: &Value) -> Value {
    json!({
        "id": "r1", "type": kind,
        "ai": { "task": "face_parts", "classes": ["face_skin"], "model": "m@1.0.0", "capability": "full" },
        "face_ref": { "faceId": "0123456789abcdef", "bboxNorm": [0.1, 0.1, 0.5, 0.5] },
        "params": params
    })
}

fn all_layers() -> [(Value, ToneLayer); 3] {
    [
        (
            layer("skin_even", &json!({ "amount": 30 })),
            ToneLayer::Even(SkinEvenParams {
                amount: 30,
                keep_flush: 40,
                body_match: 0,
            }),
        ),
        (
            layer("skin_redness", &json!({ "amount": 20 })),
            ToneLayer::Redness(SkinRednessParams {
                amount: 20,
                keep_flush: 40,
            }),
        ),
        (
            layer(
                "skin_tone",
                &json!({ "preset": "cool_white", "amount": 40 }),
            ),
            ToneLayer::Tone(SkinToneParams {
                preset: TonePreset::CoolWhite,
                amount: 40,
                apply_to: ApplyTo::AllSkin,
            }),
        ),
    ]
}

// TC-UNIT-SKIN-071
#[test]
fn committed_schema_matches_generator() {
    let committed = read_text("SPEC-R03-skin-tone-unify/contracts/skin_tone.schema.json");
    assert_eq!(committed, skin_tone_schema_json(), "run gen-contracts");
}

// TC-UNIT-SKIN-071
#[test]
fn params_round_trip_with_defaults() {
    let v = validator();
    for (value, expected) in all_layers() {
        assert!(v.is_valid(&value), "{value}");
        let got = decode_layer(&value).expect("decode").expect("renderable");
        assert_eq!(got, expected);
        let mut again = value.clone();
        again["params"] = match &got {
            ToneLayer::Even(p) => serde_json::to_value(p),
            ToneLayer::Redness(p) => serde_json::to_value(p),
            ToneLayer::Tone(p) => serde_json::to_value(p),
        }
        .expect("serialize");
        assert!(v.is_valid(&again), "{again}");
        assert_eq!(decode_layer(&again).expect("decode"), Some(expected));
    }
    for (wire, preset) in [
        ("keep", TonePreset::Keep),
        ("cool_white", TonePreset::CoolWhite),
        ("warm_white", TonePreset::WarmWhite),
        ("cream", TonePreset::Cream),
        ("honey", TonePreset::Honey),
    ] {
        assert_eq!(serde_json::to_value(preset).expect("ser"), json!(wire));
    }
    assert_eq!(TonePreset::default(), TonePreset::Keep);
}

// TC-UNIT-SKIN-071
#[test]
fn required_fields_and_percent_range() {
    let v = validator();
    let fields: [(usize, &[&str]); 3] = [
        (0, &["amount", "keep_flush", "body_match"]),
        (1, &["amount", "keep_flush"]),
        (2, &["amount"]),
    ];
    for (i, keys) in fields {
        let (base, _) = all_layers()[i].clone();
        for &key in keys {
            for value in [0, 100, 101, -1] {
                let mut l = base.clone();
                l["params"][key] = json!(value);
                assert_eq!(v.is_valid(&l), (0..=100).contains(&value), "{key}={value}");
                match value {
                    101 => assert_eq!(decode_layer(&l), Err(ToneParamsError::OutOfRange(key))),
                    -1 => assert_eq!(decode_layer(&l), Ok(None)),
                    _ => assert!(matches!(decode_layer(&l), Ok(Some(_)))),
                }
            }
        }
    }
    for (i, key) in [(0, "amount"), (1, "amount"), (2, "amount"), (2, "preset")] {
        let (mut l, _) = all_layers()[i].clone();
        l["params"].as_object_mut().expect("obj").remove(key);
        assert!(!v.is_valid(&l), "{i} without {key}");
        assert_eq!(decode_layer(&l), Ok(None));
    }
    let mut extra = layer("skin_redness", &json!({ "amount": 1, "x": 1 }));
    assert!(!v.is_valid(&extra));
    assert_eq!(decode_layer(&extra), Ok(None));
    extra["type"] = json!("skin_smooth");
    assert_eq!(decode_layer(&extra), Err(ToneParamsError::LayerType));
}

fn legacy_layers() -> Vec<Value> {
    // P13 rejects a face `ai` source without `face_ref` and vice versa, so saved
    // legacy layers lack both.
    let mut unbound = layer("skin_tone", &json!({ "preset": "cream", "amount": 40 }));
    let obj = unbound.as_object_mut().expect("obj");
    obj.remove("ai");
    obj.remove("face_ref");
    let mut masked = unbound.clone();
    masked["mask"] = json!({ "ref": "m1" });
    let mut no_params = layer("skin_tone", &json!({}));
    no_params.as_object_mut().expect("obj").remove("params");
    vec![
        unbound,
        no_params,
        masked,
        layer("skin_tone", &json!({ "preset": "future", "amount": 40 })),
        json!({ "id": "r2", "type": "skin_even" }),
    ]
}

// TC-UNIT-SKIN-071
#[test]
fn legacy_layers_are_identity_and_survive_sidecar_and_snapshot() {
    let mut layers = legacy_layers();
    for l in &layers {
        assert_eq!(decode_layer(l), Ok(None), "{l}");
    }
    let mut no_face = layer("skin_even", &json!({ "amount": 1 }));
    no_face.as_object_mut().expect("obj").remove("face_ref");
    assert_eq!(decode_layer(&no_face), Ok(None));
    layers.extend(all_layers().map(|(l, _)| l));
    let v1 = read("SPEC-P13-sidecar-history/contracts/fixtures/v1-full.literaw.json");
    let (mut doc, _) = literaw_io::sidecar::migrate_to_current(v1).expect("migrate");
    doc["retouch"]["layers"] = json!(layers);
    doc["snapshots"] = json!([{
        "id": "s1", "name": "a", "created": "2026-01-01T00:00:00Z",
        "state": { "retouch": { "layers": layers } }
    }]);
    let saved = SidecarDoc::from_value(doc.clone())
        .expect("load")
        .to_value()
        .expect("save");
    assert_eq!(saved["retouch"]["layers"], doc["retouch"]["layers"]);
    assert_eq!(saved["snapshots"], doc["snapshots"]);
}

// TC-UNIT-SKIN-071
#[test]
fn preset_table_v1_and_caps_follow_contract() {
    assert_eq!(IMPL_VERSION, 1);
    for (preset, dl_x100, dh_deg, kappa, highlight_soft) in [
        (TonePreset::Keep, 0.0, 0.0, 1.0, 0.0),
        (TonePreset::CoolWhite, 4.0, -4.0, 0.88, 0.0),
        (TonePreset::WarmWhite, 3.0, 1.0, 0.95, 0.0),
        (TonePreset::Cream, 2.0, 2.0, 0.88, 0.3),
        (TonePreset::Honey, -1.0, 3.0, 1.08, 0.0),
    ] {
        let expected = PresetDef {
            dl_x100,
            dh_deg,
            kappa,
            highlight_soft,
        };
        assert_eq!(preset_def(preset), expected, "{preset:?}");
    }
    assert_eq!(
        ToneCaps::new(8.0),
        ToneCaps {
            max_dh_ab: 4.0,
            c_ratio: (0.85, 1.10),
            max_mean_dl_star: 6.0,
            c_floor_ok: 0.030,
            c_mean_floor_ab: 12.0,
        }
    );
    assert_eq!(ToneCaps::new(4.0), {
        let mut c = ToneCaps::new(8.0);
        c.max_mean_dl_star = 4.0;
        c
    });
}

// TC-UNIT-SKIN-071: spec §6.1, default tone is `keep`.
#[test]
fn level_and_context_defaults() {
    let amounts = |level, ctx, tone| {
        let l = level_defaults(level, ctx, tone);
        (
            l.redness.map(|p| (p.amount, p.keep_flush)),
            l.even.map(|p| (p.amount, p.keep_flush, p.body_match)),
            l.tone.map(|p| (p.preset, p.amount, p.apply_to)),
        )
    };
    let none = (None, None, None);
    let warm = Some(TonePreset::WarmWhite);
    let warm_layer = Some((TonePreset::WarmWhite, 40, ApplyTo::AllSkin));
    for level in [0, 1, 4] {
        assert_eq!(amounts(level, None, warm), none, "level {level}");
    }
    let natural = (Some((20, 40)), Some((30, 40, 0)), None);
    let studio = (Some((40, 40)), Some((50, 40, 0)), None);
    assert_eq!(amounts(2, None, None), natural);
    assert_eq!(amounts(3, None, None), studio);
    assert_eq!(amounts(3, None, Some(TonePreset::Keep)), studio);
    assert_eq!(amounts(3, None, warm), (studio.0, studio.1, warm_layer));
    assert_eq!(amounts(3, Some("newborn"), warm), none);
    for ctx in ["elderly", "mens"] {
        assert_eq!(amounts(3, Some(ctx), warm).1, Some((30, 40, 0)), "{ctx}");
        assert_eq!(amounts(3, Some(ctx), warm).2, warm_layer, "{ctx}");
    }
    assert_eq!(amounts(3, Some("corporate"), warm), studio);
}
