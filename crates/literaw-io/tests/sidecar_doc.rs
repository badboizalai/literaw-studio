//! T-P13-01 — `SidecarDoc` types, schema and v3 fixtures.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use literaw_io::sidecar::{
    AiTask, SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION, SidecarDoc, SidecarError, ai_owner,
};
use serde_json::{Value, json};

const V3_MINIMAL: &str = include_str!("fixtures/sidecars/v3/minimal.literaw.json");
const V3_FULL: &str = include_str!("fixtures/sidecars/v3/full.literaw.json");
const V1_FULL: &str = include_str!("fixtures/sidecars/v1/full.literaw.json");
const PARAMS_SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
);

fn value(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn validator(root: &Value) -> jsonschema::Validator {
    let params = value(PARAMS_SCHEMA);
    let id = params["$id"].as_str().unwrap().to_owned();
    let registry = jsonschema::Registry::new()
        .add(id, params)
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .build(root)
        .unwrap()
}

fn assert_valid(v: &Value) {
    let errors: Vec<String> = validator(&value(SIDECAR_SCHEMA_JSON))
        .iter_errors(v)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

fn assert_no_absolute_path(v: &Value) {
    match v {
        // History patch `path`s are JSON Pointers, not filesystem paths.
        Value::Object(m) => m
            .iter()
            .filter(|(k, _)| *k != "path")
            .for_each(|(_, v)| assert_no_absolute_path(v)),
        Value::Array(a) => a.iter().for_each(assert_no_absolute_path),
        Value::String(s) => assert!(
            !s.starts_with('/')
                && !s.contains('\\')
                && s.get(1..3) != Some(":/")
                && !s.contains("/home/"),
            "absolute path: {s}"
        ),
        _ => {}
    }
}

// TC-UNIT-SIDE-007: fixtures validate, round-trip and contain no absolute path.
#[test]
fn v3_fixtures_validate_and_round_trip() {
    for text in [V3_MINIMAL, V3_FULL] {
        assert_valid(&value(text));
        let doc = SidecarDoc::from_value(value(text)).unwrap();
        let saved = doc.to_value().unwrap();
        assert_valid(&saved);
        assert_no_absolute_path(&saved);
        let again = SidecarDoc::from_value(saved.clone()).unwrap();
        assert_eq!(again.source, doc.source);
        assert_eq!(again.meta, doc.meta);
        assert_eq!(again.params, doc.params);
        assert_eq!(again.history, doc.history);
        assert_eq!(again.snapshots, doc.snapshots);
        assert_eq!(again.to_value().unwrap(), saved);
    }
}

// TC-UNIT-SIDE-007: masks/retouch/heal live at the root, params stays sparse.
#[test]
fn sections_are_stored_at_root() {
    let doc = SidecarDoc::from_value(value(V3_FULL)).unwrap();
    assert_eq!(doc.params.masks.len(), 2);
    assert_eq!(doc.params.heal.ops.len(), 1);
    let saved = doc.to_value().unwrap();
    for key in ["masks", "retouch", "heal"] {
        assert!(saved.get(key).is_some(), "{key}");
        assert!(saved["params"].get(key).is_none(), "params.{key}");
    }
    assert!(saved["params"].get("demosaic").is_none());

    let minimal = SidecarDoc::from_value(value(V3_MINIMAL))
        .unwrap()
        .to_value()
        .unwrap();
    for key in [
        "meta",
        "params",
        "masks",
        "retouch",
        "heal",
        "history",
        "snapshots",
    ] {
        assert!(minimal.get(key).is_none(), "{key}");
    }
}

// TC-UNIT-SIDE-007: unknown fields survive a save; cleared known fields do not come back.
#[test]
fn unknown_fields_kept_and_cleared_fields_removed() {
    let mut input = value(V3_FULL);
    let places = [
        "",
        "/app",
        "/source",
        "/source/camera",
        "/meta",
        "/history",
        "/history/entries/0",
        "/snapshots/0",
        "/snapshots/0/state",
        "/masks/0/ai",
    ];
    for p in places {
        input.pointer_mut(p).unwrap()["x_new"] = json!(1);
    }
    let mut doc = SidecarDoc::from_value(input).unwrap();
    doc.meta.flag = None;
    doc.meta.context_id = None;
    let saved = doc.to_value().unwrap();
    for p in places {
        assert_eq!(saved.pointer(p).unwrap()["x_new"], 1, "{p}");
    }
    assert!(saved["meta"].get("flag").is_none());
    assert!(saved["meta"].get("context_id").is_none());
    assert_eq!(saved["ext"], value(V3_FULL)["ext"]);
}

#[test]
fn rejects_other_versions_and_paths() {
    assert!(matches!(
        SidecarDoc::from_value(value(V1_FULL)),
        Err(SidecarError::Corrupt(_))
    ));
    let mut newer = value(V3_MINIMAL);
    newer["schema_version"] = json!(SIDECAR_SCHEMA_VERSION + 1);
    assert!(matches!(
        SidecarDoc::from_value(newer),
        Err(SidecarError::Newer(4))
    ));
    for bad in ["/home/a/x.RAF", "C:\\x.RAF", ""] {
        let mut v = value(V3_MINIMAL);
        v["source"]["filename"] = json!(bad);
        assert!(SidecarDoc::from_value(v).is_err(), "{bad}");
    }
}

// REQ-P13-28 / DEC-151: face_ref sits next to `ai`, never inside it.
#[test]
fn face_ref_placement() {
    let doc = SidecarDoc::from_value(value(V3_FULL)).unwrap();
    let (face_ref, ai) = ai_owner(&doc.params.masks[0]).unwrap();
    assert_eq!(face_ref.unwrap().face_id, "9f2c4e1a0b7d6c5e");
    assert_eq!(ai.unwrap().task, AiTask::FaceParts);

    let full = value(V3_FULL);
    let mut inside = full.clone();
    inside["masks"][0]["ai"]["face_ref"] = full["masks"][0]["face_ref"].clone();
    let mut missing = full.clone();
    missing["masks"][0]
        .as_object_mut()
        .unwrap()
        .remove("face_ref");
    let mut on_sky = full.clone();
    on_sky["masks"][0]["ai"]["task"] = json!("sky");
    let mut on_layer = full.clone();
    on_layer["retouch"]["layers"][0]["ai"] = full["masks"][0]["ai"].clone();
    for (name, bad) in [
        ("inside ai", inside),
        ("missing", missing),
        ("sky", on_sky),
        ("retouch layer", on_layer),
    ] {
        assert!(SidecarDoc::from_value(bad).is_err(), "{name}");
    }

    let schema = value(SIDECAR_SCHEMA_JSON);
    let owner = json!({ "$ref": "#/$defs/ai_owner", "$defs": schema["$defs"] });
    assert!(validator(&owner).is_valid(&full["masks"][0]));
}

// TC-UNIT-SIDE-022: full sidecar.schema.json enforces ai_owner/face_ref rules on masks, retouch and snapshots.
#[test]
fn v3_schema_enforces_ai_owner_and_face_ref_rules() {
    let schema = validator(&value(SIDECAR_SCHEMA_JSON));
    let full = value(V3_FULL);
    assert!(schema.is_valid(&full));

    // Valid: person/subject/sky without face_ref + maskset_hash.
    for task in ["person", "subject", "sky"] {
        let mut ok = full.clone();
        ok["masks"][0] = json!({
            "id": "m1",
            "type": "ai",
            "ai": {
                "task": task,
                "classes": [task],
                "model": "seg-approved@1.0.0",
                "capability": "lite",
                "maskset_hash": "blake3:deadbeef"
            }
        });
        assert!(schema.is_valid(&ok), "expected valid for task={task}");
    }

    // Valid: legacy:k with bboxNorm: null (from migrate_v1_to_v2).
    let mut legacy_ok = full.clone();
    legacy_ok["masks"][0]["face_ref"] = json!({ "faceId": "legacy:0", "bboxNorm": null });
    assert!(schema.is_valid(&legacy_ok));

    // Invalid cases that full sidecar.schema.json must reject:
    let mut missing_face_ref = full.clone();
    missing_face_ref["masks"][0]
        .as_object_mut()
        .unwrap()
        .remove("face_ref");

    let mut face_ref_on_sky = full.clone();
    face_ref_on_sky["masks"][0]["ai"]["task"] = json!("sky");

    let mut face_ref_inside_ai = full.clone();
    face_ref_inside_ai["masks"][0]["ai"]["face_ref"] = full["masks"][0]["face_ref"].clone();

    let mut legacy_task = full.clone();
    legacy_task["masks"][0]["ai"]["task"] = json!("face_parsing");

    let mut retouch_missing_face_ref = full.clone();
    retouch_missing_face_ref["retouch"]["layers"][0]["ai"] = full["masks"][0]["ai"].clone();

    let mut snap_missing_face_ref = full.clone();
    snap_missing_face_ref["snapshots"][0]["state"]["masks"] =
        json!([missing_face_ref["masks"][0].clone()]);

    let mut hex_with_null_bbox = full.clone();
    hex_with_null_bbox["masks"][0]["face_ref"]["bboxNorm"] = Value::Null;

    let mut legacy_with_bbox = full.clone();
    legacy_with_bbox["masks"][0]["face_ref"]["faceId"] = json!("legacy:0");

    for (name, bad) in [
        ("missing face_ref on face_parts mask", missing_face_ref),
        ("face_ref on sky mask", face_ref_on_sky),
        ("face_ref inside ai", face_ref_inside_ai),
        ("removed task face_parsing", legacy_task),
        ("retouch layer missing face_ref", retouch_missing_face_ref),
        ("snapshot mask missing face_ref", snap_missing_face_ref),
        ("hex faceId with null bboxNorm", hex_with_null_bbox),
        ("legacy faceId with non-null bboxNorm", legacy_with_bbox),
    ] {
        assert!(
            !schema.is_valid(&bad),
            "sidecar.schema.json must reject: {name}"
        );
    }
}

// TC-UNIT-SIDE-022: v3 round-trip with face_ref, maskset_hash, sparse params.ai, heal and meta.context_id.
#[test]
fn v3_ai_params_sparse_and_maskset_round_trip() {
    let mut input = value(V3_FULL);
    input["params"]["ai"] = json!({
        "face": { "group_mode": true, "max_landmark_faces": 16 },
        "parsing": { "capability": "lite" }
    });
    input["snapshots"][0]["state"]["heal"] = json!({ "ops": [{ "id": "h1", "type": "spot" }] });

    assert_valid(&input);
    let doc = SidecarDoc::from_value(input).unwrap();
    let saved = doc.to_value().unwrap();
    assert_valid(&saved);

    assert_eq!(
        saved["$schema"],
        "https://literaw.app/schema/sidecar/3.json"
    );
    assert_eq!(saved["schema_version"], SIDECAR_SCHEMA_VERSION);
    assert_eq!(saved["meta"]["context_id"], "ctx_studio");
    assert_eq!(saved["params"]["ai"]["face"]["group_mode"], true);
    assert!(
        saved["params"]["ai"]["face"]
            .get("max_landmark_faces")
            .is_none()
    );
    assert_eq!(saved["params"]["ai"]["parsing"]["capability"], "lite");
    assert_eq!(saved["masks"][0]["ai"]["maskset_hash"], "blake3:0a1b2c3d");
    assert_eq!(saved["masks"][0]["face_ref"]["faceId"], "9f2c4e1a0b7d6c5e");
    assert!(saved["masks"][0]["ai"].get("face_index").is_none());
    assert_eq!(
        saved["snapshots"][0]["state"]["heal"],
        json!({ "ops": [{ "id": "h1", "type": "spot" }] })
    );

    let again = SidecarDoc::from_value(saved.clone()).unwrap();
    assert_eq!(again.to_value().unwrap(), saved);
}

// TC-UNIT-SIDE-015: meta.rating domain is 0..=5; -1 and 6 are rejected by schema & parser;
// rejection is represented solely by flag = "reject".
#[test]
fn meta_rating_domain_zero_to_five_and_flag_reject() {
    let schema = validator(&value(SIDECAR_SCHEMA_JSON));

    for rating in 0..=5u8 {
        let mut doc = value(V3_MINIMAL);
        doc["meta"] = json!({ "rating": rating, "flag": "reject" });
        assert!(schema.is_valid(&doc), "rating {rating} should be valid");
        let parsed = SidecarDoc::from_value(doc).unwrap();
        assert_eq!(parsed.meta.rating, Some(rating));
        let saved = parsed.to_value().unwrap();
        assert_eq!(saved["meta"]["rating"], json!(rating));
        assert_eq!(saved["meta"]["flag"], json!("reject"));
    }

    for invalid in [-1i64, 6i64] {
        let mut doc = value(V3_MINIMAL);
        doc["meta"] = json!({ "rating": invalid });
        assert!(!schema.is_valid(&doc), "rating {invalid} must be rejected");
        assert!(SidecarDoc::from_value(doc).is_err());
    }
}
