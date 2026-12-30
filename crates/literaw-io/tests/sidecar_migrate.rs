//! T-P13-CHG2-02 — `migrate_v1_to_v2`, `migrate_v2_to_v3`, snapshots and proptests.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use insta::assert_json_snapshot;
use literaw_core::params::params_hash_all;
use literaw_io::sidecar::{
    MIGRATIONS, MigrateError, MigrateFn, SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION, SidecarDoc,
    SidecarError, VersionDisposition, backup_path, check_max_version, classify_version, load,
    migrate_to_current, migrate_to_version, migrate_v1_to_v2, migrate_v2_to_v3, migrate_with_chain,
    write_atomic,
};
use proptest::prelude::*;
use serde_json::{Map, Number, Value, json};

const V1_MINIMAL: &str = include_str!("fixtures/sidecars/v1/minimal.literaw.json");
const V1_FULL: &str = include_str!("fixtures/sidecars/v1/full.literaw.json");
const V1_FACE_INDEX: &str = include_str!("fixtures/sidecars/v1/face-index.literaw.json");
const V2_FULL: &str = include_str!("fixtures/sidecars/v2/full.literaw.json");
const V2_FACES: &str = include_str!("fixtures/sidecars/v2/faces.literaw.json");
const V3_MINIMAL: &str = include_str!("fixtures/sidecars/v3/minimal.literaw.json");
const PARAMS_SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
);

