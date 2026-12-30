//! SPEC-M06 T-M06-01 — HealOp atomic validator, P02 HealEnvelope reuse, 1000-op & 25% bbox bounds,
//! mode/source/engine checks, manual source bounds, and shared M01 lrs1 stroke budget.
#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tests only

use literaw_core::mask::stroke_codec::{QPoint, encode_quantized};
use literaw_core::params::heal::{
    HealError, HealMode, HealOp, HealShape, HealSource, MAX_OPS, MAX_RADIUS_L,
    MAX_REMOVE_AREA_FRAC, MAX_STROKES_PER_OP, RemoveEngine, SourcePicked, parse_heal_op,
    try_apply_heal_ops, validate_heal_op, validate_heal_ops, validate_params_heal,
};
use literaw_core::params::mask::STROKE_BUDGET_MAX;
use literaw_core::params::{DevelopParams, params_schema};
use serde_json::{Value, json};

fn ulid(n: usize) -> String {
    format!("{n:026}")
}

fn valid_lrs1_stroke(pts: &[(f32, f32)]) -> String {
    let q: Vec<QPoint> = pts
        .iter()
        .map(|&(u, v)| QPoint {
            x: (u.clamp(0.0, 1.0) * 65535.0).round() as u16,
            y: (v.clamp(0.0, 1.0) * 65535.0).round() as u16,
            p: 255,
        })
        .collect();
    encode_quantized(&q, false).expect("encode valid lrs1 stroke")
}

