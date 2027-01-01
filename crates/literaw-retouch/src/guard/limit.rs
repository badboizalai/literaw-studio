//! Limit proposed retouch layers by source (REQ-R06-20, guardrail-rules §7).

use thiserror::Error;

use super::{ContextDefaults, LimitItem, LimitReport, LimitSource, ResolvedContext, defaults_for};
use crate::{
    blemish::{BlemishKind, BlemishLayerParams, DarkCircleParams, R02Defaults},
    features::{AUTO_CAP, EyeEnhanceParams, TeethWhitenParams},
    liquify::{Caps, LEVEL_CAPS, LiquifyFaceParams, LiquifyMetrics, ScaleError, scale_to_caps},
    skin::{self, SkinSmoothParams},
    tone::{self, ToneLayer, TonePreset},
};

const LEVEL_CAP: &str = "common.guard.limit.reason_level_cap";
const CONTEXT_CAP: &str = "common.guard.limit.reason_context_cap";
const LIQUIFY_CAP: &str = "common.guard.limit.reason_liquify_cap";

/// Validated R01–R05 parameters eligible for automatic limiting.
#[derive(Debug, Clone, PartialEq)]
pub enum LimitParams {
    SkinSmooth(SkinSmoothParams),
    /// Newly proposed automatic blemish selections. Callers keep saved manual edits separately.
    Blemish(BlemishLayerParams),
    DarkCircle(DarkCircleParams),
    Tone(ToneLayer),
    EyeEnhance(EyeEnhanceParams),
    TeethWhiten(TeethWhitenParams),
    LiquifyFace(LiquifyFaceParams),
}

/// Parameters to write into a destination layer. The caller keeps the layer envelope and masks.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposedLayer {
    /// Index in the destination `/retouch/layers` array, used in the report.
    pub index: usize,
    pub face_id: Option<String>,
    pub params: LimitParams,
}

