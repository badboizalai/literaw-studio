//! Face rules G-01..G-06 (`guardrail-rules.md` §2): the conditions that turn a warning on.
//! Hysteresis, order between faces and dismissal belong to the engine.

use std::collections::BTreeMap;

use super::{
    Action, FaceInputs, MessageParam, ResolvedContext, Rule, Severity, TRS_MIN_BY_LEVEL, Warning,
};
use crate::{liquify::LiquifyMetrics, skin::metrics::SkinMetrics};

const TRS_RED: f32 = 0.15;
const EYE_RED_PCT: f32 = 12.0;

/// Warnings of one face, in rule order. A condition without its metric is skipped.
#[must_use]
pub fn face_rules(face: &FaceInputs, ctx: &ResolvedContext) -> Vec<Warning> {
    let on = |rule| ctx.rules_enabled.get(&rule).copied().unwrap_or(true);
    let id = face.face_id.as_str();
    let (skin, liquify) = (face.skin.as_ref(), face.liquify.as_ref());
    // G-02 replaces G-01.
    let texture = skin
        .filter(|_| on(Rule::G02))
        .and_then(|m| g02(id, m))
        .or_else(|| skin.filter(|_| on(Rule::G01)).and_then(|m| g01(id, m, ctx)));
    [
        texture,
        liquify
            .filter(|_| on(Rule::G03))
            .and_then(|m| g03(id, m, ctx)),
        liquify
            .filter(|_| on(Rule::G04))
            .and_then(|m| g04(id, m, ctx)),
        skin.filter(|_| on(Rule::G05)).and_then(|m| g05(id, m, ctx)),
        on(Rule::G06).then(|| g06(face, ctx)).flatten(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `actions` are those that change parameters; every warning also has `why` and `dismiss`.
fn warning(
    rule: Rule,
    severity: Severity,
    face_id: &str,
    (metric, value, threshold): (&str, f32, f32),
    actions: &[Action],
) -> Warning {
    Warning {
        rule,
        severity,
        face_id: Some(face_id.to_owned()),
        metric: metric.to_owned(),
        value,
        threshold,
        message_key: format!("common.warning.guard_{rule:?}").to_lowercase(),
        params: BTreeMap::new(),
        actions: [actions, &[Action::Why, Action::Dismiss]].concat(),
    }
}

/// G-01 limit of the TRS: 0.9 · `TRS_min(L_ref)`.
fn trs_limit(level_effective: u8, ctx: &ResolvedContext) -> f32 {
    let level = if ctx.id == "none" {
        level_effective
    } else {
        ctx.retouch_level
    };
    0.9 * TRS_MIN_BY_LEVEL[usize::from(level.clamp(1, 3))]
}

/// `T_s` of G-01.
fn smoothing_limit(ctx: &ResolvedContext) -> f32 {
    let limit = if ctx.id != "none" && ctx.smoothing_pct > 0.0 {
        (1.3 * ctx.smoothing_pct).min(70.0)
    } else {
        70.0
    };
    overridden(ctx, "G01.smoothing_pct", limit)
}

/// `T_y` of G-03.
fn eye_limit(ctx: &ResolvedContext) -> f32 {
    let limit = if ctx.id == "none" {
        5.0
    } else {
        cap_or_half(ctx.liquify_max_pct.eye).min(10.0)
    };
    overridden(ctx, "G03.eye_pct", limit)
}

/// A cap of 0 still tolerates 0.5 %.
fn cap_or_half(cap: f32) -> f32 {
    if cap > 0.0 { cap } else { 0.5 }
}

fn overridden(ctx: &ResolvedContext, key: &str, default: f32) -> f32 {
    ctx.overrides.get(key).copied().unwrap_or(default)
}

fn g01(id: &str, m: &SkinMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let trs_limit = trs_limit(m.level_effective, ctx);
    let (smoothing, smoothing_limit) = (f32::from(m.smoothing_pct), smoothing_limit(ctx));
    let hit = if m.trs_reliable && m.trs < trs_limit {
        ("trs", m.trs, trs_limit)
    } else if smoothing > smoothing_limit {
        ("smoothing_pct", smoothing, smoothing_limit)
    } else {
        return None;
    };
    let actions = [Action::Natural, Action::RestoreTexture];
    Some(warning(Rule::G01, Severity::Yellow, id, hit, &actions))
}

fn g02(id: &str, m: &SkinMetrics) -> Option<Warning> {
    (m.trs_reliable && m.trs < TRS_RED).then(|| {
        let actions = [Action::Natural, Action::RestoreTexture];
        let hit = ("trs", m.trs, TRS_RED);
        warning(Rule::G02, Severity::Red, id, hit, &actions)
    })
}

fn g03(id: &str, m: &LiquifyMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let eye = m.eye_pct[0].abs().max(m.eye_pct[1].abs());
    let yellow = eye_limit(ctx);
    let (severity, limit) = if eye > EYE_RED_PCT {
        (Severity::Red, EYE_RED_PCT)
    } else if eye > yellow {
        (Severity::Yellow, yellow)
    } else {
        return None;
    };
    let actions = [Action::Natural, Action::ReduceToLimit];
    let mut w = warning(Rule::G03, severity, id, ("eye_pct", eye, limit), &actions);
    let x = MessageParam::Number((eye * 10.0).round() / 10.0);
    w.params.insert("x".to_owned(), x);
    Some(w)
}

fn g04(id: &str, m: &LiquifyMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let face_limit = cap_or_half(ctx.liquify_max_pct.face);
    // In tie order: part, metric, value, red limit, yellow limit.
    let parts = [
        ("jaw", "jaw_pct", m.jaw_pct.abs(), 8.0, 4.0),
        ("nose", "nose_width_pct", m.nose_width_pct.abs(), 10.0, 5.0),
        ("mouth", "mouth_pct", m.mouth_pct.abs(), 10.0, 5.0),
        ("face", "disp_max_pct", m.disp_max_pct, 6.0, face_limit),
    ];
    let worst = |red: bool| {
        parts
            .iter()
            .map(|p| (p.0, p.1, p.2, if red { p.3 } else { p.4 }))
            .filter(|p| p.2 > p.3)
            .reduce(|best, p| if p.2 / p.3 > best.2 / best.3 { p } else { best })
    };
    let (severity, (part, metric, value, limit)) = worst(true)
        .map(|hit| (Severity::Red, hit))
        .or_else(|| worst(false).map(|hit| (Severity::Yellow, hit)))?;
    let actions = [Action::Natural, Action::ReduceToLimit];
    let mut w = warning(Rule::G04, severity, id, (metric, value, limit), &actions);
    let part = MessageParam::Text(part.to_owned());
    w.params.insert("part".to_owned(), part);
    Some(w)
}

fn g05(id: &str, m: &SkinMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let limit = overridden(ctx, "G05.max_delta_l", ctx.max_delta_l);
    let hit = if m.mean_dlab[0] > limit {
        ("mean_dlab", m.mean_dlab[0], limit)
    } else {
        let [before, after] = m.face_neck_de?;
        if after <= 4.0 || after - before <= 0.5 {
            return None;
        }
        ("face_neck_de", after, 4.0)
    };
    let actions = [Action::Natural, Action::ReduceToLimit];
    Some(warning(Rule::G05, Severity::Yellow, id, hit, &actions))
}

fn g06(face: &FaceInputs, ctx: &ResolvedContext) -> Option<Warning> {
    let tone = face.skin.as_ref().and_then(|m| m.tone_preset.as_deref());
    let dev = face.skin_line_dev_deg?;
    let limit = overridden(ctx, "G06.dev_deg", 12.0);
    (dev > limit && tone.is_none_or(|t| t == "keep")).then(|| {
        let hit = ("skin_line_dev_deg", dev, limit);
        warning(Rule::G06, Severity::Yellow, &face.face_id, hit, &[])
    })
}