fn spot_heal(id: usize) -> HealOp {
    HealOp {
        id: ulid(id),
        mode: HealMode::Heal,
        shape: HealShape::Spot {
            c: [0.5, 0.5],
            r: 0.02,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: Some(HealSource {
            offset: [0.1, 0.0],
            picked: SourcePicked::Auto,
        }),
        engine: None,
    }
}

fn spot_remove(id: usize, c: [f32; 2], r: f32) -> HealOp {
    HealOp {
        id: ulid(id),
        mode: HealMode::Remove,
        shape: HealShape::Spot { c, r },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: None,
        engine: Some(RemoveEngine::Classic),
    }
}

fn expect_invalid(res: Result<(), HealError>) -> (String, String, Option<f64>) {
    match res {
        Err(HealError::InvalidArg { path, reason, max }) => (path, reason, max),
        other => panic!("expected HealError::InvalidArg, got {other:?}"),
    }
}

// TC-UNIT-HEAL-001: round-trip via P02 DevelopParams/HealEnvelope preserves ops and order.
#[test]
fn develop_params_heal_envelope_roundtrip() {
    let mut params = DevelopParams::default();
    let ops = vec![
        spot_heal(1),
        HealOp {
            id: ulid(2),
            mode: HealMode::Clone,
            shape: HealShape::Stroke {
                strokes: vec![valid_lrs1_stroke(&[(0.2, 0.2), (0.3, 0.3)])],
                r: 0.03,
            },
            feather: 30.0,
            opacity: 0.8,
            enabled: true,
            source: Some(HealSource {
                offset: [0.2, 0.1],
                picked: SourcePicked::Manual,
            }),
            engine: None,
        },
        spot_remove(3, [0.5, 0.5], 0.1),
    ];

    try_apply_heal_ops(&mut params, &ops, (6000, 4000)).expect("apply valid ops");
    assert_eq!(params.validate(), Ok(()));

    let json = serde_json::to_string(&params).expect("serialize DevelopParams");
    let reloaded: DevelopParams = serde_json::from_str(&json).expect("deserialize DevelopParams");
    let parsed = validate_params_heal(&reloaded, (6000, 4000)).expect("validate reloaded heal");
    assert_eq!(parsed, ops);
}

// TC-UNIT-HEAL-001: exact 1000-op boundary passes; 1001 ops rejected atomically.
#[test]
fn op_count_boundary_1000_vs_1001() {
    let ops_1000: Vec<HealOp> = (0..MAX_OPS).map(spot_heal).collect();
    assert!(validate_heal_ops(&ops_1000, (6000, 4000), 0).is_ok());

    let mut params = DevelopParams::default();
    try_apply_heal_ops(&mut params, &ops_1000[..2], (6000, 4000)).expect("seed 2 ops");
    let before = params.heal.ops.clone();

    let mut ops_1001 = ops_1000;
    ops_1001.push(spot_heal(MAX_OPS));
    let (path, reason, max) =
        expect_invalid(try_apply_heal_ops(&mut params, &ops_1001, (6000, 4000)));
    assert_eq!(path, "/heal/ops");
    assert_eq!(reason, "too_many_ops");
    assert_eq!(max, Some(1000.0));
    // Atomic: params.heal.ops unchanged on error.
    assert_eq!(params.heal.ops, before);
}

// TC-UNIT-HEAL-001: Remove target bbox exact 25% boundary passes; > 25% rejected with region_too_large.
#[test]
fn remove_bbox_25_percent_boundary() {
    // Square image (4000x4000): spot at [0.5, 0.5] with r = 0.25 => bbox [0.25, 0.75]^2 => area = 0.25 exact.
    let exact_spot = spot_remove(1, [0.5, 0.5], 0.25);
    assert!(validate_heal_op(&exact_spot, (4000, 4000)).is_ok());

    // 3:2 image (6000x4000): r = 0.25 => rx = 0.25 (w=0.5), ry = 0.375 (h=0.75) => area = 0.375 > 0.25.
    let (path, reason, max) = expect_invalid(validate_heal_op(&exact_spot, (6000, 4000)));
    assert_eq!(path, "/shape");
    assert_eq!(reason, "region_too_large");
    assert_eq!(max, Some(f64::from(MAX_REMOVE_AREA_FRAC)));

    // Stroke Remove on 3:2 image: points [0.3, 0.3]..[0.7, 0.7], r = 0.05 => rx = 0.05 (w=0.5), ry = 0.075 (h=0.55) => 0.275 > 0.25.
    let over_stroke = HealOp {
        id: ulid(2),
        mode: HealMode::Remove,
        shape: HealShape::Stroke {
            strokes: vec![valid_lrs1_stroke(&[(0.3, 0.3), (0.7, 0.7)])],
            r: 0.05,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: None,
        engine: Some(RemoveEngine::Classic),
    };
    let (_, reason, max) = expect_invalid(validate_heal_op(&over_stroke, (6000, 4000)));
    assert_eq!(reason, "region_too_large");
    assert_eq!(max, Some(0.25));

    // Stroke Remove on square image: points [0.3, 0.3]..[0.7, 0.7], r = 0.05 => bbox [0.25, 0.75]^2 => area = 0.25 exact.
    assert!(validate_heal_op(&over_stroke, (4000, 4000)).is_ok());

    // Slightly above 25% on square image: [0.29, 0.29]..[0.71, 0.71], r = 0.05 => 0.52 * 0.52 = 0.2704 > 0.25.
    let slightly_over = HealOp {
        shape: HealShape::Stroke {
            strokes: vec![valid_lrs1_stroke(&[(0.29, 0.29), (0.71, 0.71)])],
            r: 0.05,
        },
        ..over_stroke
    };
    let (_, reason, _) = expect_invalid(validate_heal_op(&slightly_over, (4000, 4000)));
    assert_eq!(reason, "region_too_large");
}

// TC-UNIT-HEAL-001: radius bounds (0, 0.25] and non-finite rejection.
#[test]
fn radius_bounds_and_non_finite() {
    let mut op = spot_heal(1);
    op.shape = HealShape::Spot {
        c: [0.5, 0.5],
        r: MAX_RADIUS_L,
    };
    assert!(validate_heal_op(&op, (4000, 4000)).is_ok());

    for bad_r in [0.0, -0.01, 0.2501, f32::NAN, f32::INFINITY] {
        op.shape = HealShape::Spot {
            c: [0.5, 0.5],
            r: bad_r,
        };
        let (path, reason, max) = expect_invalid(validate_heal_op(&op, (4000, 4000)));
        assert_eq!(path, "/shape/r");
        assert_eq!(reason, "radius_out_of_range");
        assert_eq!(max, Some(0.25));
    }
}

// TC-UNIT-HEAL-001: mode/source/engine/shape validation including engine_unavailable and mode_engine_mismatch.
#[test]
fn mode_source_engine_and_shape_mismatches() {
    // Typed: heal with engine -> mode_engine_mismatch
    let mut heal_with_engine = spot_heal(1);
    heal_with_engine.engine = Some(RemoveEngine::Classic);
    let (path, reason, _) = expect_invalid(validate_heal_op(&heal_with_engine, (4000, 4000)));
    assert_eq!(path, "/engine");
    assert_eq!(reason, "mode_engine_mismatch");

    // Typed: heal without source -> no_source
    let mut heal_no_source = spot_heal(2);
    heal_no_source.source = None;
    let (path, reason, _) = expect_invalid(validate_heal_op(&heal_no_source, (4000, 4000)));
    assert_eq!(path, "/source");
    assert_eq!(reason, "no_source");

    // Typed: remove with source -> mode_engine_mismatch
    let mut remove_with_source = spot_remove(3, [0.5, 0.5], 0.05);
    remove_with_source.source = Some(HealSource {
        offset: [0.1, 0.0],
        picked: SourcePicked::Auto,
    });
    let (path, reason, _) = expect_invalid(validate_heal_op(&remove_with_source, (4000, 4000)));
    assert_eq!(path, "/source");
    assert_eq!(reason, "mode_engine_mismatch");

    // Typed: remove without engine -> mode_engine_mismatch
    let mut remove_no_engine = spot_remove(4, [0.5, 0.5], 0.05);
    remove_no_engine.engine = None;
    let (path, reason, _) = expect_invalid(validate_heal_op(&remove_no_engine, (4000, 4000)));
    assert_eq!(path, "/engine");
    assert_eq!(reason, "mode_engine_mismatch");

    // JSON envelope parse: remove with engine "ai" -> engine_unavailable
    let ai_remove = json!({
        "id": ulid(5),
        "mode": "remove",
        "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.05 },
        "feather": 50.0,
        "opacity": 1.0,
        "enabled": true,
        "engine": "ai"
    });
    let (path, reason, _) = expect_invalid(parse_heal_op(&ai_remove, "/heal/ops/0").map(|_| ()));
    assert_eq!(path, "/heal/ops/0/engine");
    assert_eq!(reason, "engine_unavailable");

    // JSON envelope parse: clone with engine "ai" -> mode_engine_mismatch
    let clone_with_engine = json!({
        "id": ulid(6),
        "mode": "clone",
        "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.05 },
        "feather": 50.0,
        "opacity": 1.0,
        "enabled": true,
        "source": { "offset": [0.1, 0.0], "picked": "manual" },
        "engine": "ai"
    });
    let (path, reason, _) =
        expect_invalid(parse_heal_op(&clone_with_engine, "/heal/ops/0").map(|_| ()));
    assert_eq!(path, "/heal/ops/0/engine");
    assert_eq!(reason, "mode_engine_mismatch");

    // JSON envelope parse: bad mode / bad shape
    let bad_mode = json!({
        "id": ulid(7),
        "mode": "magic",
        "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.05 },
        "feather": 50.0,
        "opacity": 1.0,
        "enabled": true
    });
    let (path, _, _) = expect_invalid(parse_heal_op(&bad_mode, "/heal/ops/0").map(|_| ()));
    assert_eq!(path, "/heal/ops/0/mode");

    // Invalid lrs1 stroke payload -> stroke_decode
    let bad_stroke = HealOp {
        id: ulid(8),
        mode: HealMode::Remove,
        shape: HealShape::Stroke {
            strokes: vec!["lrs1:!!!invalid!!!".into()],
            r: 0.02,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: None,
        engine: Some(RemoveEngine::Classic),
    };
    let (path, reason, _) = expect_invalid(validate_heal_op(&bad_stroke, (4000, 4000)));
    assert_eq!(path, "/shape/strokes/0");
    assert_eq!(reason, "stroke_decode");

    // Empty strokes array rejected
    let empty_strokes = HealOp {
        shape: HealShape::Stroke {
            strokes: vec![],
            r: 0.02,
        },
        ..bad_stroke
    };
    let (path, _, _) = expect_invalid(validate_heal_op(&empty_strokes, (4000, 4000)));
    assert_eq!(path, "/shape/strokes");
}

// TC-UNIT-HEAL-001: manual source offset pushing source outside image is rejected.
#[test]
fn manual_source_outside_image_rejected() {
    let mut op = HealOp {
        id: ulid(1),
        mode: HealMode::Clone,
        shape: HealShape::Spot {
            c: [0.5, 0.5],
            r: 0.05,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: Some(HealSource {
            // Source center at x = 0.95, r = 0.05 => [0.90, 1.00] inside [0, 1].
            offset: [0.45, 0.0],
            picked: SourcePicked::Manual,
        }),
        engine: None,
    };
    assert!(validate_heal_op(&op, (4000, 4000)).is_ok());

    // Source center at x = 0.96, r = 0.05 => right edge 1.01 > 1.0 => outside image.
    op.source = Some(HealSource {
        offset: [0.46, 0.0],
        picked: SourcePicked::Manual,
    });
    let (path, reason, _) = expect_invalid(validate_heal_op(&op, (4000, 4000)));
    assert_eq!(path, "/source/offset");
    assert_eq!(reason, "source_outside_image");
}

// TC-UNIT-HEAL-001: shared M01 lrs1 stroke budget (2 MiB) enforced across masks + heal.
#[test]
fn shared_lrs1_stroke_budget_enforced() {
    // Build a valid lrs1 stroke and check exact boundary using other_stroke_bytes.
    let s = valid_lrs1_stroke(&[(0.4, 0.4), (0.41, 0.41), (0.42, 0.42)]);
    let op = HealOp {
        id: ulid(1),
        mode: HealMode::Remove,
        shape: HealShape::Stroke {
            strokes: vec![s.clone()],
            r: 0.02,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: None,
        engine: Some(RemoveEngine::Classic),
    };

    // Exactly at STROKE_BUDGET_MAX passes.
    let other_exact = STROKE_BUDGET_MAX - s.len();
    assert!(validate_heal_ops(std::slice::from_ref(&op), (4000, 4000), other_exact).is_ok());

    // 1 byte over STROKE_BUDGET_MAX fails with stroke_budget.
    let (path, reason, max) = expect_invalid(validate_heal_ops(
        std::slice::from_ref(&op),
        (4000, 4000),
        other_exact + 1,
    ));
    assert_eq!(path, "/heal/ops/0/shape/strokes");
    assert_eq!(reason, "stroke_budget");
    assert_eq!(max, Some(STROKE_BUDGET_MAX as f64));

    // Also verify shared accounting through DevelopParams.masks!
    let mut params = DevelopParams::default();
    let filler_mask_pts = format!("lrs1:{}", "A".repeat(STROKE_BUDGET_MAX - s.len() - 5 + 1));
    // Wait: filler_mask_pts.len() == STROKE_BUDGET_MAX - s.len() + 1.
    let mask_val: Value = json!({
        "id": "m1",
        "type": "brush",
        "strokes": [{
            "r": 0.05,
            "feather": 0.5,
            "flow": 1.0,
            "density": 1.0,
            "pts": filler_mask_pts
        }]
    });
    params.masks.push(mask_val);
    let (_, reason, max) = expect_invalid(try_apply_heal_ops(&mut params, &[op], (4000, 4000)));
    assert_eq!(reason, "stroke_budget");
    assert_eq!(max, Some(STROKE_BUDGET_MAX as f64));
    assert!(
        params.heal.ops.is_empty(),
        "atomic: heal.ops must stay empty"
    );
}

// TC-UNIT-HEAL-001: P02 params_schema compat, ULID/feather/opacity/coords/stroke-count bounds,
// and validate_params_heal rejecting malformed JSON inside HealEnvelope.
#[test]
fn envelope_schema_and_field_bounds() {
    let mut params = DevelopParams::default();
    try_apply_heal_ops(&mut params, &[spot_heal(1)], (6000, 4000)).expect("apply spot heal");
    let schema = jsonschema::validator_for(&params_schema()).expect("compile P02 params_schema");
    let doc = serde_json::to_value(&params).expect("serialize DevelopParams");
    assert!(
        schema.is_valid(&doc),
        "DevelopParams with heal must satisfy P02 schema"
    );

    // Field bounds
    let mut op = spot_heal(1);
    op.id = "bad-id".into();
    assert_eq!(expect_invalid(validate_heal_op(&op, (4000, 4000))).0, "/id");

    let mut op = spot_heal(1);
    op.feather = 100.1;
    assert_eq!(
        expect_invalid(validate_heal_op(&op, (4000, 4000))).0,
        "/feather"
    );

    let mut op = spot_heal(1);
    op.opacity = -0.1;
    assert_eq!(
        expect_invalid(validate_heal_op(&op, (4000, 4000))).0,
        "/opacity"
    );

    let mut op = spot_heal(1);
    op.shape = HealShape::Spot {
        c: [1.1, 0.5],
        r: 0.02,
    };
    assert_eq!(
        expect_invalid(validate_heal_op(&op, (4000, 4000))).0,
        "/shape/c/0"
    );

    // Stroke count boundary: 64 passes, 65 fails
    let s = valid_lrs1_stroke(&[(0.5, 0.5)]);
    let mk_strokes = |n: usize| HealOp {
        id: ulid(10),
        mode: HealMode::Remove,
        shape: HealShape::Stroke {
            strokes: vec![s.clone(); n],
            r: 0.01,
        },
        feather: 50.0,
        opacity: 1.0,
        enabled: true,
        source: None,
        engine: Some(RemoveEngine::Classic),
    };
    assert!(validate_heal_op(&mk_strokes(MAX_STROKES_PER_OP), (4000, 4000)).is_ok());
    let (path, reason, _) = expect_invalid(validate_heal_op(
        &mk_strokes(MAX_STROKES_PER_OP + 1),
        (4000, 4000),
    ));
    assert_eq!(path, "/shape/strokes");
    assert_eq!(reason, "invalid_stroke_count");

    // Raw JSON inside HealEnvelope with engine="ai" is caught by validate_params_heal.
    let mut bad_params = DevelopParams::default();
    bad_params.heal.ops.push(json!({
        "id": ulid(99),
        "mode": "remove",
        "shape": { "kind": "spot", "c": [0.5, 0.5], "r": 0.02 },
        "feather": 50.0,
        "opacity": 1.0,
        "enabled": true,
        "engine": "ai"
    }));
    let (path, reason, _) =
        expect_invalid(validate_params_heal(&bad_params, (4000, 4000)).map(|_| ()));
    assert_eq!(path, "/heal/ops/0/engine");
    assert_eq!(reason, "engine_unavailable");
}
