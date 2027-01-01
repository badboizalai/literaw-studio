//! Pure guardrail engine: evaluates G-01..G-13 with hysteresis, canonical ordering,
//! session dismissal filtering, and panel meters (REQ-R06-01, -15, -18, -19, -23, -24).

use std::{cmp::Ordering, collections::HashMap};

use super::{
    FaceInputs, GuardInputs, GuardState, GuardrailEngine, MeterBars, ResolvedContext, Rule,
    Severity, Warning, face_rules, feature_identity_rules,
    hysteresis::{apply_face_hysteresis, apply_image_hysteresis},
    image_rules,
    meter::meter_for_face,
};

/// Default pure CPU implementation of [`GuardrailEngine`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultGuardrailEngine;

impl GuardrailEngine for DefaultGuardrailEngine {
    fn evaluate(
        &self,
        inputs: &GuardInputs,
        ctx: &ResolvedContext,
        state: &GuardState,
    ) -> (Vec<Warning>, GuardState) {
        let prev_active = build_lookup(&state.active);
        let dismissed_map = build_lookup(&state.dismissed);

        let mut warnings = Vec::new();

        // Evaluate image/batch rules G-07..G-11 with hysteresis and G-09 session dedup.
        let raw_image = image_rules(inputs, ctx);
        let (img_warnings, next_seen_g09) = apply_image_hysteresis(
            inputs,
            ctx,
            raw_image,
            |rule| lookup(&prev_active, rule, None),
            state.seen_g09,
        );
        warnings.extend(img_warnings);

        // Evaluate per-face rules G-01..G-06 and G-12..G-13 with hysteresis.
        for face in &inputs.faces {
            let mut raw_face = face_rules(face, ctx);
            raw_face.extend(feature_identity_rules(face, ctx));
            let face_id = face.face_id.as_str();
            let resolved = apply_face_hysteresis(face, ctx, raw_face, |rule| {
                lookup(&prev_active, rule, Some(face_id))
            });
            warnings.extend(resolved);
        }

        // Canonical order: red > yellow > info, then rule G01..G13, then None before face_id asc.
        warnings.sort_by(warning_order);

        // Record active session state before dismissal filtering (excluding one-shot batch G-10).
        let active: Vec<(Rule, Option<String>, Severity)> = warnings
            .iter()
            .filter(|w| w.rule != Rule::G10)
            .map(|w| (w.rule, w.face_id.clone(), w.severity))
            .collect();

        // Filter warnings dismissed at the current (or higher) severity in this session.
        warnings.retain(|w| !is_dismissed(&dismissed_map, w));

        let next_state = GuardState {
            active,
            dismissed: canonical_entries(&state.dismissed),
            seen_g09: next_seen_g09,
        };
        (warnings, next_state)
    }

    fn meter(&self, inputs: &FaceInputs, ctx: &ResolvedContext) -> (MeterBars, Option<f32>) {
        meter_for_face(inputs, ctx)
    }
}

/// Records a session dismissal for `(rule, face_id, severity)` in `state` (REQ-R06-19).
/// Keeps the highest dismissed severity if the same `(rule, face_id)` was already dismissed.
pub fn record_dismiss(
    state: &mut GuardState,
    rule: Rule,
    face_id: Option<String>,
    severity: Severity,
) {
    if rule == Rule::G10 {
        return;
    }
    if let Some((_, _, existing)) = state
        .dismissed
        .iter_mut()
        .find(|(r, fid, _)| *r == rule && *fid == face_id)
    {
        *existing = (*existing).max(severity);
    } else {
        state.dismissed.push((rule, face_id, severity));
    }
    state.dismissed = canonical_entries(&state.dismissed);
}

/// Dismisses a currently active warning from `state.active` at its active severity (REQ-R06-19).
/// Returns the dismissed severity, or `None` if `(rule, face_id)` is not active (or is G-10).
pub fn dismiss_active(
    state: &mut GuardState,
    rule: Rule,
    face_id: Option<&str>,
) -> Option<Severity> {
    if rule == Rule::G10 {
        return None;
    }
    let severity = state
        .active
        .iter()
        .filter(|(r, fid, _)| *r == rule && fid.as_deref() == face_id)
        .map(|(_, _, sev)| *sev)
        .max()?;
    record_dismiss(state, rule, face_id.map(str::to_owned), severity);
    Some(severity)
}

fn warning_order(a: &Warning, b: &Warning) -> Ordering {
    b.severity
        .cmp(&a.severity)
        .then_with(|| a.rule.cmp(&b.rule))
        .then_with(|| a.face_id.cmp(&b.face_id))
}

fn build_lookup(
    entries: &[(Rule, Option<String>, Severity)],
) -> HashMap<(Rule, Option<&str>), Severity> {
    let mut map = HashMap::with_capacity(entries.len());
    for (rule, face_id, severity) in entries {
        map.entry((*rule, face_id.as_deref()))
            .and_modify(|s: &mut Severity| *s = (*s).max(*severity))
            .or_insert(*severity);
    }
    map
}

fn lookup(
    map: &HashMap<(Rule, Option<&str>), Severity>,
    rule: Rule,
    face_id: Option<&str>,
) -> Option<Severity> {
    map.get(&(rule, face_id)).copied()
}

fn is_dismissed(map: &HashMap<(Rule, Option<&str>), Severity>, warning: &Warning) -> bool {
    if warning.rule == Rule::G10 {
        return false;
    }
    lookup(map, warning.rule, warning.face_id.as_deref())
        .is_some_and(|dismissed_sev| warning.severity <= dismissed_sev)
}

fn canonical_entries(
    entries: &[(Rule, Option<String>, Severity)],
) -> Vec<(Rule, Option<String>, Severity)> {
    let mut out = entries.to_vec();
    out.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| b.2.cmp(&a.2))
    });
    out.dedup_by(|later, earlier| later.0 == earlier.0 && later.1 == earlier.1);
    out
}
