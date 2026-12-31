#![allow(clippy::expect_used)]

use literaw_core::params::params_schema;
use literaw_preset::{
    PresetClass, PresetFile, PresetGroup, WbOverlay, preset_schema_json, rule_of,
};
use serde_json::{Value, json};

fn schema() -> Value {
    serde_json::from_str(&preset_schema_json()).expect("schema json")
}

fn full_preset() -> Value {
    let mut v = schema()["examples"][0].clone();
    let extra = json!({
        "description": { "vi": "Kem ấm", "en": "Warm cream" },
        "retouch_recipe": { "level": 2, "skin_tone": "cream", "skin_tone_amount": 40 },
        "assets": { "lut": { "file": "luts/a.cube", "sha256": "0".repeat(64),
                             "input_space": "display_srgb", "license": "CC0-1.0" } },
        "thumbnail": "thumbs/a.jpg",
        "future_field": { "nested": [1, 2] }
    });
    v.as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    v
}

// TC-UNIT-PRESET-001: round-trip is equal, unknown root fields are kept, output validates.
#[test]
fn preset_round_trip_keeps_everything() {
    let validator = jsonschema::draft202012::new(&schema()).expect("compile schema");
    for input in [schema()["examples"][0].clone(), full_preset()] {
        let first: PresetFile = serde_json::from_value(input.clone()).expect("parse");
        let written = serde_json::to_value(&first).expect("serialize");
        let errors: Vec<String> = validator
            .iter_errors(&written)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
        let second: PresetFile = serde_json::from_value(written.clone()).expect("reparse");
        assert_eq!(first, second);
        assert_eq!(written["params"], input["params"]);
        assert_eq!(written.get("future_field"), input.get("future_field"));
    }
    let parsed: PresetFile = serde_json::from_value(full_preset()).expect("parse");
    assert_eq!(parsed.extra.keys().collect::<Vec<_>>(), ["future_field"]);
}

// TC-UNIT-PRESET-001: WB overlay is read in both forms.
#[test]
fn wb_overlay_forms() {
    let relative = json!({"relative": {"temp_mired_delta": -24.0, "tint_delta": 5}});
    let absolute = json!({"temp_k": 60000});
    for input in [&relative, &absolute] {
        let wb: WbOverlay = serde_json::from_value(input.clone()).expect("parse");
        assert_eq!(&serde_json::to_value(wb).expect("serialize"), input);
    }
    assert!(serde_json::from_value::<WbOverlay>(json!({"tmep_k": 5000})).is_err());
}

#[test]
fn schema_matches_committed_contract_and_rejects_bad_files() {
    let committed =
        include_str!("../../../specs/features/SPEC-L01-preset-engine/contracts/preset.schema.json");
    assert_eq!(
        preset_schema_json(),
        committed,
        "contracts/preset.schema.json is out of date; run gen-contracts"
    );
    jsonschema::draft202012::meta::validate(&schema()).expect("valid Draft 2020-12 schema");

    let validator = jsonschema::draft202012::new(&schema()).expect("compile schema");
    for (pointer, bad) in [
        ("/id", json!("Bad Id")),
        ("/version", json!("1.0")),
        ("/schema_version", json!(2)),
        ("/amount_default", json!(101)),
        ("/params_schema_version", json!(1)),
        ("/params", json!([])),
        ("/groups", json!([])),
        ("/skin_protect", Value::Null),
        ("/assets/lut/sha256", json!("abc")),
        ("/name", json!({"vi": "a", "zh": "b"})),
    ] {
        let mut file = full_preset();
        *file.pointer_mut(pointer).expect("pointer") = bad;
        assert!(!validator.is_valid(&file), "{pointer} must be rejected");
    }
}

fn leaves(root: &Value, node: &Value, path: &str, out: &mut Vec<String>) {
    let target = node["$ref"]
        .as_str()
        .and_then(|r| root.pointer(r.trim_start_matches('#')))
        .unwrap_or(node);
    match target["properties"].as_object() {
        Some(props) => {
            for (key, child) in props {
                leaves(root, child, &format!("{path}/{key}"), out);
            }
        }
        None => out.push(path.to_owned()),
    }
}

const NEVER: [&str; 21] = [
    "/effects/grain/seed",
    "/geometry/crop/x",
    "/geometry/crop/y",
    "/geometry/crop/w",
    "/geometry/crop/h",
    "/geometry/crop/angle",
    "/geometry/rotate",
    "/geometry/flip_h",
    "/geometry/perspective/v",
    "/geometry/perspective/h",
    "/geometry/perspective/rotate",
    "/geometry/perspective/scale",
    "/lens/profile_id",
    "/demosaic/method",
    "/tone/method",
    "/exposure/hl_reconstruct",
    "/ai/face/group_mode",
    "/ai/parsing/capability",
    "/masks",
    "/retouch/layers",
    "/heal/ops",
];

// TC-UNIT-PRESET-021: every params leaf has one class; yes/opt_in leaves have one group.
#[test]
fn every_params_leaf_is_classified() {
    let root = params_schema();
    let mut all = Vec::new();
    leaves(&root, &root, "", &mut all);
    assert!(all.len() >= 90, "got {}", all.len());

    for path in &all {
        let (class, group) = rule_of(path).unwrap_or_else(|| panic!("unclassified leaf {path}"));
        let never = NEVER.contains(&path.as_str()) || path.starts_with("/ai/");
        assert_eq!(class == PresetClass::Never, never, "{path}");
        assert_eq!(group.is_none(), never, "{path}");
        if let Some(g) = group {
            assert_eq!(class == PresetClass::OptIn, g.opt_in(), "{path}");
        }
    }
    for path in NEVER {
        assert!(all.iter().any(|p| p == path), "{path} is not in the schema");
    }
}

// TC-UNIT-PRESET-021: group table of contracts/amount-rules.md §1.
#[test]
fn groups_follow_the_contract_table() {
    use PresetGroup::{Color, CropAspect, Detail, Effects, Look, Optics, Tone, Wb};
    for (path, group) in [
        ("/exposure/ev", Tone),
        ("/curve/parametric/splits", Tone),
        ("/presence/dehaze", Tone),
        ("/presence/skin_protect", Color),
        ("/profile/intensity", Color),
        ("/hsl/orange/s", Color),
        ("/vibrance", Color),
        ("/grading/balance", Color),
        ("/look/skin_protect_scope", Look),
        ("/sharpen/mask", Detail),
        ("/denoise/mode", Detail),
        ("/effects/halation/radius", Effects),
        ("/wb/temp_k", Wb),
        ("/lens/ca", Optics),
        ("/geometry/crop/aspect", CropAspect),
    ] {
        assert_eq!(rule_of(path).and_then(|r| r.1), Some(group), "{path}");
    }
    for unknown in [
        "",
        "/",
        "/tone",
        "/tone/new_slider",
        "/new_section/x",
        "tone/shadows",
    ] {
        assert_eq!(rule_of(unknown), None, "{unknown:?}");
    }
}
