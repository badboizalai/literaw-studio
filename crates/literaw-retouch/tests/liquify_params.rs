#![allow(clippy::float_cmp, clippy::unwrap_used)]

use literaw_retouch::liquify::{
    Caps, ImageLiquifyMetrics, LEVEL_CAPS, Limited, LiquifyFaceParams, LiquifyManualParams,
    LiquifyMetrics, WarpUniforms, abs_caps, liquify_schema_json, validate_layer,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

const SCHEMA: &str =
    include_str!("../../../specs/features/SPEC-R05-face-liquify/contracts/liquify.schema.json");

fn validator() -> jsonschema::Validator {
    let registry = jsonschema::Registry::new()
        .add(
            "https://literaw.app/schema/params/2.json",
            serde_json::from_str::<Value>(include_str!(
                "../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
            ))
            .unwrap(),
        )
        .unwrap()
        .add(
            "https://literaw.app/schema/sidecar/3.json",
            serde_json::from_str::<Value>(include_str!(
                "../../../specs/features/SPEC-P13-sidecar-history/contracts/sidecar.schema.json"
            ))
            .unwrap(),
        )
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .build(&serde_json::from_str(SCHEMA).unwrap())
        .unwrap()
}

fn face_layer() -> Value {
    json!({
        "id": "r1",
        "type": "liquify_face",
        "face_ref": { "faceId": "0123456789abcdef", "bboxNorm": [0.1, 0.2, 0.3, 0.4] },
        "params": { "face_width": -100, "smile": 100, "protect_lines": false }
    })
}

fn manual_layer() -> Value {
    json!({
        "id": "r2",
        "type": "liquify_manual",
        "params": { "grid_w": 1, "grid_h": 2048, "codec": "f16q64+zstd+base64url", "data": "AA" }
    })
}

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    assert_eq!(
        serde_json::from_value::<T>(serde_json::to_value(value).unwrap()).unwrap(),
        *value
    );
}

// TC-UNIT-LIQ-001
#[test]
fn serde_defaults_round_trips_caps_and_uniform_layout() {
    let default = LiquifyFaceParams::default();
    assert!(default.protect_lines);
    assert_eq!(
        serde_json::from_value::<LiquifyFaceParams>(json!({})).unwrap(),
        default
    );

    let face: LiquifyFaceParams = serde_json::from_value(face_layer()["params"].clone()).unwrap();
    assert_eq!(
        (face.face_width, face.smile, face.protect_lines),
        (-100, 100, false)
    );
    round_trip(&face);
    round_trip(
        &serde_json::from_value::<LiquifyManualParams>(manual_layer()["params"].clone()).unwrap(),
    );
    round_trip(&LiquifyMetrics {
        face_id: "0123456789abcdef".into(),
        limited: vec![Limited::Fold, Limited::Identity],
        ..LiquifyMetrics::default()
    });
    round_trip(&ImageLiquifyMetrics {
        image_line_bend_max_px: 1.25,
        image_line_bend_count: 2,
    });
    round_trip(&Caps {
        eye_pct: Some(6.0),
        ..Caps::default()
    });
    assert_eq!(LEVEL_CAPS[3], [5.0, 6.0, 0.035]);
    assert_eq!(abs_caps::EYE_SIZE, 0.15);
    assert_eq!(std::mem::size_of::<WarpUniforms>(), 48);
    assert_eq!(std::mem::offset_of!(WarpUniforms, manual_scale), 32);
    assert_eq!(
        bytemuck::bytes_of(&<WarpUniforms as bytemuck::Zeroable>::zeroed()).len(),
        48
    );
}

// TC-UNIT-LIQ-001
#[test]
fn committed_schema_matches_generator() {
    assert_eq!(liquify_schema_json(), SCHEMA);
}

// TC-UNIT-LIQ-001
#[test]
fn rejects_invalid_face_references_sliders_and_landmarks() {
    let schema = validator();
    let check = |layer: &Value, valid| {
        assert_eq!(schema.is_valid(layer), valid, "{layer}");
        assert_eq!(validate_layer(layer).is_ok(), valid, "{layer}");
    };
    check(&face_layer(), true);
    for (key, min) in [
        ("eye_size", -100),
        ("eye_distance", -100),
        ("face_width", -100),
        ("jaw_vline", -100),
        ("chin", -100),
        ("nose_width", -100),
        ("nose_length", -100),
        ("mouth_size", -100),
        ("smile", 0),
    ] {
        for value in [min - 1, min, 100, 101] {
            let mut layer = face_layer();
            layer["params"][key] = json!(value);
            check(&layer, (min..=100).contains(&value));
        }
    }
    for key in ["face_ref", "params"] {
        let mut layer = face_layer();
        layer.as_object_mut().unwrap().remove(key);
        check(&layer, false);
    }
    for (face_ref, valid) in [
        (
            json!({"faceId": "0123456789abcdef", "bboxNorm": null}),
            false,
        ),
        (json!({"faceId": "0123456789abcdef"}), false),
        (
            json!({"faceId": "0123456789abcdef", "bboxNorm": [0, 0, 1, 1.01]}),
            false,
        ),
        (json!({"faceId": "legacy:0", "bboxNorm": null}), true),
        (
            json!({"faceId": "legacy:0", "bboxNorm": [0, 0, 1, 1]}),
            false,
        ),
    ] {
        let mut layer = face_layer();
        layer["face_ref"] = face_ref;
        check(&layer, valid);
    }
    for key in ["landmarks", "field"] {
        let mut layer = face_layer();
        layer["params"][key] = json!([[0.1, 0.2]]);
        check(&layer, false);
    }
}

// TC-UNIT-LIQ-001
#[test]
fn manual_grid_bounds_codec_and_encoded_size() {
    let schema = validator();
    let check = |layer: &Value, valid| {
        assert_eq!(schema.is_valid(layer), valid);
        assert_eq!(validate_layer(layer).is_ok(), valid);
    };
    check(&manual_layer(), true);
    for (key, value) in [
        ("grid_w", json!(0)),
        ("grid_h", json!(2049)),
        ("codec", json!("zstd")),
        ("data", json!("a/")),
    ] {
        let mut layer = manual_layer();
        layer["params"][key] = value;
        check(&layer, false);
    }
    let mut layer = manual_layer();
    layer["params"]["data"] = json!("A".repeat(1_398_102));
    check(&layer, true);
    layer["params"]["data"] = json!("A".repeat(1_398_103));
    check(&layer, false);
}
