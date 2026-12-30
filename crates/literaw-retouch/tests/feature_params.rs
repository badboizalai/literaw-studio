//! TC-UNIT-FEAT-001: R04 layer params, schema, level defaults, caps, legacy read,
//! sidecar v3 round-trip and History `/retouch/layers` (SPEC-R04).
#![allow(clippy::expect_used, clippy::float_cmp)]

use std::mem::size_of;

use literaw_io::sidecar::{ParamChangeLite, SidecarDoc, apply_ops, inverse_ops, ops_from_change};
use literaw_retouch::features::{
    AUTO_CAP, CapHit, DecodedFeatureLayer, EyeEnhanceParams, FeatureLayer, FeatureMetrics,
    FeatureNotice, FeatureParamsError, FeatureSkip, FeatureUniforms, LipColorParams,
    TeethWhitenParams, caps, decode_layer, eye_mouth_schema_json, level_defaults, soft_clip,
    validate_layer,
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
    let schema: Value = serde_json::from_str(&eye_mouth_schema_json()).expect("json");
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
        "id": "r1",
        "type": kind,
        "face_ref": { "faceId": "0123456789abcdef", "bboxNorm": [0.1, 0.1, 0.5, 0.5] },
        "params": params
    })
}

fn all_layers() -> [(Value, DecodedFeatureLayer); 3] {
    [
        (
            layer(
                "eye_enhance",
                &json!({ "brighten": 20, "vessel": 40, "detail": 15 }),
            ),
            DecodedFeatureLayer::EyeEnhance(EyeEnhanceParams {
                brighten: 20,
                vessel: 40,
                detail: 15,
            }),
        ),
        (
            layer("teeth_whiten", &json!({ "amount": 25 })),
            DecodedFeatureLayer::TeethWhiten(TeethWhitenParams { amount: 25 }),
        ),
        (
            layer(
                "lip_color",
                &json!({ "saturation": -30, "hue": 25, "gloss": 40 }),
            ),
            DecodedFeatureLayer::LipColor(LipColorParams {
                saturation: -30,
                hue: 25,
                gloss: 40,
            }),
        ),
    ]
}

// TC-UNIT-FEAT-001
#[test]
fn committed_schema_matches_generator() {
    let committed = read_text("SPEC-R04-eyes-teeth-lips/contracts/eye_mouth.schema.json");
    assert_eq!(committed, eye_mouth_schema_json(), "run gen-contracts");
}

