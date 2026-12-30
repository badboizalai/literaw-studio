//! SPEC-M06 T-M06-01 — `HealOp` serde/schemars round-trip, contract schema conformance, ULID & seed.
#![allow(clippy::expect_used)] // tests only

use literaw_retouch::heal::types::{
    ClassicInpaintParams, HealMode, HealOp, HealShape, HealSource, MAX_OPS, MAX_RADIUS_L,
    MAX_REMOVE_AREA_FRAC, PoissonParams, RemoveEngine, SourcePicked, heal_op_schema_json,
    is_valid_ulid, op_seed,
};
use serde_json::{Value, json};

const CONTRACT_HEAL_SCHEMA: &str =
    include_str!("../../../specs/features/SPEC-M06-heal-clone-remove/contracts/heal.schema.json");

fn contract_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(CONTRACT_HEAL_SCHEMA).expect("valid schema json");
    jsonschema::validator_for(&schema).expect("compile heal.schema.json")
}

fn generated_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&heal_op_schema_json()).expect("valid generated json");
    jsonschema::validator_for(&schema).expect("compile generated HealOp schema")
}

fn sample_ulid(n: u32) -> String {
    format!("{n:026}")
}

// TC-UNIT-HEAL-001: round-trip serde for heal/clone/remove (spot & stroke) and contract schema conformance.
#[test]
fn heal_op_roundtrip_matches_contract_and_generated_schema() {
    let ops = vec![
        HealOp {
            id: sample_ulid(1),
            mode: HealMode::Heal,
            shape: HealShape::Spot {
                c: [0.5, 0.5],
                r: 0.02,
            },
            feather: 50.0,
            opacity: 1.0,
            enabled: true,
            source: Some(HealSource {
                offset: [0.1, -0.05],
                picked: SourcePicked::Auto,
            }),
            engine: None,
        },
        HealOp {
            id: sample_ulid(2),
            mode: HealMode::Clone,
            shape: HealShape::Stroke {
                strokes: vec!["lrs1:AAECAw".into()],
                r: MAX_RADIUS_L,
            },
            feather: 0.0,
            opacity: 0.75,
            enabled: false,
            source: Some(HealSource {
                offset: [-0.25, 0.25],
                picked: SourcePicked::Manual,
            }),
            engine: None,
        },
        HealOp {
            id: sample_ulid(3),
            mode: HealMode::Remove,
            shape: HealShape::Spot {
                c: [0.25, 0.75],
                r: 0.1,
            },
            feather: 100.0,
            opacity: 1.0,
            enabled: true,
            source: None,
            engine: Some(RemoveEngine::Classic),
        },
        HealOp {
            id: sample_ulid(4),
            mode: HealMode::Remove,
            shape: HealShape::Stroke {
                strokes: vec!["lrs1:AAECAw".into(), "lrs1:BAUGBw".into()],
                r: 0.05,
            },
            feather: 25.0,
            opacity: 1.0,
            enabled: true,
            source: None,
            engine: Some(RemoveEngine::Classic),
        },
    ];

    let contract = contract_validator();
    let generated = generated_validator();

    for op in ops {
        let val = serde_json::to_value(&op).expect("serialize HealOp");
        assert!(contract.is_valid(&val), "op failed heal.schema.json: {val}");
        assert!(
            generated.is_valid(&val),
            "op failed generated schema: {val}"
        );
        let back: HealOp = serde_json::from_value(val).expect("deserialize HealOp");
        assert_eq!(op, back);
    }

    assert_eq!(MAX_OPS, 1_000);
    assert!((MAX_RADIUS_L - 0.25).abs() < f32::EPSILON);
    assert!((MAX_REMOVE_AREA_FRAC - 0.25).abs() < f32::EPSILON);
}

