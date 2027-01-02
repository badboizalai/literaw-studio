//! Parameter proposals for explicit guardrail actions (guardrail-rules §4).
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Action, FaceInputs, HYST_DL, LimitParams, LimitSource, LiquifyMeasure, ProposedLayer,
    ResolvedContext, Rule, Warning,
    hysteresis::{g03_eye_limit, g04_face_limit, g05_delta_l_limit, l_ref_index},
    limit,
};
use crate::{
    blemish::{BlemishLayerParams, DarkCircleParams},
    features::{self, DecodedFeatureLayer},
    liquify::{self, Caps, DecodedLiquifyLayer, LEVEL_CAPS, Limited, scale_to_caps},
    skin::{self, SkinLayer},
    tone::{self, ToneLayer},
};

/// Measures a candidate stack for one face using the same image as the current evaluation.
pub type FaceMeasure<'a> = dyn Fn(&str, &[Value]) -> Option<FaceInputs> + 'a;

/// Measurements needed by actions that depend on the rendered face or its geometry.
#[derive(Default)]
pub struct ActionMeasurements<'a> {
    pub face: Option<&'a FaceMeasure<'a>>,
    pub liquify: Option<&'a LiquifyMeasure<'a>>,
    pub observed: &'a [FaceInputs],
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ActionDiff {
    pub path: String,
    pub from: Value,
    pub to: Value,
}

#[derive(Debug)]
pub struct ActionPlan {
    pub diff: Vec<ActionDiff>,
    /// Complete replacement array for an atomic P02 merge patch (RFC 7396).
    pub layers: Vec<Value>,
}

/// Return a proposal only for an offered action with a real, applicable change. The input
/// envelope is kept, including masks, manual strokes, and layers for unrelated faces.
#[must_use]
pub fn plan_action(
    layers: &[Value],
    warning: &Warning,
    action: Action,
    ctx: &ResolvedContext,
    measurements: &ActionMeasurements<'_>,
) -> Option<ActionPlan> {
    if !warning.actions.contains(&action) {
        return None;
    }
    let mut next = layers.to_vec();
    if action == Action::ReduceToLimit && matches!(warning.rule, Rule::G05 | Rule::G12) {
        reduce_strength(&mut next, warning, ctx, measurements)?;
    } else {
        for (index, layer) in next.iter_mut().enumerate() {
            let Some(face_id) = layer_face(layer, warning, measurements.observed) else {
                continue;
            };
            match action {
                Action::Natural => natural(layer, index, face_id, warning.rule, ctx, measurements)?,
                Action::RestoreTexture => {
                    if let Ok(SkinLayer::SkinSmooth(Some(p))) = skin::decode_layer(layer) {
                        let field = skin_param_name(&layer["params"], "texture", "tex_keep");
                        layer["params"][field] = json!(p.texture.saturating_add(15).min(100));
                    }
                }
                Action::ProtectLines => {
                    if let Ok(DecodedLiquifyLayer::Face(p)) = liquify::validate_layer(layer)
                        && !p.protect_lines
                    {
                        layer["params"]["protect_lines"] = Value::Bool(true);
                    }
                }
                Action::ReduceToLimit => {
                    reduce_shape(layer, face_id, warning.rule, ctx, measurements)?;
                }
                Action::Why | Action::Dismiss => return None,
            }
        }
    }

    let mut diff = Vec::new();
    for (index, (old, new)) in layers.iter().zip(&next).enumerate() {
        diff_params(
            &old["params"],
            &new["params"],
            &format!("/retouch/layers/{index}/params"),
            &mut diff,
        );
    }
    (!diff.is_empty()).then_some(ActionPlan { diff, layers: next })
}

