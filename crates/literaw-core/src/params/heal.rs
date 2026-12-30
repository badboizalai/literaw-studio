//! SPEC-M06 T-M06-01 — `HealOp` atomic validator, `HealEnvelope` (P02/P13) helpers,
//! Remove 25% bbox bound, manual source bounds, and shared M01 `lrs1:` stroke budget.
//!
//! `DevelopParams.heal` keeps P02's `HealEnvelope { ops: Vec<Value> }` unchanged; these
//! functions parse and validate ops atomically before any commit.
#![forbid(unsafe_code)]

use serde_json::Value;

use crate::mask::stroke_codec::decode as decode_lrs1;
use crate::params::DevelopParams;
use crate::params::mask::STROKE_BUDGET_MAX;

pub use literaw_retouch::heal::types::{
    HealError, HealMode, HealOp, HealShape, HealSource, MAX_OPS, MAX_RADIUS_L,
    MAX_REMOVE_AREA_FRAC, MAX_STROKE_STR_LEN, MAX_STROKES_PER_OP, RemoveEngine, SourcePicked,
    heal_op_schema_json, is_valid_ulid, op_seed,
};

const BBOX_EPS: f64 = 1e-6;

fn bad(path: impl Into<String>, reason: impl Into<String>, max: Option<f64>) -> HealError {
    HealError::InvalidArg {
        path: path.into(),
        reason: reason.into(),
        max,
    }
}

fn check_dims(img_dims: (u32, u32)) -> Result<(f64, f64, f64), HealError> {
    if img_dims.0 == 0 || img_dims.1 == 0 {
        return Err(bad("/image", "invalid_dimensions", None));
    }
    let w = f64::from(img_dims.0);
    let h = f64::from(img_dims.1);
    Ok((w, h, w.max(h)))
}

fn check_finite_range(path: &str, v: f32, lo: f32, hi: f32) -> Result<(), HealError> {
    if !v.is_finite() || v < lo || v > hi {
        return Err(bad(path, "out_of_range", Some(f64::from(hi))));
    }
    Ok(())
}

/// Counts `lrs1:` stroke payload bytes in a single [`HealOp`].
#[must_use]
pub fn heal_op_stroke_bytes(op: &HealOp) -> usize {
    match &op.shape {
        HealShape::Spot { .. } => 0,
        HealShape::Stroke { strokes, .. } => strokes.iter().map(String::len).sum(),
    }
}

/// Counts total `lrs1:` stroke payload bytes across a slice of [`HealOp`]s.
#[must_use]
pub fn heal_ops_stroke_bytes(ops: &[HealOp]) -> usize {
    ops.iter().map(heal_op_stroke_bytes).sum()
}

/// Counts `lrs1:` / `"pts"` stroke bytes inside arbitrary JSON values (M01 masks / retouch layers).
#[must_use]
pub fn json_stroke_bytes(v: &Value) -> usize {
    match v {
        Value::Object(map) => map
            .iter()
            .map(|(key, val)| match val {
                Value::String(s) if key == "pts" || s.starts_with("lrs1:") => s.len(),
                other => json_stroke_bytes(other),
            })
            .sum(),
        Value::Array(list) => list.iter().map(json_stroke_bytes).sum(),
        Value::String(s) if s.starts_with("lrs1:") => s.len(),
        _ => 0,
    }
}

/// Counts stroke bytes already used by non-heal sections (`masks` and `retouch`) of [`DevelopParams`].
#[must_use]
pub fn other_section_stroke_bytes(params: &DevelopParams) -> usize {
    let masks: usize = params.masks.iter().map(json_stroke_bytes).sum();
    let retouch: usize = params.retouch.layers.iter().map(json_stroke_bytes).sum();
    masks.saturating_add(retouch)
}

/// Parses one raw JSON `Value` from `HealEnvelope.ops` into a [`HealOp`], reporting stable
/// M06 error reasons (`engine_unavailable`, `mode_engine_mismatch`, `no_source`, etc.).
///
/// # Errors
/// [`HealError::InvalidArg`] with a JSON Pointer path rooted at `base_path`.
pub fn parse_heal_op(value: &Value, base_path: &str) -> Result<HealOp, HealError> {
    let Some(obj) = value.as_object() else {
        return Err(bad(base_path, "invalid_op", None));
    };
    let field = |k: &str| format!("{base_path}/{k}");

    let mode = match obj.get("mode").and_then(Value::as_str) {
        Some("heal") => HealMode::Heal,
        Some("clone") => HealMode::Clone,
        Some("remove") => HealMode::Remove,
        _ => return Err(bad(field("mode"), "invalid_mode", None)),
    };

    let has_engine = obj.get("engine").is_some_and(|v| !v.is_null());
    let has_source = obj.get("source").is_some_and(|v| !v.is_null());

    match mode {
        HealMode::Heal | HealMode::Clone => {
            if has_engine {
                return Err(bad(field("engine"), "mode_engine_mismatch", None));
            }
            if !has_source {
                return Err(bad(field("source"), "no_source", None));
            }
        }
        HealMode::Remove => {
            if has_source {
                return Err(bad(field("source"), "mode_engine_mismatch", None));
            }
            match obj.get("engine") {
                Some(Value::String(s)) if s == "classic" => {}
                Some(Value::String(_)) => {
                    return Err(bad(field("engine"), "engine_unavailable", None));
                }
                _ => return Err(bad(field("engine"), "mode_engine_mismatch", None)),
            }
        }
    }

    serde_json::from_value::<HealOp>(value.clone())
        .map_err(|_| bad(base_path, "invalid_shape_or_field", None))
}