// TC-UNIT-HEAL-001: serde rejects invalid mode, shape kind, engine, picked, or unknown fields.
#[test]
fn heal_op_serde_rejects_invalid_variants_and_unknown_fields() {
    let bad_cases = [
        // Unknown mode
        json!({
            "id": sample_ulid(1), "mode": "inpaint",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true
        }),
        // Unknown shape kind
        json!({
            "id": sample_ulid(1), "mode": "heal",
            "shape": { "kind": "polygon", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "source": { "offset": [0.1, 0.0], "picked": "auto" }
        }),
        // Unsupported engine ("ai" is deferred past 1.0)
        json!({
            "id": sample_ulid(1), "mode": "remove",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "engine": "ai"
        }),
        // Unsupported persisted engine ("auto" must resolve to "classic" before persisting)
        json!({
            "id": sample_ulid(1), "mode": "remove",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "engine": "auto"
        }),
        // Unknown field on HealOp
        json!({
            "id": sample_ulid(1), "mode": "heal",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "source": { "offset": [0.1, 0.0], "picked": "auto" },
            "extra": 1
        }),
        // Unknown field on source
        json!({
            "id": sample_ulid(1), "mode": "heal",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "source": { "offset": [0.1, 0.0], "picked": "auto", "extra": true }
        }),
        // Unknown field on shape
        json!({
            "id": sample_ulid(1), "mode": "heal",
            "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.01, "extra": 0 },
            "feather": 50.0, "opacity": 1.0, "enabled": true,
            "source": { "offset": [0.1, 0.0], "picked": "auto" }
        }),
    ];

    for bad in bad_cases {
        assert!(
            serde_json::from_value::<HealOp>(bad.clone()).is_err(),
            "expected serde rejection for: {bad}"
        );
    }
}

// TC-UNIT-HEAL-001: ULID pattern ^[0-7][0-9A-HJKMNP-TV-Z]{25}$ and deterministic op_seed.
#[test]
fn ulid_validation_and_deterministic_seed() {
    assert!(is_valid_ulid("01ARZ3NDEKTSV4RRFFQ69G5FAV"));
    assert!(is_valid_ulid("7ZZZZZZZZZZZZZZZZZZZZZZZZZ"));
    assert!(is_valid_ulid("00000000000000000000000000"));

    // Wrong length, invalid leading char (> '7'), lowercase, or excluded Crockford letters I/L/O/U.
    for bad in [
        "",
        "01ARZ3NDEKTSV4RRFFQ69G5FA",
        "01ARZ3NDEKTSV4RRFFQ69G5FAVX",
        "81ARZ3NDEKTSV4RRFFQ69G5FAV",
        "A1ARZ3NDEKTSV4RRFFQ69G5FAV",
        "01arz3ndektsv4rrffq69g5fav",
        "01ARZ3NDEKTSV4RRFFQ69G5FAI",
        "01ARZ3NDEKTSV4RRFFQ69G5FAL",
        "01ARZ3NDEKTSV4RRFFQ69G5FAO",
        "01ARZ3NDEKTSV4RRFFQ69G5FAU",
    ] {
        assert!(!is_valid_ulid(bad), "expected invalid ULID: {bad}");
    }

    let s1 = op_seed("01ARZ3NDEKTSV4RRFFQ69G5FAV");
    let s2 = op_seed("01ARZ3NDEKTSV4RRFFQ69G5FAV");
    let s3 = op_seed("01ARZ3NDEKTSV4RRFFQ69G5FAW");
    assert_eq!(s1, s2);
    assert_ne!(s1, s3);
}

// TC-UNIT-HEAL-001: contract default parameters match SPEC-M06 §3.
#[test]
fn algorithm_param_defaults_match_spec() {
    let p = PoissonParams::default();
    assert!((p.rel_tol - 1e-4).abs() < f64::EPSILON);
    assert_eq!(p.max_vcycles, 20);

    let c = ClassicInpaintParams::default();
    assert_eq!(c.patch, 7);
    assert_eq!(c.coarse_hole_r, 3);
    assert_eq!(c.em_iters_coarse, 10);
    assert_eq!(c.em_iters_fine, 4);
    assert_eq!(c.pm_iters, 4);
    assert!((c.gamma - 1.3).abs() < f32::EPSILON);
    assert_eq!(c.block, 64);
}