// TC-UNIT-FEAT-001
#[test]
fn params_metrics_and_uniforms_round_trip_with_neutral_defaults() {
    let v = validator();

    // Neutral manual defaults (all zeros).
    assert_eq!(
        EyeEnhanceParams::default(),
        EyeEnhanceParams {
            brighten: 0,
            vessel: 0,
            detail: 0,
        }
    );
    assert_eq!(
        TeethWhitenParams::default(),
        TeethWhitenParams { amount: 0 }
    );
    assert_eq!(
        LipColorParams::default(),
        LipColorParams {
            saturation: 0,
            hue: 0,
            gloss: 0,
        }
    );

    for (value, expected) in all_layers() {
        assert!(v.is_valid(&value), "{value}");
        assert_eq!(validate_layer(&value), Ok(expected));
        assert_eq!(decode_layer(&value), Ok(Some(expected)));

        let mut again = value.clone();
        again["params"] = match expected {
            DecodedFeatureLayer::EyeEnhance(p) => serde_json::to_value(p),
            DecodedFeatureLayer::TeethWhiten(p) => serde_json::to_value(p),
            DecodedFeatureLayer::LipColor(p) => serde_json::to_value(p),
        }
        .expect("serialize");
        assert!(v.is_valid(&again), "{again}");
        assert_eq!(validate_layer(&again), Ok(expected));
    }

    // FeatureMetrics + CapHit + FeatureNotice serde wire format (camelCase / snake_case).
    let metrics = FeatureMetrics {
        face_id: "0123456789abcdef".into(),
        sclera_l_star: Some([75.0, 82.0]),
        sclera_dl_star: Some(7.0),
        sclera_c_ratio: Some(0.8),
        redness_reduction: Some(0.6),
        iris_dl_star: Some(4.0),
        iris_contrast_ratio: Some(0.95),
        teeth_l_star: Some([78.0, 84.0]),
        teeth_l95: Some(89.5),
        teeth_b_star: Some([16.0, 11.0]),
        yellow_reduction: Some(0.3125),
        teeth_vs_sclera_dl: Some(2.0),
        lip_dh: Some(5.0),
        lip_c_ratio: Some(1.15),
        cap_hits: vec![
            CapHit::ScleraLMax,
            CapHit::ScleraCFloor,
            CapHit::IrisContrast,
            CapHit::TeethLMax,
            CapHit::TeethBFloor,
            CapHit::Gamut,
        ],
    };
    let wire = serde_json::to_value(&metrics).expect("ser metrics");
    assert_eq!(wire["faceId"], "0123456789abcdef");
    assert_eq!(wire["teethL95"], 89.5);
    assert_eq!(wire["teethVsScleraDl"], 2.0);
    assert_eq!(
        wire["capHits"],
        json!([
            "sclera_l_max",
            "sclera_c_floor",
            "iris_contrast",
            "teeth_l_max",
            "teeth_b_floor",
            "gamut"
        ])
    );
    assert_eq!(
        serde_json::from_value::<FeatureMetrics>(wire).expect("de metrics"),
        metrics
    );

    let notice = FeatureNotice {
        face_id: "0123456789abcdef".into(),
        layer: FeatureLayer::TeethWhiten,
        reason: FeatureSkip::TeethNotVisible,
    };
    let nwire = serde_json::to_value(&notice).expect("ser notice");
    assert_eq!(
        nwire,
        json!({
            "faceId": "0123456789abcdef",
            "type": "teeth_whiten",
            "reason": "teeth_not_visible"
        })
    );
    assert_eq!(
        serde_json::from_value::<FeatureNotice>(nwire).expect("de notice"),
        notice
    );

    // FeatureUniforms is 64 B bytemuck Pod + Zeroable.
    assert_eq!(size_of::<FeatureUniforms>(), 64);
    let zeros: FeatureUniforms = bytemuck::Zeroable::zeroed();
    assert_eq!(bytemuck::bytes_of(&zeros), &[0u8; 64]);
}