fn layer_face<'a>(
    layer: &Value,
    warning: &'a Warning,
    observed: &'a [FaceInputs],
) -> Option<&'a str> {
    if layer["enabled"] == false {
        return None;
    }
    let face_id = layer["face_ref"]["faceId"].as_str()?;
    if let Some(target) = warning.face_id.as_deref() {
        return (target == face_id).then_some(target);
    }
    observed
        .iter()
        .find(|face| {
            face.face_id == face_id
                && match warning.rule {
                    Rule::G07 => {
                        face.skin.as_ref().is_some_and(|m| m.level_effective >= 2)
                            || face.liquify.as_ref().is_some_and(|m| {
                                m.active
                                    && (m.disp_max_pct > 0.5
                                        || m.eye_pct[0].abs().max(m.eye_pct[1].abs()) > 0.5)
                            })
                    }
                    Rule::G08 => face.liquify.as_ref().is_some_and(|m| m.line_bend_count > 0),
                    _ => false,
                }
        })
        .map(|face| face.face_id.as_str())
}

fn natural(
    layer: &mut Value,
    index: usize,
    face_id: &str,
    rule: Rule,
    ctx: &ResolvedContext,
    measurements: &ActionMeasurements<'_>,
) -> Option<()> {
    let Some(params) = limit_params(layer) else {
        return Some(());
    };
    // Manual blemish selections, like brush strokes, are kept when restoring defaults.
    if matches!(params, LimitParams::Blemish(_)) && layer["auto"] != true {
        return Some(());
    }
    let mut ctx = ctx.clone();
    if rule == Rule::G07 {
        ctx.retouch_level = 1;
    }
    let skin = matches!(params, LimitParams::SkinSmooth(_));
    let mut before = params_json(&params)?;
    let (after, _) = limit(
        LimitSource::Natural,
        vec![ProposedLayer {
            index,
            face_id: Some(face_id.to_owned()),
            params,
        }],
        &ctx,
        measurements.liquify,
    )
    .ok()?;
    let mut after = params_json(&after.first()?.params)?;
    if skin {
        for (name, alias) in [("amount", "smooth"), ("texture", "tex_keep")] {
            if skin_param_name(&layer["params"], name, alias) == alias {
                for params in [&mut before, &mut after] {
                    let fields = params.as_object_mut()?;
                    let value = fields.remove(name)?;
                    fields.insert(alias.to_owned(), value);
                }
            }
        }
    }
    carry_changes(&mut layer["params"], &before, &after);
    Some(())
}

fn skin_param_name(params: &Value, canonical: &'static str, legacy: &'static str) -> &'static str {
    if params.get(canonical).is_none() && params.get(legacy).is_some() {
        legacy
    } else {
        canonical
    }
}

fn limit_params(layer: &Value) -> Option<LimitParams> {
    let raw = &layer["params"];
    match layer["type"].as_str()? {
        "skin_smooth" => match skin::decode_layer(layer).ok()? {
            SkinLayer::SkinSmooth(Some(p)) => Some(LimitParams::SkinSmooth(p)),
            _ => None,
        },
        "blemish" => {
            let p = BlemishLayerParams::deserialize(raw).ok()?;
            p.validate().ok()?;
            Some(LimitParams::Blemish(p))
        }
        "dark_circle" => {
            let p = DarkCircleParams::deserialize(raw).ok()?;
            p.validate().ok()?;
            Some(LimitParams::DarkCircle(p))
        }
        "skin_even" | "skin_redness" | "skin_tone" => tone::decode_layer(layer)
            .ok()
            .flatten()
            .map(LimitParams::Tone),
        "eye_enhance" | "teeth_whiten" => match features::decode_layer(layer).ok()?? {
            DecodedFeatureLayer::EyeEnhance(p) => Some(LimitParams::EyeEnhance(p)),
            DecodedFeatureLayer::TeethWhiten(p) => Some(LimitParams::TeethWhiten(p)),
            DecodedFeatureLayer::LipColor(_) => None,
        },
        "liquify_face" => match liquify::validate_layer(layer).ok()? {
            DecodedLiquifyLayer::Face(p) => Some(LimitParams::LiquifyFace(p)),
            DecodedLiquifyLayer::Manual(_) => None,
        },
        _ => None,
    }
}

