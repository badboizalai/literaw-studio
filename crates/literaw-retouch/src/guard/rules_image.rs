//! Image/batch rules G-07..G-11 and feature/identity rules G-12..G-13
//! (`guardrail-rules.md` §2): the conditions that turn a warning on.
//! Hysteresis, session deduplication (G-09), ordering and dismissal belong to the engine.

use std::collections::BTreeMap;

use super::{Action, FaceInputs, GuardInputs, ResolvedContext, Rule, Severity, Warning};
use crate::{
    features::FeatureMetrics,
    liquify::{Limited, LiquifyMetrics},
};

const ID_DRIFT_LIMIT: [f32; 4] = [0.015, 0.015, 0.025, 0.035];
const FEATURE_L_STAR_LIMIT: f32 = 90.0;
const IRIS_CONTRAST_MIN: f32 = 0.9;
const ASYM_LIMIT_PCT: f32 = 2.0;

/// Image and batch rules G-07..G-11, in rule order. Missing metrics are skipped.
#[must_use]
pub fn image_rules(inputs: &GuardInputs, ctx: &ResolvedContext) -> Vec<Warning> {
    let on = |rule| ctx.rules_enabled.get(&rule).copied().unwrap_or(true);
    [
        on(Rule::G07).then(|| g07(inputs, ctx)).flatten(),
        on(Rule::G08).then(|| g08(inputs)).flatten(),
        on(Rule::G09).then(|| g09(inputs, ctx)).flatten(),
        on(Rule::G10).then(|| g10(inputs, ctx)).flatten(),
        on(Rule::G11).then(|| g11(inputs, ctx)).flatten(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Per-face feature (R04) and identity (R05) rules G-12..G-13, in rule order.
#[must_use]
pub fn feature_identity_rules(face: &FaceInputs, ctx: &ResolvedContext) -> Vec<Warning> {
    let on = |rule| ctx.rules_enabled.get(&rule).copied().unwrap_or(true);
    let id = face.face_id.as_str();
    [
        face.features
            .as_ref()
            .filter(|_| on(Rule::G12))
            .and_then(|m| g12(id, m)),
        face.liquify
            .as_ref()
            .filter(|_| on(Rule::G13))
            .and_then(|m| g13(face, m, ctx)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn warning(
    rule: Rule,
    severity: Severity,
    face_id: Option<&str>,
    (metric, value, threshold): (&str, f32, f32),
    actions: &[Action],
    dismissible: bool,
) -> Warning {
    let mut all_actions = actions.to_vec();
    all_actions.push(Action::Why);
    if dismissible {
        all_actions.push(Action::Dismiss);
    }
    Warning {
        rule,
        severity,
        face_id: face_id.map(str::to_owned),
        metric: metric.to_owned(),
        value,
        threshold,
        message_key: format!("common.warning.guard_{rule:?}").to_lowercase(),
        params: BTreeMap::new(),
        actions: all_actions,
    }
}

fn eye_max(m: &LiquifyMetrics) -> f32 {
    m.eye_pct[0].abs().max(m.eye_pct[1].abs())
}

fn overridden(ctx: &ResolvedContext, key: &str, default: f32) -> f32 {
    ctx.overrides.get(key).copied().unwrap_or(default)
}

fn id_drift_limit(face: &FaceInputs, ctx: &ResolvedContext) -> f32 {
    let level = if ctx.id == "none" {
        face.skin.as_ref().map_or(0, |s| s.level_effective)
    } else {
        ctx.retouch_level
    };
    ID_DRIFT_LIMIT[usize::from(level.clamp(1, 3))]
}

fn g07(inputs: &GuardInputs, ctx: &ResolvedContext) -> Option<Warning> {
    if ctx.id != "corporate" {
        return None;
    }
    let max_level = inputs
        .faces
        .iter()
        .filter_map(|f| f.skin.as_ref().map(|s| s.level_effective))
        .filter(|&lvl| lvl >= 2)
        .max();
    let hit = if let Some(lvl) = max_level {
        ("level_effective", f32::from(lvl), 2.0)
    } else {
        let active = || {
            inputs
                .faces
                .iter()
                .filter_map(|f| f.liquify.as_ref())
                .filter(|m| m.active)
        };
        let max_disp = active()
            .map(|m| m.disp_max_pct)
            .filter(|&v| v > 0.5)
            .reduce(f32::max);
        if let Some(v) = max_disp {
            ("disp_max_pct", v, 0.5)
        } else {
            let max_eye = active()
                .map(eye_max)
                .filter(|&v| v > 0.5)
                .reduce(f32::max)?;
            ("eye_pct", max_eye, 0.5)
        }
    };
    Some(warning(
        Rule::G07,
        Severity::Yellow,
        None,
        hit,
        &[Action::Natural],
        true,
    ))
}

fn g08(inputs: &GuardInputs) -> Option<Warning> {
    let face_bends = inputs
        .faces
        .iter()
        .filter_map(|f| f.liquify.as_ref().map(|m| m.line_bend_count))
        .fold(0u32, u32::saturating_add);
    let total = face_bends.saturating_add(inputs.image_line_bend_count.unwrap_or(0));
    #[allow(clippy::cast_precision_loss)]
    (total > 0).then(|| {
        warning(
            Rule::G08,
            Severity::Yellow,
            None,
            ("line_bend_count", total as f32, 0.0),
            &[Action::ProtectLines],
            true,
        )
    })
}

fn g09(inputs: &GuardInputs, ctx: &ResolvedContext) -> Option<Warning> {
    if !matches!(ctx.id.as_str(), "beauty_ad" | "fashion") {
        return None;
    }
    let mut best: Option<(usize, &str, f32, f32)> = None;
    for m in inputs.faces.iter().filter_map(|f| f.liquify.as_ref()) {
        let candidates = [
            ("eye_pct", eye_max(m), 5.0),
            ("jaw_pct", m.jaw_pct.abs(), 4.0),
            ("nose_width_pct", m.nose_width_pct.abs(), 5.0),
            ("mouth_pct", m.mouth_pct.abs(), 5.0),
            ("disp_max_pct", m.disp_max_pct, 3.0),
        ];
        for (rank, (metric, value, limit)) in candidates.into_iter().enumerate() {
            if value <= limit {
                continue;
            }
            let better = best.is_none_or(|(b_rank, _, b_val, b_lim)| {
                (value / limit)
                    .total_cmp(&(b_val / b_lim))
                    .then_with(|| b_rank.cmp(&rank))
                    .is_gt()
            });
            if better {
                best = Some((rank, metric, value, limit));
            }
        }
    }
    let (_, metric, value, limit) = best?;
    Some(warning(
        Rule::G09,
        Severity::Info,
        None,
        (metric, value, limit),
        &[],
        true,
    ))
}

fn g10(inputs: &GuardInputs, ctx: &ResolvedContext) -> Option<Warning> {
    let count = inputs.batch.as_ref()?.qualifying_images;
    let limit = overridden(ctx, "G10.min_images", 10.0);
    #[allow(clippy::cast_precision_loss)]
    let value = count as f32;
    (value >= limit).then(|| {
        warning(
            Rule::G10,
            Severity::Info,
            None,
            ("qualifying_images", value, limit),
            &[],
            false,
        )
    })
}

fn g11(inputs: &GuardInputs, ctx: &ResolvedContext) -> Option<Warning> {
    if ctx.id != "corporate" {
        return None;
    }
    let value = f32::from(inputs.grain_amount?);
    let limit = overridden(ctx, "G11.grain_amount", 10.0);
    (value > limit).then(|| {
        warning(
            Rule::G11,
            Severity::Info,
            None,
            ("grain_amount", value, limit),
            &[],
            true,
        )
    })
}

fn g12(id: &str, m: &FeatureMetrics) -> Option<Warning> {
    let hit = if let Some([_, after]) = m.teeth_l_star.filter(|[_, a]| *a > FEATURE_L_STAR_LIMIT) {
        ("teeth_l_star", after, FEATURE_L_STAR_LIMIT)
    } else if let Some([_, after]) = m.sclera_l_star.filter(|[_, a]| *a > FEATURE_L_STAR_LIMIT) {
        ("sclera_l_star", after, FEATURE_L_STAR_LIMIT)
    } else {
        let ratio = m.iris_contrast_ratio.filter(|&r| r < IRIS_CONTRAST_MIN)?;
        ("iris_contrast_ratio", ratio, IRIS_CONTRAST_MIN)
    };
    Some(warning(
        Rule::G12,
        Severity::Yellow,
        Some(id),
        hit,
        &[Action::Natural, Action::ReduceToLimit],
        true,
    ))
}

fn g13(face: &FaceInputs, m: &LiquifyMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let limit = id_drift_limit(face, ctx);
    let hit = if m.id_drift > limit {
        ("id_drift", m.id_drift, limit)
    } else if m.asym_pct > ASYM_LIMIT_PCT {
        ("asym_pct", m.asym_pct, ASYM_LIMIT_PCT)
    } else if m.limited.contains(&Limited::Identity) {
        ("limited", 1.0, 0.0)
    } else {
        return None;
    };
    Some(warning(
        Rule::G13,
        Severity::Yellow,
        Some(&face.face_id),
        hit,
        &[Action::Natural, Action::ReduceToLimit],
        true,
    ))
}