fn value(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn validator() -> jsonschema::Validator {
    let params = value(PARAMS_SCHEMA);
    let id = params["$id"].as_str().unwrap().to_owned();
    let registry = jsonschema::Registry::new()
        .add(id, params)
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .build(&value(SIDECAR_SCHEMA_JSON))
        .unwrap()
}

fn assert_valid_v3(v: &Value) {
    let errors: Vec<String> = validator().iter_errors(v).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

// TC-UNIT-SIDE-020: v1 -> v2 transforms face_index, task, classes, capability, snapshots, history,
// preserves unknown fields and params unchanged; v2 -> v3 adds heal, meta.context_id, rounds retouch.
#[test]
fn migrate_v1_face_index_to_v2_and_v3() {
    assert_eq!(MIGRATIONS.len(), 2);
    assert_eq!(MIGRATIONS[0].0, 1);
    assert_eq!(MIGRATIONS[1].0, 2);

    let v1 = value(V1_FACE_INDEX);
    let orig_params = v1["params"].clone();

    let v2 = migrate_v1_to_v2(v1.clone()).unwrap();
    assert_eq!(v2["schema_version"], 2);
    assert_eq!(v2["$schema"], "https://literaw.app/schema/sidecar/2.json");
    assert_eq!(v2["params"], orig_params);
    assert_eq!(v2["ext"], json!({ "plugin_x": 42 }));
    assert_eq!(v2["x_root_unknown"], "keep");
    assert_eq!(v2["meta"]["x_meta_keep"], true);

    // DEC-151: face_ref is sibling of ai, never inside ai.
    assert_eq!(
        v2["masks"][0]["face_ref"],
        json!({ "faceId": "legacy:0", "bboxNorm": null })
    );
    assert!(v2["masks"][0]["ai"].get("face_index").is_none());
    assert!(v2["masks"][0]["ai"].get("face_ref").is_none());
    assert_eq!(v2["masks"][0]["ai"]["task"], "face_parts");
    assert_eq!(
        v2["masks"][0]["ai"]["classes"],
        json!(["face_skin", "lips"])
    );
    assert_eq!(v2["masks"][0]["ai"]["capability"], "full");

    // Non-face AI mask gets capability without face_ref.
    assert!(v2["masks"][2].get("face_ref").is_none());
    assert_eq!(v2["masks"][2]["ai"]["task"], "sky");
    assert_eq!(v2["masks"][2]["ai"]["capability"], "full");

    // Retouch layer migrated as well.
    assert_eq!(
        v2["retouch"]["layers"][0]["face_ref"],
        json!({ "faceId": "legacy:1", "bboxNorm": null })
    );
    assert_eq!(v2["retouch"]["layers"][0]["ai"]["task"], "face_parts");
    assert_eq!(
        v2["retouch"]["layers"][0]["ai"]["classes"],
        json!(["face_skin"])
    );
    assert_eq!(v2["retouch"]["layers"][0]["ai"]["capability"], "full");

    // History: invalid entry (i=3) dropped, head 4 -> 3; valid entries rewritten.
    let entries = v2["history"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(v2["history"]["head"], 3);
    assert_eq!(
        entries[0]["patch"][0],
        json!({
            "op": "replace",
            "path": "/masks/0/face_ref",
            "value": { "faceId": "legacy:1", "bboxNorm": null },
            "old": { "faceId": "legacy:0", "bboxNorm": null }
        })
    );
    assert_eq!(entries[1]["patch"][0]["value"], "face_parts");
    assert_eq!(
        entries[1]["patch"][1]["value"],
        json!(["face_skin", "lips"])
    );
    assert_eq!(entries[1]["patch"][1]["old"], json!(["face_skin"]));

    // Snapshot state migrated.
    assert_eq!(
        v2["snapshots"][0]["state"]["masks"][0]["face_ref"],
        json!({ "faceId": "legacy:0", "bboxNorm": null })
    );
    assert_eq!(
        v2["snapshots"][0]["state"]["retouch"]["layers"][0]["face_ref"],
        json!({ "faceId": "legacy:1", "bboxNorm": null })
    );

    // v2 -> v3
    let v3 = migrate_v2_to_v3(v2).unwrap();
    assert_eq!(v3["schema_version"], SIDECAR_SCHEMA_VERSION);
    assert_eq!(v3["$schema"], "https://literaw.app/schema/sidecar/3.json");
    assert_eq!(v3["heal"], json!({ "ops": [] }));
    assert!(v3["meta"]["context_id"].is_null());
    assert_eq!(v3["retouch"]["layers"][0]["params"]["smooth"], 45);
    assert_eq!(v3["retouch"]["layers"][0]["params"]["tex_keep"], 65);
    assert_eq!(v3["retouch"]["layers"][0]["params"]["amount"], 33);
    assert_eq!(v3["retouch"]["layers"][0]["params"]["dnb"], 20);
    // Angle/coordinate field preserved as float (REQ-P13-37).
    assert_eq!(v3["retouch"]["layers"][0]["params"]["angle"], 12.5);
    assert_eq!(
        v3["snapshots"][0]["state"]["retouch"]["layers"][0]["params"]["smooth"],
        30
    );
    assert_eq!(v3["history"]["entries"][2]["patch"][0]["value"], 45);
    assert_eq!(v3["history"]["entries"][2]["patch"][0]["old"], 20);

    assert_valid_v3(&v3);
    let doc = SidecarDoc::from_value(v3.clone()).unwrap();
    assert_valid_v3(&doc.to_value().unwrap());
    assert_json_snapshot!("v1_face_index_to_v3", v3);
}

// TC-UNIT-SIDE-002 / TC-UNIT-SIDE-020: full chain snapshots on v1/v2 fixtures + v3 schema validation.
#[test]
fn migrate_all_fixtures_match_snapshots_and_validate() {
    for (name, raw, expected_from) in [
        ("v1_minimal_to_v3", V1_MINIMAL, Some(1)),
        ("v1_full_to_v3", V1_FULL, Some(1)),
        ("v2_full_to_v3", V2_FULL, Some(2)),
        ("v2_faces_to_v3", V2_FACES, Some(2)),
    ] {
        let (migrated, from) = migrate_to_current(value(raw)).unwrap();
        assert_eq!(from, expected_from, "{name}");
        assert_valid_v3(&migrated);
        let doc = SidecarDoc::from_value(migrated.clone()).unwrap();
        let saved = doc.to_value().unwrap();
        assert_valid_v3(&saved);
        let again = SidecarDoc::from_value(saved.clone()).unwrap();
        assert_eq!(again.to_value().unwrap(), saved, "{name}");
        assert_json_snapshot!(name, migrated);
    }

    // Current version is a no-op returning migrated_from = None.
    let v3 = value(V3_MINIMAL);
    let (same, from) = migrate_to_current(v3.clone()).unwrap();
    assert_eq!(from, None);
    assert_eq!(same, v3);
}

// TC-UNIT-SIDE-020: v1 -> v2 rejects invalid face_index or face_index on non-face AI tasks,
// and omits $schema update when $schema is absent.
#[test]
fn migrate_edge_cases() {
    let mut bad_idx = value(V1_FACE_INDEX);
    bad_idx["masks"][0]["ai"]["face_index"] = json!(-1);
    let err = migrate_v1_to_v2(bad_idx).unwrap_err();
    assert_eq!(err.from, 1);
    assert_eq!(err.path, "/masks/0/ai/face_index");

    let mut sky_with_face = value(V1_FACE_INDEX);
    sky_with_face["masks"][2]["ai"]["face_index"] = json!(0);
    assert!(migrate_v1_to_v2(sky_with_face).is_err());

    let mut missing_face_idx = value(V1_FACE_INDEX);
    missing_face_idx["masks"][0]["ai"]
        .as_object_mut()
        .unwrap()
        .remove("face_index");
    assert!(migrate_v1_to_v2(missing_face_idx).is_err());

    // Without $schema, migration does not fabricate one.
    let mut no_schema = value(V1_MINIMAL);
    no_schema.as_object_mut().unwrap().remove("$schema");
    let (migrated, _) = migrate_to_current(no_schema).unwrap();
    assert!(migrated.get("$schema").is_none());
    assert_eq!(migrated["schema_version"], 3);

    // Non-object history is dropped instead of failing the file (migrations.md §2).
    let mut bad_history = value(V1_MINIMAL);
    bad_history["history"] = json!("corrupt");
    let v2 = migrate_v1_to_v2(bad_history).unwrap();
    assert!(v2.get("history").is_none());
}

// TC-UNIT-SIDE-024: meta.rating = -1 migrates to rating = 0 + flag = reject.
#[test]
fn migrate_rating_minus_one_to_reject() {
    // Contradictory flag = pick is replaced by reject.
    let v1 = value(V1_FACE_INDEX);
    let v2 = migrate_v1_to_v2(v1).unwrap();
    assert_eq!(v2["meta"]["rating"], 0);
    assert_eq!(v2["meta"]["flag"], "reject");

    // Absent flag gets set to reject.
    let mut no_flag = value(V1_MINIMAL);
    no_flag["meta"] = json!({ "rating": -1 });
    let v2 = migrate_v1_to_v2(no_flag).unwrap();
    assert_eq!(v2["meta"]["rating"], 0);
    assert_eq!(v2["meta"]["flag"], "reject");

    // Valid ratings 0..=5 are untouched.
    let mut valid = value(V1_MINIMAL);
    valid["meta"] = json!({ "rating": 3, "flag": "pick" });
    let v2 = migrate_v1_to_v2(valid).unwrap();
    assert_eq!(v2["meta"]["rating"], 3);
    assert_eq!(v2["meta"]["flag"], "pick");

    // v3 schema rejects rating = -1.
    let mut bad_v3 = value(V3_MINIMAL);
    bad_v3["meta"] = json!({ "rating": -1 });
    assert!(!validator().is_valid(&bad_v3));
}

// TC-UNIT-SIDE-023: older app opening newer v2/v3/v4 sidecar gets Newer error (readonly).
#[test]
fn older_app_rejects_newer_sidecar_version() {
    let v2 = value(V2_FULL);
    let v3 = value(V3_MINIMAL);

    assert!(matches!(
        check_max_version(&v2, 1),
        Err(SidecarError::Newer(2))
    ));
    assert!(matches!(
        check_max_version(&v3, 1),
        Err(SidecarError::Newer(3))
    ));
    assert!(matches!(
        check_max_version(&v3, 2),
        Err(SidecarError::Newer(3))
    ));
    assert_eq!(check_max_version(&v2, 2).unwrap(), 2);

    assert!(migrate_to_version(v2, 1).is_err());
    assert!(migrate_to_version(v3, 2).is_err());

    let mut v4 = value(V3_MINIMAL);
    v4["schema_version"] = json!(SIDECAR_SCHEMA_VERSION + 1);
    assert!(matches!(
        SidecarDoc::from_value(v4.clone()),
        Err(SidecarError::Newer(4))
    ));
    assert!(migrate_to_current(v4).is_err());
}

fn arb_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<i64>().prop_map(|n| Value::Number(n.into())),
        any::<f64>()
            .prop_filter("finite", |f| f.is_finite())
            .prop_filter_map("json number", |f| Number::from_f64(f).map(Value::Number)),
        prop_oneof![
            Just("face_parsing".to_owned()),
            Just("face_parts".to_owned()),
            Just("skin".to_owned()),
            Just("sky".to_owned()),
            Just("/masks/0/ai/face_index".to_owned()),
            Just("/retouch/layers/0/params/smooth".to_owned()),
            ".{0,24}",
        ]
        .prop_map(Value::String),
    ];
    let key = prop_oneof![
        Just("schema_version".to_owned()),
        Just("$schema".to_owned()),
        Just("meta".to_owned()),
        Just("rating".to_owned()),
        Just("flag".to_owned()),
        Just("context_id".to_owned()),
        Just("masks".to_owned()),
        Just("retouch".to_owned()),
        Just("layers".to_owned()),
        Just("params".to_owned()),
        Just("heal".to_owned()),
        Just("ai".to_owned()),
        Just("task".to_owned()),
        Just("classes".to_owned()),
        Just("face_index".to_owned()),
        Just("face_ref".to_owned()),
        Just("capability".to_owned()),
        Just("history".to_owned()),
        Just("head".to_owned()),
        Just("entries".to_owned()),
        Just("patch".to_owned()),
        Just("op".to_owned()),
        Just("path".to_owned()),
        Just("value".to_owned()),
        Just("old".to_owned()),
        Just("snapshots".to_owned()),
        Just("state".to_owned()),
        Just("smooth".to_owned()),
        Just("opacity".to_owned()),
        "[a-z_]{1,8}",
    ];
    leaf.prop_recursive(5, 64, 6, move |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::Array),
            prop::collection::vec((key.clone(), inner), 0..6)
                .prop_map(|pairs| Value::Object(Map::from_iter(pairs))),
        ]
    })
}