/// Computes the normalized target bounding box `(u_min, v_min, u_max, v_max)` in frame O
/// (unclamped, expanded by brush radius) after validating shape fields and `lrs1:` payloads.
#[allow(clippy::cast_precision_loss)] // MAX_STROKES_PER_OP (64) and MAX_STROKE_STR_LEN (32 KiB) are exact in f64
fn validate_shape_and_bounds(
    shape: &HealShape,
    base_path: &str,
    img_w: f64,
    img_h: f64,
    ell: f64,
) -> Result<(f64, f64, f64, f64), HealError> {
    let field = |k: &str| format!("{base_path}/{k}");
    match shape {
        HealShape::Spot { c, r } => {
            if !r.is_finite() || *r <= 0.0 || *r > MAX_RADIUS_L {
                return Err(bad(
                    field("shape/r"),
                    "radius_out_of_range",
                    Some(f64::from(MAX_RADIUS_L)),
                ));
            }
            check_finite_range(&field("shape/c/0"), c[0], 0.0, 1.0)?;
            check_finite_range(&field("shape/c/1"), c[1], 0.0, 1.0)?;
            let rx = f64::from(*r) * ell / img_w;
            let ry = f64::from(*r) * ell / img_h;
            let cx = f64::from(c[0]);
            let cy = f64::from(c[1]);
            Ok((cx - rx, cy - ry, cx + rx, cy + ry))
        }
        HealShape::Stroke { strokes, r } => {
            if !r.is_finite() || *r <= 0.0 || *r > MAX_RADIUS_L {
                return Err(bad(
                    field("shape/r"),
                    "radius_out_of_range",
                    Some(f64::from(MAX_RADIUS_L)),
                ));
            }
            if strokes.is_empty() || strokes.len() > MAX_STROKES_PER_OP {
                return Err(bad(
                    field("shape/strokes"),
                    "invalid_stroke_count",
                    Some(MAX_STROKES_PER_OP as f64),
                ));
            }

            let mut u_min = f64::INFINITY;
            let mut v_min = f64::INFINITY;
            let mut u_max = f64::NEG_INFINITY;
            let mut v_max = f64::NEG_INFINITY;

            for (i, stroke_str) in strokes.iter().enumerate() {
                let sp = format!("{base_path}/shape/strokes/{i}");
                if stroke_str.len() > MAX_STROKE_STR_LEN {
                    return Err(bad(sp, "stroke_too_long", Some(MAX_STROKE_STR_LEN as f64)));
                }
                let decoded =
                    decode_lrs1(stroke_str).map_err(|_| bad(&sp, "stroke_decode", None))?;
                for pt in decoded.points {
                    let u = f64::from(pt.x) / 65535.0;
                    let v = f64::from(pt.y) / 65535.0;
                    u_min = u_min.min(u);
                    u_max = u_max.max(u);
                    v_min = v_min.min(v);
                    v_max = v_max.max(v);
                }
            }

            let rx = f64::from(*r) * ell / img_w;
            let ry = f64::from(*r) * ell / img_h;
            Ok((u_min - rx, v_min - ry, u_max + rx, v_max + ry))
        }
    }
}

fn validate_op_at(op: &HealOp, base_path: &str, w: f64, h: f64, ell: f64) -> Result<(), HealError> {
    let f = |k: &str| format!("{base_path}/{k}");

    if !is_valid_ulid(&op.id) {
        return Err(bad(f("id"), "invalid_ulid", None));
    }

    match op.mode {
        HealMode::Heal | HealMode::Clone => {
            if op.engine.is_some() {
                return Err(bad(f("engine"), "mode_engine_mismatch", None));
            }
            if op.source.is_none() {
                return Err(bad(f("source"), "no_source", None));
            }
        }
        HealMode::Remove => {
            if op.source.is_some() {
                return Err(bad(f("source"), "mode_engine_mismatch", None));
            }
            if op.engine.is_none() {
                return Err(bad(f("engine"), "mode_engine_mismatch", None));
            }
        }
    }

    check_finite_range(&f("feather"), op.feather, 0.0, 100.0)?;
    check_finite_range(&f("opacity"), op.opacity, 0.0, 1.0)?;

    let (x0, y0, x1, y1) = validate_shape_and_bounds(&op.shape, base_path, w, h, ell)?;

    if let Some(src) = &op.source {
        check_finite_range(&f("source/offset/0"), src.offset[0], -1.0, 1.0)?;
        check_finite_range(&f("source/offset/1"), src.offset[1], -1.0, 1.0)?;
        if src.picked == SourcePicked::Manual {
            let dx = f64::from(src.offset[0]) * ell / w;
            let dy = f64::from(src.offset[1]) * ell / h;
            let sx0 = x0 + dx;
            let sy0 = y0 + dy;
            let sx1 = x1 + dx;
            let sy1 = y1 + dy;
            if sx0 < -BBOX_EPS || sy0 < -BBOX_EPS || sx1 > 1.0 + BBOX_EPS || sy1 > 1.0 + BBOX_EPS {
                return Err(bad(f("source/offset"), "source_outside_image", None));
            }
        }
    }

    if op.mode == HealMode::Remove {
        let cx0 = x0.clamp(0.0, 1.0);
        let cy0 = y0.clamp(0.0, 1.0);
        let cx1 = x1.clamp(0.0, 1.0);
        let cy1 = y1.clamp(0.0, 1.0);
        let area_frac = (cx1 - cx0).max(0.0) * (cy1 - cy0).max(0.0);
        if area_frac > f64::from(MAX_REMOVE_AREA_FRAC) + BBOX_EPS {
            return Err(bad(
                f("shape"),
                "region_too_large",
                Some(f64::from(MAX_REMOVE_AREA_FRAC)),
            ));
        }
    }

    Ok(())
}