fn params_json(params: &LimitParams) -> Option<Value> {
    match params {
        LimitParams::SkinSmooth(p) => serde_json::to_value(p),
        LimitParams::Blemish(p) => serde_json::to_value(p),
        LimitParams::DarkCircle(p) => serde_json::to_value(p),
        LimitParams::Tone(ToneLayer::Even(p)) => serde_json::to_value(p),
        LimitParams::Tone(ToneLayer::Redness(p)) => serde_json::to_value(p),
        LimitParams::Tone(ToneLayer::Tone(p)) => serde_json::to_value(p),
        LimitParams::EyeEnhance(p) => serde_json::to_value(p),
        LimitParams::TeethWhiten(p) => serde_json::to_value(p),
        LimitParams::LiquifyFace(p) => serde_json::to_value(p),
    }
    .ok()
}

/// Transfer changed typed fields to the stored object, preserving legacy names and omitted defaults.
fn carry_changes(stored: &mut Value, before: &Value, after: &Value) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(old), Value::Object(new)) => {
            for (key, value) in new {
                if old.get(key) != Some(value) {
                    carry_changes(&mut stored[key], &before[key], value);
                }
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            for (i, (a, b)) in old.iter().zip(new).enumerate() {
                if a != b {
                    carry_changes(&mut stored[i], a, b);
                }
            }
        }
        _ => stored.clone_from(after),
    }
}

fn diff_params(old: &Value, new: &Value, path: &str, diff: &mut Vec<ActionDiff>) {
    if old == new {
        return;
    }
    match (old, new) {
        (Value::Object(_), Value::Object(fields)) => {
            for (key, value) in fields {
                let token = key.replace('~', "~0").replace('/', "~1");
                diff_params(&old[key], value, &format!("{path}/{token}"), diff);
            }
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            for (i, (a, b)) in old.iter().zip(new).enumerate() {
                diff_params(a, b, &format!("{path}/{i}"), diff);
            }
        }
        _ => diff.push(ActionDiff {
            path: path.to_owned(),
            from: old.clone(),
            to: new.clone(),
        }),
    }
}

fn reduce_shape(
    layer: &mut Value,
    face_id: &str,
    rule: Rule,
    ctx: &ResolvedContext,
    measurements: &ActionMeasurements<'_>,
) -> Option<()> {
    let Ok(DecodedLiquifyLayer::Face(before)) = liquify::validate_layer(layer) else {
        return Some(());
    };
    let measure = measurements.liquify?;
    let mut caps = Caps::default();
    match rule {
        Rule::G03 => {
            caps.eye_pct = Some(g03_eye_limit(ctx));
        }
        Rule::G04 => {
            caps.disp_max_pct = Some(g04_face_limit(ctx).min(6.0));
            caps.part_pct = [("jaw_vline", 4.0), ("nose_width", 5.0), ("mouth_size", 5.0)]
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect();
        }
        Rule::G13 => {
            let level = measurements
                .observed
                .iter()
                .find(|f| f.face_id == face_id)
                .and_then(|f| f.skin.as_ref())
                .map_or(1, |m| m.level_effective);
            caps.id_drift = Some(LEVEL_CAPS[l_ref_index(level, ctx)][2]);
        }
        _ => return None,
    }
    let after = scale_to_caps(&before, &caps, |p| measure(face_id, p))
        .ok()?
        .after;
    let sample = measure(face_id, &after);
    let fits = match rule {
        Rule::G03 => caps
            .eye_pct
            .is_some_and(|cap| sample.eye_pct[0].abs().max(sample.eye_pct[1].abs()) <= cap),
        Rule::G04 => {
            caps.disp_max_pct
                .is_some_and(|cap| sample.disp_max_pct <= cap)
                && sample.jaw_pct.abs() <= 4.0
                && sample.nose_width_pct.abs() <= 5.0
                && sample.mouth_pct.abs() <= 5.0
        }
        Rule::G13 => {
            caps.id_drift.is_some_and(|cap| sample.id_drift <= cap)
                && sample.asym_pct <= 2.0
                && !sample.limited.contains(&Limited::Identity)
        }
        _ => false,
    };
    if !fits {
        return None;
    }
    carry_changes(
        &mut layer["params"],
        &serde_json::to_value(before).ok()?,
        &serde_json::to_value(after).ok()?,
    );
    Some(())
}