// TC-UNIT-SIDE-016: migrations never panic on arbitrary JSON values.
proptest! {
    #[test]
    fn migrations_never_panic(v in arb_json()) {
        if let Ok(v2) = migrate_v1_to_v2(v.clone()) {
            prop_assert_eq!(v2["schema_version"].clone(), json!(2));
        }
        if let Ok(v3) = migrate_v2_to_v3(v.clone()) {
            prop_assert_eq!(v3["schema_version"].clone(), json!(3));
        }
        let _ = migrate_to_current(v);
    }
}

const HEAL_SCHEMA: &str =
    include_str!("../../../specs/features/SPEC-M06-heal-clone-remove/contracts/heal.schema.json");

fn heal_ops(n: usize) -> Value {
    let ops: Vec<Value> = (0..n)
        .map(|i| {
            json!({
                "id": format!("{i:026}"), "mode": "heal",
                "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
                "feather": 50, "opacity": 1.0, "enabled": true,
                "source": { "offset": [0.1, 0.0], "picked": "auto" }
            })
        })
        .collect();
    json!({ "ops": ops })
}

fn v3_with_layer(layer: &Value) -> Value {
    let mut doc = value(V3_MINIMAL);
    doc["retouch"] = json!({ "layers": [layer] });
    doc
}

