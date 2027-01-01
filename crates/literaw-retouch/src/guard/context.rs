//! Context Profile resolution and automatic defaults
//! (REQ-R06-21, REQ-R06-22, `contracts/context-defaults.md`).

use std::collections::BTreeMap;

use serde_json::Value;

use super::{LiquifyCtxCaps, ResolvedContext, Rule};
use crate::{
    blemish::{self, R02Defaults},
    features::{self, EyeEnhanceParams, TeethWhitenParams},
    liquify::LEVEL_CAPS,
    skin::{self, SkinSmoothParams},
    tone::{self, LevelLayers},
};

const PROFILE_IDS: [&str; 15] = [
    "wedding",
    "prewedding",
    "graduation",
    "corporate",
    "beauty_ad",
    "fashion",
    "street",
    "travel",
    "food",
    "product",
    "newborn",
    "elderly",
    "mens",
    "aodai",
    "night_neon",
];

/// System overrides for the adjustable thresholds of `guardrail-rules.md` §2, with ranges.
// shortcut: the contract names only `G10.min_images` and gives no ranges; the other keys
// and all ranges are chosen here. Move them into the contract with the next R06 CHG.
const OVERRIDES: [(&str, f32, f32); 6] = [
    ("G01.smoothing_pct", 0.0, 70.0),
    ("G03.eye_pct", 0.5, 10.0),
    ("G05.max_delta_l", 2.0, 12.0),
    ("G06.dev_deg", 1.0, 180.0),
    ("G10.min_images", 1.0, 10_000.0),
    ("G11.grain_amount", 0.0, 100.0),
];

/// Result of [`resolve`].
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    pub context: ResolvedContext,
    /// Rejected or clamped entries. When not zero the session shows
    /// `common.guard.info_context_invalid` once.
    pub invalid_fields: u32,
}

/// Counts and logs data faults. Only static codes are logged.
struct Faults(u32);

impl Faults {
    fn report(&mut self, field: &'static str, reason: &'static str) {
        self.0 += 1;
        tracing::warn!(field, reason, "context profile data repaired");
    }

    /// A finite number clamped to `min..=max`; `None` means keep the fallback.
    fn number(
        &mut self,
        value: Option<&Value>,
        field: &'static str,
        min: f32,
        max: f32,
    ) -> Option<f32> {
        let Some(value) = value else {
            self.report(field, "missing");
            return None;
        };
        let Some(number) = value.as_f64() else {
            self.report(field, "type");
            return None;
        };
        #[allow(clippy::cast_possible_truncation)] // out of range is clamped below
        let number = number as f32;
        let clamped = number.clamp(min, max);
        #[allow(clippy::float_cmp)] // exact: only a changed value is a fault
        if clamped != number {
            self.report(field, "range");
        }
        Some(clamped)
    }