// TC-UNIT-FEAT-001
#[test]
fn rejects_out_of_range_missing_fields_and_invalid_face_ref() {
    let v = validator();

    // Unsigned 0..=100 fields.
    let u100_cases: [(usize, &[&str]); 3] = [
        (0, &["brighten", "vessel", "detail"]),
        (1, &["amount"]),
        (2, &["gloss"]),
    ];
    for (idx, keys) in u100_cases {
        let (base, _) = all_layers()[idx].clone();
        for &key in keys {
            for val in [0, 100, 101, -1] {
                let mut l = base.clone();
                l["params"][key] = json!(val);
                let ok = (0..=100).contains(&val);
                assert_eq!(v.is_valid(&l), ok, "schema {key}={val}");
                assert_eq!(validate_layer(&l).is_ok(), ok, "validate {key}={val}");
            }
        }
    }

    // Signed -100..=100 fields on lip_color.
    let (lip_base, _) = all_layers()[2].clone();
    for key in ["saturation", "hue"] {
        for val in [-100, 0, 100, -101, 101] {
            let mut l = lip_base.clone();
            l["params"][key] = json!(val);
            let ok = (-100..=100).contains(&val);
            assert_eq!(v.is_valid(&l), ok, "schema {key}={val}");
            assert_eq!(validate_layer(&l).is_ok(), ok, "validate {key}={val}");
        }
    }

    // Missing params or missing required field inside params.
    for (mut l, _) in all_layers() {
        l.as_object_mut().expect("obj").remove("params");
        assert!(!v.is_valid(&l), "missing params");
        assert_eq!(
            validate_layer(&l),
            Err(FeatureParamsError::Missing("params"))
        );
    }
    for (idx, key) in [(0, "detail"), (1, "amount"), (2, "gloss")] {
        let (mut l, _) = all_layers()[idx].clone();
        l["params"].as_object_mut().expect("obj").remove(key);
        assert!(!v.is_valid(&l), "missing {key}");
        assert!(validate_layer(&l).is_err(), "missing {key}");
    }

    // Unknown field inside params.
    let mut extra = layer("teeth_whiten", &json!({ "amount": 10, "extra": 1 }));
    assert!(!v.is_valid(&extra));
    assert!(validate_layer(&extra).is_err());

    // Missing face_ref.
    let mut no_face = layer("teeth_whiten", &json!({ "amount": 10 }));
    no_face.as_object_mut().expect("obj").remove("face_ref");
    assert!(!v.is_valid(&no_face));
    assert_eq!(
        validate_layer(&no_face),
        Err(FeatureParamsError::Missing("face_ref"))
    );

    // New face (hex faceId) with bboxNorm: null must be rejected.
    let mut null_bbox = layer("teeth_whiten", &json!({ "amount": 10 }));
    null_bbox["face_ref"]["bboxNorm"] = Value::Null;
    assert!(!v.is_valid(&null_bbox));
    assert_eq!(
        validate_layer(&null_bbox),
        Err(FeatureParamsError::InvalidFaceRef)
    );

    // lip_color with auto: true must be rejected; auto: false accepted.
    let mut lip_auto = lip_base.clone();
    lip_auto["auto"] = json!(true);
    assert!(!v.is_valid(&lip_auto));
    assert_eq!(
        validate_layer(&lip_auto),
        Err(FeatureParamsError::AutoNotAllowed)
    );
    lip_auto["auto"] = json!(false);
    assert!(v.is_valid(&lip_auto));
    assert!(validate_layer(&lip_auto).is_ok());

    // Unsupported layer type.
    extra["type"] = json!("skin_smooth");
    assert_eq!(validate_layer(&extra), Err(FeatureParamsError::LayerType));
    assert_eq!(decode_layer(&extra), Err(FeatureParamsError::LayerType));
}

// TC-UNIT-FEAT-001
#[test]
fn legacy_layers_sidecar_v3_round_trip_and_history_retouch_layers() {
    let v = validator();

    // Legacy face_ref (legacy:0 with bboxNorm: null) remains valid and readable.
    let legacy_face = json!({
        "id": "r1",
        "type": "eye_enhance",
        "face_ref": { "faceId": "legacy:0", "bboxNorm": null },
        "params": { "brighten": 15, "vessel": 20, "detail": 5 }
    });
    assert!(v.is_valid(&legacy_face), "legacy face_ref must validate");
    assert_eq!(
        validate_layer(&legacy_face),
        Ok(DecodedFeatureLayer::EyeEnhance(EyeEnhanceParams {
            brighten: 15,
            vessel: 20,
            detail: 5,
        }))
    );
    assert_eq!(
        decode_layer(&legacy_face),
        Ok(Some(DecodedFeatureLayer::EyeEnhance(EyeEnhanceParams {
            brighten: 15,
            vessel: 20,
            detail: 5,
        })))
    );

    // Legacy stored layers without face_ref or params decode as identity (Ok(None))
    // and survive sidecar v3 round-trip untouched.
    let legacy_stored = vec![
        json!({ "id": "r2", "type": "eye_enhance" }),
        json!({ "id": "r3", "type": "teeth_whiten", "params": { "amount": 20 } }),
        json!({ "id": "r4", "type": "lip_color", "params": { "future": 1 } }),
    ];
    for l in &legacy_stored {
        assert_eq!(decode_layer(l), Ok(None), "{l}");
    }

    let mut layers = vec![legacy_face];
    layers.extend(legacy_stored);
    layers.extend(all_layers().map(|(l, _)| l));

    let v1 = read("SPEC-P13-sidecar-history/contracts/fixtures/v1-full.literaw.json");
    let (mut doc, _) = literaw_io::sidecar::migrate_to_current(v1).expect("migrate");
    doc["retouch"]["layers"] = json!(layers);
    doc["snapshots"] = json!([{
        "id": "s1",
        "name": "r04",
        "created": "2026-01-01T00:00:00Z",
        "state": { "retouch": { "layers": layers } }
    }]);
    let saved = SidecarDoc::from_value(doc.clone())
        .expect("load sidecar v3")
        .to_value()
        .expect("save sidecar v3");
    assert_eq!(saved["retouch"]["layers"], doc["retouch"]["layers"]);
    assert_eq!(saved["snapshots"], doc["snapshots"]);

    // History patch on `/retouch/layers` applies and inverts cleanly.
    let before_layers = json!([]);
    let after_layers = json!(all_layers().map(|(l, _)| l));
    let change = ParamChangeLite {
        changed_paths: vec!["/retouch/layers".into()],
        before: json!({ "retouch": { "layers": before_layers } }),
        after: json!({ "retouch": { "layers": after_layers } }),
        label: Some("retouch.face.eye_brighten".into()),
        coalesce_key: None,
        source: "ui",
    };
    let ops = ops_from_change(&change);
    assert!(
        ops.iter()
            .all(|op| op.path().starts_with("/retouch/layers")),
        "ops must target /retouch/layers: {ops:?}"
    );
    let mut doc_val = saved;
    doc_val["retouch"]["layers"] = before_layers.clone();
    apply_ops(&mut doc_val, &ops, true).expect("apply ops");
    assert_eq!(doc_val["retouch"]["layers"], after_layers);
    let inv = inverse_ops(&ops);
    apply_ops(&mut doc_val, &inv, true).expect("undo ops");
    assert_eq!(doc_val["retouch"]["layers"], before_layers);
}