// TC-UNIT-SIDE-025: heal holds at most 1000 ops matching SPEC-M06 and survives save/load.
#[test]
fn heal_section_holds_up_to_1000_ops() {
    let mut doc = value(V3_MINIMAL);
    doc["heal"] = heal_ops(1000);
    let heal = jsonschema::validator_for(&value(HEAL_SCHEMA)).unwrap();
    // CHG-0087: heal.schema.json describes one op; the sidecar schema below checks the envelope and its 1000-op limit.
    for op in doc["heal"]["ops"].as_array().unwrap() {
        assert!(heal.is_valid(op));
    }
    assert_valid_v3(&doc);
    let saved = SidecarDoc::from_value(doc.clone())
        .unwrap()
        .to_value()
        .unwrap();
    assert_eq!(saved["heal"], doc["heal"]);

    doc["heal"] = heal_ops(1001);
    assert!(!validator().is_valid(&doc));
}

// TC-UNIT-SIDE-025: retouch layer types are the DEC-074/117 set and params are integers.
#[test]
fn retouch_layers_are_enumerated_with_integer_params() {
    for kind in [
        "blemish",
        "wrinkle",
        "dark_circle",
        "skin_redness",
        "skin_even",
        "skin_smooth",
        "dnb_manual",
        "skin_tone",
        "eye_enhance",
        "teeth_whiten",
        "lip_color",
        "liquify_face",
        "liquify_body",
        "liquify_manual",
    ] {
        assert_valid_v3(&v3_with_layer(&json!({ "id": "r1", "type": kind })));
    }
    assert_valid_v3(&v3_with_layer(&json!({
        "id": "r1", "type": "skin_smooth",
        "params": { "amount": 45, "fs_radius": 1.25, "mode": "freqsep" }
    })));

    for bad in [
        json!({ "id": "r1", "type": "heal" }),
        json!({ "id": "r1", "type": "skin_smooth", "params": { "amount": 45.5 } }),
        json!({ "id": "r1", "type": "skin_smooth", "params": { "amount": 101 } }),
    ] {
        assert!(!validator().is_valid(&v3_with_layer(&bad)), "{bad}");
        let mut snap = value(V3_MINIMAL);
        snap["snapshots"] = json!([{
            "id": "s1", "name": "a", "created": "2026-01-01T00:00:00Z",
            "state": { "retouch": { "layers": [bad] } }
        }]);
        assert!(!validator().is_valid(&snap));
    }
}