fn reduce_strength(
    next: &mut [Value],
    warning: &Warning,
    ctx: &ResolvedContext,
    measurements: &ActionMeasurements<'_>,
) -> Option<()> {
    let face_id = warning.face_id.as_deref()?;
    let measure = measurements.face?;
    let observed_features = measurements
        .observed
        .iter()
        .find(|f| f.face_id == face_id)
        .and_then(|f| f.features.as_ref());
    let teeth_hot = warning.metric == "teeth_l_star"
        || observed_features
            .and_then(|m| m.teeth_l_star)
            .is_some_and(|[_, after]| after > 90.0);
    let eyes_hot = matches!(
        warning.metric.as_str(),
        "sclera_l_star" | "iris_contrast_ratio"
    ) || observed_features.is_some_and(|m| {
        m.sclera_l_star.is_some_and(|[_, after]| after > 90.0)
            || m.iris_contrast_ratio.is_some_and(|ratio| ratio < 0.9)
    });
    let edits: Vec<_> = next
        .iter()
        .enumerate()
        .filter_map(|(i, layer)| {
            layer_face(layer, warning, measurements.observed)?;
            let (field, strength) = match (warning.rule, limit_params(layer)?) {
                (Rule::G05, LimitParams::Tone(ToneLayer::Tone(p)))
                    if p.preset != tone::TonePreset::Keep =>
                {
                    ("amount", p.amount)
                }
                (Rule::G12, LimitParams::TeethWhiten(p)) if teeth_hot => ("amount", p.amount),
                (Rule::G12, LimitParams::EyeEnhance(p)) if eyes_hot => ("brighten", p.brighten),
                _ => return None,
            };
            (strength > 0).then_some((i, field, u16::from(strength)))
        })
        .collect();
    if edits.is_empty() {
        return None;
    }
    let set = |stack: &mut [Value], percent: u16| {
        for &(i, field, strength) in &edits {
            stack[i]["params"][field] = json!(strength * percent / 100);
        }
    };
    let fits = |stack: &[Value]| {
        measure(face_id, stack).is_some_and(|m| {
            m.face_id == face_id
                && match warning.rule {
                    Rule::G05 => m.skin.is_some_and(|s| {
                        s.mean_dlab[0] <= g05_delta_l_limit(ctx) - HYST_DL
                            && (warning.metric != "face_neck_de" || s.face_neck_de.is_some())
                            && s.face_neck_de
                                .is_none_or(|[before, after]| after <= 3.5 || after - before <= 0.3)
                    }),
                    Rule::G12 => m.features.is_some_and(|f| {
                        let safe_l = |l: Option<[f32; 2]>, required: bool| {
                            l.map_or(!required, |[_, after]| after <= 90.0)
                        };
                        safe_l(f.teeth_l_star, teeth_hot)
                            && safe_l(
                                f.sclera_l_star,
                                warning.metric == "sclera_l_star"
                                    || observed_features.is_some_and(|m| m.sclera_l_star.is_some()),
                            )
                            && f.iris_contrast_ratio.map_or(
                                warning.metric != "iris_contrast_ratio"
                                    && observed_features
                                        .is_none_or(|m| m.iris_contrast_ratio.is_none()),
                                |ratio| ratio >= 0.9,
                            )
                    }),
                    _ => false,
                }
        })
    };
    let (mut lo, mut hi) = (0, 100);
    set(next, lo);
    if !fits(next) {
        return None;
    }
    // The warning establishes the original (100%) as failing. One endpoint sample
    // and at most seven bisections cover all integer percentages.
    while hi - lo > 1 {
        let mid = u16::midpoint(lo, hi);
        set(next, mid);
        if fits(next) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    set(next, lo);
    Some(())
}