// TC-UNIT-FEAT-001
#[test]
fn level_defaults_auto_cap_and_caps_follow_contract() {
    assert_eq!(level_defaults(0), None);
    assert_eq!(level_defaults(4), None);
    assert_eq!(
        level_defaults(1),
        Some((
            EyeEnhanceParams {
                brighten: 10,
                vessel: 25,
                detail: 0,
            },
            TeethWhitenParams { amount: 15 },
        ))
    );
    assert_eq!(
        level_defaults(2),
        Some((
            EyeEnhanceParams {
                brighten: 20,
                vessel: 40,
                detail: 15,
            },
            TeethWhitenParams { amount: 25 },
        ))
    );
    assert_eq!(
        level_defaults(3),
        Some((
            EyeEnhanceParams {
                brighten: 30,
                vessel: 50,
                detail: 25,
            },
            TeethWhitenParams { amount: 35 },
        ))
    );

    assert_eq!(
        AUTO_CAP,
        [
            [0, 0, 0, 0],
            [20, 40, 15, 25],
            [35, 60, 30, 40],
            [50, 70, 40, 55]
        ]
    );

    assert_eq!(caps::SCLERA_L_MAX_OK, 0.931);
    assert_eq!(caps::SCLERA_DL_MAX_OK, 0.103);
    assert_eq!(caps::SCLERA_C_FLOOR_ABS, 0.006);
    assert_eq!(caps::SCLERA_C_FLOOR_REL, 0.35);
    assert_eq!(caps::VESSEL_MAX_REMOVAL, 0.8);
    assert_eq!(caps::IRIS_DL_MAX_OK, 0.069);
    assert_eq!(caps::IRIS_CONTRAST_KEEP, 0.85);
    assert_eq!(caps::TEETH_L_MAX_OK, 0.931);
    assert_eq!(caps::TEETH_DL_MAX_OK, 0.086);
    assert_eq!(caps::TEETH_B_FLOOR_ABS, 0.006);
    assert_eq!(caps::TEETH_B_FLOOR_REL, 0.35);
    assert_eq!(caps::LIP_C_GAIN, 0.4);
    assert_eq!(caps::LIP_HUE_MAX_DEG, 20.0);

    // soft_clip: identity at/below knee, strictly below ceil above knee.
    assert_eq!(soft_clip(0.85, 0.900, 0.931), 0.85);
    assert_eq!(soft_clip(0.900, 0.900, 0.931), 0.900);
    let clipped = soft_clip(1.05, 0.900, 0.931);
    assert!(clipped > 0.900 && clipped < 0.931, "clipped={clipped}");
}