// TC-UNIT-SIDE-025: migration keeps signed sliders (R04/R05) and liquify grid sizes.
#[test]
fn migrate_keeps_signed_params_and_grid_size() {
    let mut v2 = v3_with_layer(&json!({
        "id": "r1", "type": "lip_color",
        "params": { "hue": -30.4, "saturation": -0.5, "gloss": -250.0, "grid_w": 512.0 }
    }));
    v2["schema_version"] = json!(2);
    let v3 = migrate_v2_to_v3(v2).unwrap();
    assert_eq!(
        v3["retouch"]["layers"][0]["params"],
        json!({ "hue": -30, "saturation": -50, "gloss": -100, "grid_w": 512.0 })
    );
}

// TC-UNIT-SIDE-025: meta.context_id never touches params_hash or history; unknown ids are kept.
#[test]
fn context_id_does_not_affect_params_hash_or_history() {
    let mut doc = SidecarDoc::from_value(value(V3_MINIMAL)).unwrap();
    let hash = params_hash_all(&doc.params);
    let before = doc.to_value().unwrap();

    doc.meta.context_id = Some("removed_profile".to_owned());
    let saved = doc.to_value().unwrap();

    assert_eq!(params_hash_all(&doc.params), hash);
    assert_eq!(saved.get("history"), before.get("history"));
    let loaded = SidecarDoc::from_value(saved).unwrap();
    assert_eq!(loaded.meta.context_id.as_deref(), Some("removed_profile"));
}

// TC-UNIT-SIDE-002: migration framework runs a custom v1->v2 chain, preserves unknown fields,
// and reports missing or failing steps without panicking.
#[test]
fn migrate_framework_runs_fake_v1_to_v2_chain() {
    fn fake_v1_to_v2(mut doc: Value) -> Result<Value, MigrateError> {
        let obj = doc.as_object_mut().ok_or_else(|| MigrateError {
            from: 1,
            path: String::new(),
            reason: "root must be object".into(),
        })?;
        obj.insert("schema_version".into(), json!(2));
        obj.insert("migrated_marker".into(), json!("v1_to_v2"));
        Ok(doc)
    }

    let chain: &[(u32, MigrateFn)] = &[(1, fake_v1_to_v2)];
    let input = json!({
        "schema_version": 1,
        "unknown_field": { "keep": true }
    });

    let (out, from) = migrate_with_chain(input, 2, chain).unwrap();
    assert_eq!(from, Some(1));
    assert_eq!(out["schema_version"], 2);
    assert_eq!(out["migrated_marker"], "v1_to_v2");
    assert_eq!(out["unknown_field"], json!({ "keep": true }));

    // Already at target version is a no-op.
    let (same, from) = migrate_with_chain(out.clone(), 2, chain).unwrap();
    assert_eq!(from, None);
    assert_eq!(same, out);

    // Missing step (v2 -> v3 not in chain) returns MigrateError.
    let missing = migrate_with_chain(out, 3, chain).unwrap_err();
    assert_eq!(missing.from, 2);
    assert_eq!(missing.path, "/schema_version");
}