/// Validates a single [`HealOp`] against all SPEC-M06 limits (REQ-M06-01, REQ-M06-16).
///
/// # Errors
/// [`HealError::InvalidArg`] naming the first violating path and stable reason.
pub fn validate_heal_op(op: &HealOp, img_dims: (u32, u32)) -> Result<(), HealError> {
    let (w, h, ell) = check_dims(img_dims)?;
    validate_op_at(op, "", w, h, ell)
}

/// Validates a full `/heal/ops` list atomically, including the 1 000-op limit and the
/// shared M01 2 MiB `lrs1:` stroke budget (`other_stroke_bytes` = bytes already used by masks/retouch).
///
/// # Errors
/// [`HealError::InvalidArg`] with a `/heal/ops/...` JSON Pointer path.
#[allow(clippy::cast_precision_loss)] // MAX_OPS (1000) and STROKE_BUDGET_MAX (2 MiB) are exact in f64
pub fn validate_heal_ops(
    ops: &[HealOp],
    img_dims: (u32, u32),
    other_stroke_bytes: usize,
) -> Result<(), HealError> {
    let (w, h, ell) = check_dims(img_dims)?;
    if ops.len() > MAX_OPS {
        return Err(bad("/heal/ops", "too_many_ops", Some(MAX_OPS as f64)));
    }
    let mut used_bytes = other_stroke_bytes;
    for (i, op) in ops.iter().enumerate() {
        let base = format!("/heal/ops/{i}");
        validate_op_at(op, &base, w, h, ell)?;
        let op_bytes = heal_op_stroke_bytes(op);
        used_bytes = used_bytes.saturating_add(op_bytes);
        if op_bytes > 0 && used_bytes > STROKE_BUDGET_MAX {
            return Err(bad(
                format!("{base}/shape/strokes"),
                "stroke_budget",
                Some(STROKE_BUDGET_MAX as f64),
            ));
        }
    }
    Ok(())
}

/// Parses and validates `params.heal.ops` (P02 `HealEnvelope`) atomically against all SPEC-M06
/// limits and the shared M01 `lrs1:` budget across `params.masks` and `params.retouch`.
///
/// # Errors
/// [`HealError::InvalidArg`] on the first violating op or global limit.
#[allow(clippy::cast_precision_loss)] // MAX_OPS (1000) is exact in f64
pub fn validate_params_heal(
    params: &DevelopParams,
    img_dims: (u32, u32),
) -> Result<Vec<HealOp>, HealError> {
    if params.heal.ops.len() > MAX_OPS {
        return Err(bad("/heal/ops", "too_many_ops", Some(MAX_OPS as f64)));
    }
    let mut parsed = Vec::with_capacity(params.heal.ops.len());
    for (i, v) in params.heal.ops.iter().enumerate() {
        parsed.push(parse_heal_op(v, &format!("/heal/ops/{i}"))?);
    }
    let other_bytes = other_section_stroke_bytes(params);
    validate_heal_ops(&parsed, img_dims, other_bytes)?;
    Ok(parsed)
}

/// Atomically validates `ops` against `params` (including shared M01 stroke budget) and,
/// only if every check succeeds, writes the serialized ops into `params.heal.ops`.
///
/// # Errors
/// [`HealError::InvalidArg`] without mutating `params`.
pub fn try_apply_heal_ops(
    params: &mut DevelopParams,
    ops: &[HealOp],
    img_dims: (u32, u32),
) -> Result<(), HealError> {
    let other_bytes = other_section_stroke_bytes(params);
    validate_heal_ops(ops, img_dims, other_bytes)?;
    let mut values = Vec::with_capacity(ops.len());
    for (i, op) in ops.iter().enumerate() {
        let v = serde_json::to_value(op)
            .map_err(|_| bad(format!("/heal/ops/{i}"), "serialize_failed", None))?;
        values.push(v);
    }
    params.heal.ops = values;
    Ok(())
}