#[derive(Debug, Error)]
pub enum LimitError {
    #[error("liquify is unavailable for auto and preset proposals")]
    LiquifySource,
    #[error("destination face and liquify measurements are required")]
    MissingLiquifyMeasurements,
    #[error(transparent)]
    LiquifyScale(#[from] ScaleError),
}

/// Measures R05 candidate sliders in the destination geometry after R05's safety guard.
pub type LiquifyMeasure<'a> = dyn Fn(&str, &LiquifyFaceParams) -> LiquifyMetrics + 'a;

/// Limit automatic proposals in their original order and report changed integer strengths and
/// selections. A preset supplies the expanded proposal after Amount. A sync caller supplies
/// liquify only after explicit confirmation and the U08 one-face checks. Natural operates on
/// the supplied layers. A zero strength lets callers omit inactive layers when creating them.
///
/// R03's rendered ΔL* cap remains part of the tone effect (`defaults_for(ctx).tone_max_delta_l`).
///
/// # Errors
/// Rejects liquify in auto/preset proposals or if the destination face or R05 measurement
/// callback is missing. Propagates R05 scaling errors.
pub fn limit(
    source: LimitSource,
    mut requested: Vec<ProposedLayer>,
    ctx: &ResolvedContext,
    measure_liquify: Option<&LiquifyMeasure<'_>>,
) -> Result<(Vec<ProposedLayer>, LimitReport), LimitError> {
    let mut report = LimitReport {
        source,
        items: Vec::new(),
    };
    if source == LimitSource::Manual {
        return Ok((requested, report));
    }

    let natural = source == LimitSource::Natural;
    let defaults = defaults_for(ctx);
    let level = usize::from(ctx.retouch_level.min(3));
    let corporate = ctx.id == "corporate";
    let feature_level = if corporate { level.min(1) } else { level };
    let [brighten, vessel, detail, teeth] = if natural {
        let (eyes, teeth) = defaults.eyes_teeth.unwrap_or_default();
        [eyes.brighten, eyes.vessel, eyes.detail, teeth.amount]
    } else {
        AUTO_CAP[feature_level]
    };
    let feature_reason = if feature_level < level {
        CONTEXT_CAP
    } else {
        LEVEL_CAP
    };

    for layer in &mut requested {
        let mut changes = LayerChanges {
            items: &mut report.items,
            index: layer.index,
            face_id: layer.face_id.as_deref(),
            natural,
        };
        match &mut layer.params {
            LimitParams::SkinSmooth(p) => {
                limit_skin(p, defaults.skin.as_ref(), level, &mut changes);
            }
            LimitParams::Blemish(p) => {
                limit_blemish(p, defaults.blemish.as_ref(), ctx, &mut changes);
            }
            LimitParams::DarkCircle(p) => {
                let cap = defaults
                    .blemish
                    .as_ref()
                    .and_then(|p| p.dark_circle)
                    .unwrap_or(0);
                let reason = if level >= 2 && matches!(ctx.id.as_str(), "elderly" | "newborn") {
                    CONTEXT_CAP
                } else {
                    LEVEL_CAP
                };
                changes.strength("amount", &mut p.amount, cap, reason);
            }
            LimitParams::Tone(p) => limit_tone(p, &defaults, ctx, &mut changes),
            LimitParams::EyeEnhance(p) => {
                for (field, value, cap) in [
                    ("brighten", &mut p.brighten, brighten),
                    ("vessel", &mut p.vessel, vessel),
                    ("detail", &mut p.detail, detail),
                ] {
                    changes.strength(field, value, cap, feature_reason);
                }
            }
            LimitParams::TeethWhiten(p) => {
                changes.strength("amount", &mut p.amount, teeth, feature_reason);
            }
            LimitParams::LiquifyFace(p) => {
                if matches!(source, LimitSource::Auto | LimitSource::Preset) {
                    return Err(LimitError::LiquifySource);
                }
                limit_liquify(p, ctx, level, measure_liquify, &mut changes)?;
            }
        }
    }
    Ok((requested, report))
}

fn limit_skin(
    params: &mut SkinSmoothParams,
    default: Option<&SkinSmoothParams>,
    level: usize,
    changes: &mut LayerChanges<'_>,
) {
    let amount = default.map_or(0, |p| p.amount);
    let reason = if amount < skin::LEVEL_CAP[level] {
        CONTEXT_CAP
    } else {
        LEVEL_CAP
    };
    changes.strength("amount", &mut params.amount, amount, reason);
    changes.strength(
        "dnb",
        &mut params.dnb,
        default.map_or(0, |p| p.dnb),
        LEVEL_CAP,
    );
    if let Some(default) = default.filter(|_| changes.natural) {
        for (field, value, target) in [
            ("texture", &mut params.texture, default.texture),
            ("fs_low", &mut params.fs_low, default.fs_low),
            ("fs_high", &mut params.fs_high, default.fs_high),
            ("dnb_burn", &mut params.dnb_burn, default.dnb_burn),
            ("dnb_contour", &mut params.dnb_contour, default.dnb_contour),
        ] {
            changes.set(field, value, target, CONTEXT_CAP);
        }
        params.mode = default.mode;
        params.fs_radius = default.fs_radius;
        params.dnb_scale = default.dnb_scale;
    }
}

fn limit_blemish(
    params: &mut BlemishLayerParams,
    defaults: Option<&R02Defaults>,
    ctx: &ResolvedContext,
    changes: &mut LayerChanges<'_>,
) {
    let Some(defaults) = defaults else {
        let reason = if ctx.retouch_level > 0 && ctx.id == "newborn" {
            CONTEXT_CAP
        } else {
            LEVEL_CAP
        };
        changes.strength("amount", &mut params.amount, 0, reason);
        return;
    };
    for (index, spot) in params.spots.iter_mut().enumerate() {
        if spot.selected && !defaults.kinds.contains(&spot.kind) {
            let reason = if ctx.retouch_level >= 2
                && matches!(ctx.id.as_str(), "mens" | "corporate")
                && spot.kind == BlemishKind::DarkSpot
            {
                CONTEXT_CAP
            } else {
                LEVEL_CAP
            };
            changes.set(
                &format!("spots/{index}/selected"),
                &mut spot.selected,
                false,
                reason,
            );
        }
    }
}

fn limit_tone(
    params: &mut ToneLayer,
    defaults: &ContextDefaults,
    ctx: &ResolvedContext,
    changes: &mut LayerChanges<'_>,
) {
    let natural = changes.natural;
    let level = ctx.retouch_level;
    match params {
        ToneLayer::Even(p) => {
            let default = defaults.tone.even.as_ref();
            let reason = if (level >= 2 && ctx.id == "newborn")
                || (level == 3 && matches!(ctx.id.as_str(), "elderly" | "mens"))
            {
                CONTEXT_CAP
            } else {
                LEVEL_CAP
            };
            changes.strength(
                "amount",
                &mut p.amount,
                default.map_or(0, |p| p.amount),
                reason,
            );
            if natural || default.is_none() {
                changes.set("body_match", &mut p.body_match, 0, reason);
            }
            if let Some(default) = default.filter(|_| natural) {
                changes.set("keep_flush", &mut p.keep_flush, default.keep_flush, reason);
            }
        }
        ToneLayer::Redness(p) => {
            let default = defaults.tone.redness.as_ref();
            let reason = if level >= 2 && ctx.id == "newborn" {
                CONTEXT_CAP
            } else {
                LEVEL_CAP
            };
            changes.strength(
                "amount",
                &mut p.amount,
                default.map_or(0, |p| p.amount),
                reason,
            );
            if let Some(default) = default.filter(|_| natural) {
                changes.set("keep_flush", &mut p.keep_flush, default.keep_flush, reason);
            }
        }
        ToneLayer::Tone(p) => {
            let cap = tone::level_defaults(ctx.retouch_level, Some(&ctx.id), Some(p.preset))
                .tone
                .map_or(0, |p| p.amount);
            let reason = if level >= 2 && matches!(ctx.id.as_str(), "corporate" | "newborn") {
                CONTEXT_CAP
            } else {
                LEVEL_CAP
            };
            changes.strength(
                "amount",
                &mut p.amount,
                if natural { 0 } else { cap },
                reason,
            );
            if natural {
                p.preset = TonePreset::Keep;
            }
        }
    }
}

fn limit_liquify(
    params: &mut LiquifyFaceParams,
    ctx: &ResolvedContext,
    level: usize,
    measure: Option<&LiquifyMeasure<'_>>,
    changes: &mut LayerChanges<'_>,
) -> Result<(), LimitError> {
    let (Some(measure), Some(face_id)) = (measure, changes.face_id) else {
        return Err(LimitError::MissingLiquifyMeasurements);
    };
    let caps = Caps {
        disp_max_pct: Some(ctx.liquify_max_pct.face),
        eye_pct: Some(ctx.liquify_max_pct.eye),
        id_drift: Some(LEVEL_CAPS[level][2]),
        ..Caps::default()
    };
    let after = scale_to_caps(params, &caps, |p| measure(face_id, p))?.after;
    for (field, current, applied) in [
        ("eye_size", &mut params.eye_size, after.eye_size),
        ("eye_distance", &mut params.eye_distance, after.eye_distance),
        ("face_width", &mut params.face_width, after.face_width),
        ("jaw_vline", &mut params.jaw_vline, after.jaw_vline),
        ("chin", &mut params.chin, after.chin),
        ("nose_width", &mut params.nose_width, after.nose_width),
        ("nose_length", &mut params.nose_length, after.nose_length),
        ("mouth_size", &mut params.mouth_size, after.mouth_size),
        ("smile", &mut params.smile, after.smile),
    ] {
        changes.set(field, current, applied, LIQUIFY_CAP);
    }
    Ok(())
}

struct LayerChanges<'a> {
    items: &'a mut Vec<LimitItem>,
    index: usize,
    face_id: Option<&'a str>,
    natural: bool,
}

impl LayerChanges<'_> {
    fn strength(&mut self, field: &str, value: &mut u8, limit: u8, reason: &str) {
        let applied = if self.natural {
            limit
        } else {
            (*value).min(limit)
        };
        self.set(field, value, applied, reason);
    }

    fn set<T: Copy + Into<i32>>(&mut self, field: &str, value: &mut T, applied: T, reason: &str) {
        if (*value).into() != applied.into() {
            self.items.push(LimitItem {
                face_id: self.face_id.map(str::to_owned),
                path: format!("/retouch/layers/{}/params/{field}", self.index),
                requested: (*value).into(),
                applied: applied.into(),
                reason_key: reason.to_owned(),
                rule: None,
            });
            *value = applied;
        }
    }
}