// TC-UNIT-SIDE-002: loading a v1 sidecar migrates in memory without touching disk;
// first edit + atomic write upgrades on disk and preserves original v1 bytes in `.bak`.
#[test]
fn migrate_on_disk_untouched_until_first_write_with_bak() {
    let dir = std::env::temp_dir().join(format!("literaw-mig-002-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("IMG_0001.RAF.literaw.json");
    let orig_bytes = V1_FULL.as_bytes();
    std::fs::write(&path, orig_bytes).unwrap();
    let orig_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();

    let mut loaded = load(&path, "b3:9f2c4e1a0b7d6c5e8f9a1b2c3d4e5f60", 52_428_800)
        .unwrap()
        .unwrap();
    assert_eq!(loaded.migrated_from, Some(1));
    assert_eq!(loaded.doc.schema_version_on_disk, 1);

    // Disk file is untouched after load.
    assert_eq!(std::fs::read(&path).unwrap(), orig_bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        orig_mtime
    );
    assert!(!backup_path(&path).exists());

    // First edit + write_atomic(..., make_bak = true) upgrades to v3 and writes byte-identical .bak.
    loaded.doc.params.tone.shadows = 35;
    let new_bytes = serde_json::to_vec_pretty(&loaded.doc.to_value().unwrap()).unwrap();
    let report = write_atomic(&path, &new_bytes, true).unwrap();
    assert!(report.wrote);
    assert!(report.made_bak);
    assert_eq!(std::fs::read(backup_path(&path)).unwrap(), orig_bytes);

    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["schema_version"], SIDECAR_SCHEMA_VERSION);
    assert_eq!(saved["params"]["tone"]["shadows"], 35);

    let _ = std::fs::remove_dir_all(&dir);
}

// TC-UNIT-SIDE-003: sidecar with schema_version 99 is classified ReadOnlyNewer,
// load returns SidecarError::Newer(99), and the file on disk is never modified.
#[test]
fn newer_schema_version_99_is_readonly_and_untouched() {
    let dir = std::env::temp_dir().join(format!("literaw-mig-003-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("IMG_0099.RAF.literaw.json");
    let raw = json!({
        "schema_version": 99,
        "source": {
            "filename": "IMG_0099.RAF",
            "size": 1000,
            "fast_hash": "b3:00000000000000000000000000000000",
            "kind": "raw"
        },
        "params": { "tone": { "shadows": 10 } }
    });
    let orig_bytes = serde_json::to_vec_pretty(&raw).unwrap();
    std::fs::write(&path, &orig_bytes).unwrap();
    let orig_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();

    assert_eq!(
        classify_version(&raw, SIDECAR_SCHEMA_VERSION).unwrap(),
        VersionDisposition::ReadOnlyNewer { version: 99 }
    );
    assert_eq!(
        classify_version(
            &json!({ "schema_version": SIDECAR_SCHEMA_VERSION }),
            SIDECAR_SCHEMA_VERSION
        )
        .unwrap(),
        VersionDisposition::Current
    );
    assert_eq!(
        classify_version(&json!({ "schema_version": 1 }), SIDECAR_SCHEMA_VERSION).unwrap(),
        VersionDisposition::NeedsMigration { from: 1 }
    );

    assert!(matches!(
        check_max_version(&raw, SIDECAR_SCHEMA_VERSION),
        Err(SidecarError::Newer(99))
    ));
    assert!(matches!(
        load(&path, "b3:00000000000000000000000000000000", 1000),
        Err(SidecarError::Newer(99))
    ));

    // File on disk is untouched and no .bak was created.
    assert_eq!(std::fs::read(&path).unwrap(), orig_bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        orig_mtime
    );
    assert!(!backup_path(&path).exists());

    let _ = std::fs::remove_dir_all(&dir);
}

// TC-UNIT-SKIN-071: legacy R03 layers without face binding or params survive migration and save.
#[test]
fn legacy_r03_layers_round_trip_through_migration() {
    let layers = json!([
        { "id": "r1", "type": "skin_even" },
        { "id": "r2", "type": "skin_redness", "params": { "amount": 20 } },
        { "id": "r3", "type": "skin_tone", "params": { "preset": "cream", "amount": 40 }, "x_keep": 1 }
    ]);
    let mut v2 = value(V3_MINIMAL);
    v2["schema_version"] = json!(2);
    v2["retouch"] = json!({ "layers": layers });
    let v3 = migrate_v2_to_v3(v2).unwrap();
    assert_eq!(v3["retouch"]["layers"], layers);
    assert_valid_v3(&v3);
    let saved = SidecarDoc::from_value(v3).unwrap().to_value().unwrap();
    assert_eq!(saved["retouch"]["layers"], layers);
}
