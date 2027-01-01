//! Per-rule thresholds and hysteresis hold conditions (`guardrail-rules.md` §2).

use std::collections::BTreeMap;

use super::{
    Action, FaceInputs, GuardInputs, HYST_DEG, HYST_DL, HYST_PCT, MessageParam, ResolvedContext,
    Rule, Severity, TRS_MIN_BY_LEVEL, Warning,
};
use crate::{
    features::FeatureMetrics,
    liquify::{Limited, LiquifyMetrics},
    skin::metrics::SkinMetrics,
};

const TRS_RED: f32 = 0.15;
const TRS_RED_OFF: f32 = 0.17;
/// Exact `0.9 * TRS_MIN_BY_LEVEL[L] + 0.02` turn-off boundaries for G-01.
const G01_TRS_OFF: [f32; 4] = [0.92, 0.695, 0.515, 0.38];
const EYE_RED_PCT: f32 = 12.0;
const FEATURE_L_STAR_LIMIT: f32 = 90.0;
const FEATURE_L_STAR_OFF: f32 = 89.5;
const IRIS_CONTRAST_MIN: f32 = 0.9;
const IRIS_CONTRAST_OFF: f32 = 0.91;
const ID_DRIFT_ON: [f32; 4] = [0.015, 0.015, 0.025, 0.035];
const ID_DRIFT_OFF: [f32; 4] = [0.013, 0.013, 0.023, 0.033];
const ASYM_LIMIT_PCT: f32 = 2.0;
const ASYM_OFF_PCT: f32 = 1.7;

pub(super) fn rule_enabled(ctx: &ResolvedContext, rule: Rule) -> bool {
    ctx.rules_enabled.get(&rule).copied().unwrap_or(true)
}

pub(super) fn overridden(ctx: &ResolvedContext, key: &str, default: f32) -> f32 {
    ctx.overrides.get(key).copied().unwrap_or(default)
}

pub(super) fn cap_or_half(cap: f32) -> f32 {
    if cap > 0.0 { cap } else { 0.5 }
}

pub(super) fn l_ref_index(level_effective: u8, ctx: &ResolvedContext) -> usize {
    let level = if ctx.id == "none" {
        level_effective
    } else {
        ctx.retouch_level
    };
    usize::from(level.clamp(1, 3))
}

pub(super) fn g01_trs_limit(level_effective: u8, ctx: &ResolvedContext) -> f32 {
    0.9 * TRS_MIN_BY_LEVEL[l_ref_index(level_effective, ctx)]
}

pub(super) fn g01_smoothing_limit(ctx: &ResolvedContext) -> f32 {
    let limit = if ctx.id != "none" && ctx.smoothing_pct > 0.0 {
        (1.3 * ctx.smoothing_pct).min(70.0)
    } else {
        70.0
    };
    overridden(ctx, "G01.smoothing_pct", limit)
}

pub(super) fn g03_eye_limit(ctx: &ResolvedContext) -> f32 {
    let limit = if ctx.id == "none" {
        5.0
    } else {
        cap_or_half(ctx.liquify_max_pct.eye).min(10.0)
    };
    overridden(ctx, "G03.eye_pct", limit)
}

pub(super) fn g04_face_limit(ctx: &ResolvedContext) -> f32 {
    cap_or_half(ctx.liquify_max_pct.face)
}

pub(super) fn g05_delta_l_limit(ctx: &ResolvedContext) -> f32 {
    overridden(ctx, "G05.max_delta_l", ctx.max_delta_l)
}

pub(super) fn g06_dev_limit(ctx: &ResolvedContext) -> f32 {
    overridden(ctx, "G06.dev_deg", 12.0)
}

pub(super) fn g11_grain_limit(ctx: &ResolvedContext) -> f32 {
    overridden(ctx, "G11.grain_amount", 10.0)
}

fn g13_drift_limits(face: &FaceInputs, ctx: &ResolvedContext) -> (f32, f32) {
    let level = if ctx.id == "none" {
        face.skin.as_ref().map_or(0, |s| s.level_effective)
    } else {
        ctx.retouch_level
    };
    let idx = usize::from(level.clamp(1, 3));
    (ID_DRIFT_ON[idx], ID_DRIFT_OFF[idx])
}