    /// An integer 0..=3.
    fn step(&mut self, value: Option<&Value>, field: &'static str) -> Option<u8> {
        if value.is_some_and(Value::is_f64) {
            self.report(field, "type");
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=3
        self.number(value, field, 0.0, 3.0).map(|n| n as u8)
    }
}

/// The `none` fallback for the level (0..=3) of the current operation.
fn none(level: u8) -> ResolvedContext {
    let [face, eye, _] = LEVEL_CAPS[usize::from(level)];
    ResolvedContext {
        id: "none".to_owned(),
        retouch_level: level,
        smoothing_pct: f32::from(skin::LEVEL_CAP[usize::from(level)]),
        liquify_max_pct: LiquifyCtxCaps {
            face,
            eye,
            body: 0.0,
        },
        max_delta_l: 8.0,
        grain_level: 0,
        rules_enabled: Rule::ALL
            .into_iter()
            .map(|r| {
                let off = matches!(r, Rule::G07 | Rule::G09 | Rule::G10 | Rule::G11);
                (r, !off)
            })
            .collect(),
        overrides: BTreeMap::new(),
    }
}

/// Resolves the `retouch` object of the L04 profile `id`. Bad data is clamped or
/// replaced by the `none` value of `operation_level` (default 1). Unknown ids give `none`.
#[must_use]
pub fn resolve(id: &str, retouch: Option<&Value>, operation_level: Option<u8>) -> Resolution {
    let mut context = none(operation_level.unwrap_or(1).min(3));
    let mut faults = Faults(0);
    if PROFILE_IDS.contains(&id) {
        id.clone_into(&mut context.id);
        context.rules_enabled.values_mut().for_each(|on| *on = true);
        match retouch.filter(|v| v.is_object()) {
            Some(data) => apply(&mut context, data, &mut faults),
            None => faults.report("retouch", "missing"),
        }
    } else if id != "none" {
        faults.report("id", "unknown");
    }
    Resolution {
        context,
        invalid_fields: faults.0,
    }
}

fn apply(ctx: &mut ResolvedContext, data: &Value, faults: &mut Faults) {
    let field = "retouch_level_default";
    if let Some(v) = faults.step(data.get(field), field) {
        ctx.retouch_level = v;
    }
    let field = "default_smoothing_pct";
    if let Some(v) = faults.number(data.get(field), field, 0.0, 70.0) {
        ctx.smoothing_pct = v;
    }
    let caps = data.get("liquify_max_pct");
    let part = |name| caps.and_then(|c| c.get(name));
    let max = &mut ctx.liquify_max_pct;
    if let Some(v) = faults.number(part("face"), "liquify_max_pct.face", 0.0, 6.0) {
        max.face = v;
    }
    if let Some(v) = faults.number(part("eye"), "liquify_max_pct.eye", 0.0, 15.0) {
        max.eye = v;
    }
    if let Some(v) = faults.number(part("body"), "liquify_max_pct.body", 0.0, 6.0) {
        max.body = v;
    }
    if let Some(v) = faults.step(data.get("grain_level"), "grain_level") {
        ctx.grain_level = v;
    }
    if let Some(v) = faults.number(data.get("max_delta_L"), "max_delta_L", 2.0, 12.0) {
        ctx.max_delta_l = v;
    }

    // Both maps are optional in the L04 schema.
    if let Some(value) = data.get("guard_rules") {
        match value.as_object() {
            Some(rules) => {
                for (key, on) in rules {
                    let rule = Rule::ALL.into_iter().find(|r| format!("{r:?}") == *key);
                    match (rule, on.as_bool()) {
                        (Some(rule), Some(on)) => {
                            ctx.rules_enabled.insert(rule, on);
                        }
                        (None, _) => faults.report("guard_rules", "unknown"),
                        (_, None) => faults.report("guard_rules", "type"),
                    }
                }
            }
            None => faults.report("guard_rules", "type"),
        }
    }
    if let Some(value) = data.get("guard_overrides") {
        match value.as_object() {
            Some(overrides) => {
                for (key, value) in overrides {
                    let Some(&(name, min, max)) = OVERRIDES.iter().find(|o| o.0 == key) else {
                        faults.report("guard_overrides", "unknown");
                        continue;
                    };
                    if let Some(v) = faults.number(Some(value), name, min, max) {
                        ctx.overrides.insert(name.to_owned(), v);
                    }
                }
            }
            None => faults.report("guard_overrides", "type"),
        }
    }
}

/// Automatic parameters of `ret_apply_auto` (`context-defaults.md` §3). R05 is never
/// applied automatically and L03 grain is read only, so neither appears here.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextDefaults {
    /// R01; `None` = no layer.
    pub skin: Option<SkinSmoothParams>,
    /// R02
    pub blemish: Option<R02Defaults>,
    /// R03 with tone `keep`.
    pub tone: LevelLayers,
    /// Cap of the R03 tone effect (DEC-076).
    pub tone_max_delta_l: f32,
    /// R04
    pub eyes_teeth: Option<(EyeEnhanceParams, TeethWhitenParams)>,
}

/// Defaults of R01–R04 for a resolved context.
#[must_use]
pub fn defaults_for(ctx: &ResolvedContext) -> ContextDefaults {
    let (level, id) = (ctx.retouch_level, ctx.id.as_str());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // toward zero
    let smoothing = ctx.smoothing_pct as u8;
    let feature_level = if id == "corporate" {
        level.min(1)
    } else {
        level
    };
    ContextDefaults {
        skin: skin::level_defaults(level, Some(smoothing)),
        blemish: blemish::level_defaults(level, Some(id)),
        tone: tone::level_defaults(level, Some(id), None),
        tone_max_delta_l: ctx.max_delta_l.min(6.0),
        eyes_teeth: features::level_defaults(feature_level),
    }
}