fn face_warning(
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

fn image_warning(
    rule: Rule,
    severity: Severity,
    (metric, value, threshold): (&str, f32, f32),
    actions: &[Action],
) -> Warning {
    Warning {
        rule,
        severity,
        face_id: None,
        metric: metric.to_owned(),
        value,
        threshold,
        message_key: format!("common.warning.guard_{rule:?}").to_lowercase(),
        params: BTreeMap::new(),
        actions: [actions, &[Action::Why, Action::Dismiss]].concat(),
    }
}

fn take_rule(warnings: &mut Vec<Warning>, rule: Rule) -> Option<Warning> {
    warnings
        .iter()
        .position(|w| w.rule == rule)
        .map(|idx| warnings.swap_remove(idx))
}

/// Applies per-face hysteresis on top of the turn-on warnings produced by
/// `face_rules` and `feature_identity_rules`.
pub(super) fn apply_face_hysteresis(
    face: &FaceInputs,
    ctx: &ResolvedContext,
    mut turn_on: Vec<Warning>,
    prev: impl Fn(Rule) -> Option<Severity>,
) -> Vec<Warning> {
    let mut out = Vec::with_capacity(turn_on.len() + 2);
    let id = face.face_id.as_str();

    // G-02 replaces G-01 even when G-02 is held via hysteresis.
    let g02 = take_rule(&mut turn_on, Rule::G02).or_else(|| {
        (prev(Rule::G02) == Some(Severity::Red) && rule_enabled(ctx, Rule::G02))
            .then(|| face.skin.as_ref().and_then(|m| g02_hold(id, m)))
            .flatten()
    });
    let raw_g01 = take_rule(&mut turn_on, Rule::G01);
    if let Some(w) = g02 {
        out.push(w);
    } else if let Some(w) = raw_g01.or_else(|| {
        (prev(Rule::G01).is_some() && rule_enabled(ctx, Rule::G01))
            .then(|| face.skin.as_ref().and_then(|m| g01_hold(id, m, ctx)))
            .flatten()
    }) {
        out.push(w);
    }

    // G-03 (two-level: yellow / red).
    if let Some(w) = resolve_g03(
        id,
        face.liquify.as_ref(),
        ctx,
        take_rule(&mut turn_on, Rule::G03),
        prev(Rule::G03),
    ) {
        out.push(w);
    }

    // G-04 (two-level: yellow / red).
    if let Some(w) = resolve_g04(
        id,
        face.liquify.as_ref(),
        ctx,
        take_rule(&mut turn_on, Rule::G04),
        prev(Rule::G04),
    ) {
        out.push(w);
    }

    // G-05 (yellow).
    if let Some(w) = take_rule(&mut turn_on, Rule::G05).or_else(|| {
        (prev(Rule::G05).is_some() && rule_enabled(ctx, Rule::G05))
            .then(|| face.skin.as_ref().and_then(|m| g05_hold(id, m, ctx)))
            .flatten()
    }) {
        out.push(w);
    }

    // G-06 (yellow).
    if let Some(w) = take_rule(&mut turn_on, Rule::G06).or_else(|| {
        (prev(Rule::G06).is_some() && rule_enabled(ctx, Rule::G06))
            .then(|| g06_hold(face, ctx))
            .flatten()
    }) {
        out.push(w);
    }

    // G-12 (yellow).
    if let Some(w) = take_rule(&mut turn_on, Rule::G12).or_else(|| {
        (prev(Rule::G12).is_some() && rule_enabled(ctx, Rule::G12))
            .then(|| face.features.as_ref().and_then(|m| g12_hold(id, m)))
            .flatten()
    }) {
        out.push(w);
    }

    // G-13 (yellow).
    if let Some(w) = take_rule(&mut turn_on, Rule::G13).or_else(|| {
        (prev(Rule::G13).is_some() && rule_enabled(ctx, Rule::G13))
            .then(|| face.liquify.as_ref().and_then(|m| g13_hold(face, m, ctx)))
            .flatten()
    }) {
        out.push(w);
    }

    out
}

/// Applies image-level hysteresis (G-11) and session deduplication (G-09).
/// Returns the retained image warnings and the updated `seen_g09` flag.
pub(super) fn apply_image_hysteresis(
    inputs: &GuardInputs,
    ctx: &ResolvedContext,
    mut turn_on: Vec<Warning>,
    prev: impl Fn(Rule) -> Option<Severity>,
    seen_g09: bool,
) -> (Vec<Warning>, bool) {
    let mut out = Vec::with_capacity(turn_on.len() + 1);

    // G-07, G-08, G-10 have no hysteresis deadband.
    for rule in [Rule::G07, Rule::G08, Rule::G10] {
        if let Some(w) = take_rule(&mut turn_on, rule) {
            out.push(w);
        }
    }

    // G-09: allowed once per session; stays active while continuously above threshold.
    let g09_allowed = !seen_g09 || prev(Rule::G09).is_some();
    let mut next_seen_g09 = seen_g09;
    if let Some(w) = take_rule(&mut turn_on, Rule::G09)
        && g09_allowed
    {
        next_seen_g09 = true;
        out.push(w);
    }

    // G-11 (info, hysteresis -1 grain unit).
    if let Some(w) = take_rule(&mut turn_on, Rule::G11).or_else(|| {
        (prev(Rule::G11).is_some() && rule_enabled(ctx, Rule::G11))
            .then(|| g11_hold(inputs, ctx))
            .flatten()
    }) {
        out.push(w);
    }

    (out, next_seen_g09)
}

fn g01_hold(id: &str, m: &SkinMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let idx = l_ref_index(m.level_effective, ctx);
    let trs_limit = 0.9 * TRS_MIN_BY_LEVEL[idx];
    let trs_off = G01_TRS_OFF[idx];
    let smoothing = f32::from(m.smoothing_pct);
    let smoothing_limit = g01_smoothing_limit(ctx);
    let smoothing_off = (smoothing_limit - HYST_PCT).max(0.0);

    let hit = if m.trs_reliable && m.trs < trs_off {
        ("trs", m.trs, trs_limit)
    } else if smoothing > smoothing_off {
        ("smoothing_pct", smoothing, smoothing_limit)
    } else {
        return None;
    };
    let actions = [Action::Natural, Action::RestoreTexture];
    Some(face_warning(Rule::G01, Severity::Yellow, id, hit, &actions))
}

fn g02_hold(id: &str, m: &SkinMetrics) -> Option<Warning> {
    (m.trs_reliable && m.trs < TRS_RED_OFF).then(|| {
        let actions = [Action::Natural, Action::RestoreTexture];
        face_warning(
            Rule::G02,
            Severity::Red,
            id,
            ("trs", m.trs, TRS_RED),
            &actions,
        )
    })
}

fn resolve_g03(
    id: &str,
    liquify: Option<&LiquifyMetrics>,
    ctx: &ResolvedContext,
    raw: Option<Warning>,
    prev: Option<Severity>,
) -> Option<Warning> {
    if raw.as_ref().is_some_and(|w| w.severity == Severity::Red) {
        return raw;
    }
    let m = if rule_enabled(ctx, Rule::G03) {
        liquify
    } else {
        None
    };
    let make = |eye: f32, severity: Severity, threshold: f32| {
        let actions = [Action::Natural, Action::ReduceToLimit];
        let mut w = face_warning(
            Rule::G03,
            severity,
            id,
            ("eye_pct", eye, threshold),
            &actions,
        );
        let x = MessageParam::Number((eye * 10.0).round() / 10.0);
        w.params.insert("x".to_owned(), x);
        w
    };
    if prev == Some(Severity::Red)
        && let Some(m) = m
    {
        let eye = m.eye_pct[0].abs().max(m.eye_pct[1].abs());
        if eye > (EYE_RED_PCT - HYST_PCT).max(0.0) {
            return Some(make(eye, Severity::Red, EYE_RED_PCT));
        }
    }
    if raw.is_some() {
        return raw;
    }
    if prev.is_some()
        && let Some(m) = m
    {
        let eye = m.eye_pct[0].abs().max(m.eye_pct[1].abs());
        let yellow = g03_eye_limit(ctx);
        if eye > (yellow - HYST_PCT).max(0.0) {
            return Some(make(eye, Severity::Yellow, yellow));
        }
    }
    None
}

fn g04_hold_part(
    m: &LiquifyMetrics,
    ctx: &ResolvedContext,
    red: bool,
) -> Option<(&'static str, &'static str, f32, f32)> {
    let face_limit = g04_face_limit(ctx);
    // Tie order: jaw > nose > mouth > face.
    let parts = [
        ("jaw", "jaw_pct", m.jaw_pct.abs(), 8.0, 4.0),
        ("nose", "nose_width_pct", m.nose_width_pct.abs(), 10.0, 5.0),
        ("mouth", "mouth_pct", m.mouth_pct.abs(), 10.0, 5.0),
        ("face", "disp_max_pct", m.disp_max_pct, 6.0, face_limit),
    ];
    parts
        .into_iter()
        .map(|(part, metric, value, r_lim, y_lim)| {
            let lim = if red { r_lim } else { y_lim };
            (part, metric, value, lim)
        })
        .filter(|&(_, _, value, lim)| value > (lim - HYST_PCT).max(0.0))
        .reduce(|best, p| if p.2 / p.3 > best.2 / best.3 { p } else { best })
}

fn resolve_g04(
    id: &str,
    liquify: Option<&LiquifyMetrics>,
    ctx: &ResolvedContext,
    raw: Option<Warning>,
    prev: Option<Severity>,
) -> Option<Warning> {
    if raw.as_ref().is_some_and(|w| w.severity == Severity::Red) {
        return raw;
    }
    let m = if rule_enabled(ctx, Rule::G04) {
        liquify
    } else {
        None
    };
    let make = |(part, metric, value, limit): (&str, &str, f32, f32), severity: Severity| {
        let actions = [Action::Natural, Action::ReduceToLimit];
        let mut w = face_warning(Rule::G04, severity, id, (metric, value, limit), &actions);
        w.params
            .insert("part".to_owned(), MessageParam::Text(part.to_owned()));
        w
    };
    if prev == Some(Severity::Red)
        && let Some(m) = m
        && let Some(hit) = g04_hold_part(m, ctx, true)
    {
        return Some(make(hit, Severity::Red));
    }
    if raw.is_some() {
        return raw;
    }
    if prev.is_some()
        && let Some(m) = m
        && let Some(hit) = g04_hold_part(m, ctx, false)
    {
        return Some(make(hit, Severity::Yellow));
    }
    None
}

fn g05_hold(id: &str, m: &SkinMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let limit = g05_delta_l_limit(ctx);
    let hit = if m.mean_dlab[0] > (limit - HYST_DL).max(0.0) {
        ("mean_dlab", m.mean_dlab[0], limit)
    } else {
        let [before, after] = m.face_neck_de?;
        if after <= 3.5 || after - before <= 0.3 {
            return None;
        }
        ("face_neck_de", after, 4.0)
    };
    let actions = [Action::Natural, Action::ReduceToLimit];
    Some(face_warning(Rule::G05, Severity::Yellow, id, hit, &actions))
}

fn g06_hold(face: &FaceInputs, ctx: &ResolvedContext) -> Option<Warning> {
    let tone = face.skin.as_ref().and_then(|m| m.tone_preset.as_deref());
    let dev = face.skin_line_dev_deg?;
    let limit = g06_dev_limit(ctx);
    let off = (limit - HYST_DEG).max(0.0);
    (dev > off && tone.is_none_or(|t| t == "keep")).then(|| {
        face_warning(
            Rule::G06,
            Severity::Yellow,
            &face.face_id,
            ("skin_line_dev_deg", dev, limit),
            &[],
        )
    })
}

fn g11_hold(inputs: &GuardInputs, ctx: &ResolvedContext) -> Option<Warning> {
    if ctx.id != "corporate" {
        return None;
    }
    let value = f32::from(inputs.grain_amount?);
    let limit = g11_grain_limit(ctx);
    let off = (limit - 1.0).max(0.0);
    (value > off).then(|| {
        image_warning(
            Rule::G11,
            Severity::Info,
            ("grain_amount", value, limit),
            &[],
        )
    })
}

fn g12_hold(id: &str, m: &FeatureMetrics) -> Option<Warning> {
    let hit = if let Some([_, after]) = m.teeth_l_star.filter(|[_, a]| *a > FEATURE_L_STAR_OFF) {
        ("teeth_l_star", after, FEATURE_L_STAR_LIMIT)
    } else if let Some([_, after]) = m.sclera_l_star.filter(|[_, a]| *a > FEATURE_L_STAR_OFF) {
        ("sclera_l_star", after, FEATURE_L_STAR_LIMIT)
    } else {
        let ratio = m.iris_contrast_ratio.filter(|&r| r < IRIS_CONTRAST_OFF)?;
        ("iris_contrast_ratio", ratio, IRIS_CONTRAST_MIN)
    };
    let actions = [Action::Natural, Action::ReduceToLimit];
    Some(face_warning(Rule::G12, Severity::Yellow, id, hit, &actions))
}

fn g13_hold(face: &FaceInputs, m: &LiquifyMetrics, ctx: &ResolvedContext) -> Option<Warning> {
    let (limit, off) = g13_drift_limits(face, ctx);
    let hit = if m.id_drift > off {
        ("id_drift", m.id_drift, limit)
    } else if m.asym_pct > ASYM_OFF_PCT {
        ("asym_pct", m.asym_pct, ASYM_LIMIT_PCT)
    } else if m.limited.contains(&Limited::Identity) {
        ("limited", 1.0, 0.0)
    } else {
        return None;
    };
    let actions = [Action::Natural, Action::ReduceToLimit];
    Some(face_warning(
        Rule::G13,
        Severity::Yellow,
        &face.face_id,
        hit,
        &actions,
    ))
}
