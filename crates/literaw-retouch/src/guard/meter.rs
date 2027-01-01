//! Panel meter bars, `plastic` score and effective level
//! (REQ-R06-23, AC-R06-14, `guardrail-rules.md` §6).

use serde::{Deserialize, Serialize};

use super::{
    FaceInputs, GuardInputs, MeterBars, ResolvedContext,
    hysteresis::{
        g01_smoothing_limit, g01_trs_limit, g03_eye_limit, g04_face_limit, g05_delta_l_limit,
        g06_dev_limit,
    },
};
use crate::skin::metrics::SkinMetrics;

/// Finite ratio reported in the overdone zone when a denominator (e.g. `TRS == 0`) is zero.
const ZERO_DENOM_OVERDONE_RATIO: f32 = 100.0;
const FEATURE_L_STAR_LIMIT: f32 = 90.0;

/// Textual zone of one meter bar (`guardrail-rules.md` §6, SPEC-R06 §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeterZone {
    /// `r < 0.8` ("Tự nhiên").
    Natural,
    /// `0.8 <= r <= 1.0` ("Ranh giới").
    Borderline,
    /// `r > 1.0` ("Quá tay").
    Overdone,
    /// Missing metrics ("Thiếu dữ liệu").
    Unavailable,
}

impl MeterZone {
    /// Classifies a meter ratio into its textual zone.
    #[must_use]
    pub fn from_ratio(ratio: Option<f32>) -> Self {
        match ratio {
            Some(r) if r.is_finite() => {
                if r < 0.8 {
                    Self::Natural
                } else if r <= 1.0 {
                    Self::Borderline
                } else {
                    Self::Overdone
                }
            }
            _ => Self::Unavailable,
        }
    }

    /// i18n key under `common.guard.meter.*` (SPEC-R06 §6.2).
    #[must_use]
    pub const fn i18n_key(self) -> &'static str {
        match self {
            Self::Natural => "common.guard.meter.natural",
            Self::Borderline => "common.guard.meter.borderline",
            Self::Overdone => "common.guard.meter.overdone",
            Self::Unavailable => "common.guard.meter.unavailable",
        }
    }
}

/// Computes `plastic` in `[0, 1]` from one face's [`SkinMetrics`] (`guardrail-rules.md` §6).
/// When `trs_reliable` is false, the remaining two components are renormalized (0.5 each).
#[must_use]
pub fn plastic_score(skin: &SkinMetrics) -> f32 {
    let raw = if skin.trs_reliable {
        0.5 * (1.0 - skin.trs)
            + 0.25 * (1.0 - skin.entropy_ratio)
            + 0.25 * (1.0 - skin.chroma_var_ratio)
    } else {
        0.5 * (1.0 - skin.entropy_ratio) + 0.5 * (1.0 - skin.chroma_var_ratio)
    };
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Maximum `level_effective` across all faces, or `0` when no face has skin metrics (REQ-R06-23).
#[must_use]
pub fn effective_level(inputs: &GuardInputs) -> u8 {
    inputs
        .faces
        .iter()
        .filter_map(|f| f.skin.as_ref().map(|s| s.level_effective))
        .max()
        .unwrap_or(0)
}

/// Computes the four panel meter bars and `plastic` score for one face (`guardrail-rules.md` §6).
#[must_use]
pub fn meter_for_face(face: &FaceInputs, ctx: &ResolvedContext) -> (MeterBars, Option<f32>) {
    let bars = MeterBars {
        skin: skin_bar(face, ctx),
        shape: shape_bar(face, ctx),
        color: color_bar(face, ctx),
        features: features_bar(face),
    };
    let plastic = face.skin.as_ref().map(plastic_score);
    (bars, plastic)
}

fn finite_ratio(numerator: f32, denominator: f32) -> f32 {
    if !numerator.is_finite() || numerator <= 0.0 {
        return 0.0;
    }
    if denominator > 0.0 {
        let ratio = numerator / denominator;
        if ratio.is_finite() {
            ratio.min(ZERO_DENOM_OVERDONE_RATIO)
        } else {
            ZERO_DENOM_OVERDONE_RATIO
        }
    } else {
        ZERO_DENOM_OVERDONE_RATIO
    }
}

fn skin_bar(face: &FaceInputs, ctx: &ResolvedContext) -> Option<f32> {
    let m = face.skin.as_ref()?;
    let smoothing_limit = g01_smoothing_limit(ctx);
    let smooth_ratio = finite_ratio(f32::from(m.smoothing_pct), smoothing_limit);
    let mut best = smooth_ratio;
    if m.trs_reliable {
        let trs_limit = g01_trs_limit(m.level_effective, ctx);
        let trs_ratio = finite_ratio(trs_limit, m.trs);
        best = best.max(trs_ratio);
    }
    Some(best)
}

fn shape_bar(face: &FaceInputs, ctx: &ResolvedContext) -> Option<f32> {
    let m = face.liquify.as_ref()?;
    let eye_max = m.eye_pct[0].abs().max(m.eye_pct[1].abs());
    let t_y = g03_eye_limit(ctx);
    let t_f = g04_face_limit(ctx);
    let ratios = [
        finite_ratio(eye_max, t_y),
        finite_ratio(m.disp_max_pct, t_f),
        finite_ratio(m.jaw_pct.abs(), 4.0),
        finite_ratio(m.nose_width_pct.abs(), 5.0),
        finite_ratio(m.mouth_pct.abs(), 5.0),
    ];
    ratios.into_iter().reduce(f32::max)
}

fn color_bar(face: &FaceInputs, ctx: &ResolvedContext) -> Option<f32> {
    let mut best: Option<f32> = None;
    let mut include = |val: f32| {
        best = Some(best.map_or(val, |cur| cur.max(val)));
    };
    if let Some(m) = face.skin.as_ref() {
        let t_l = g05_delta_l_limit(ctx);
        include(finite_ratio(m.mean_dlab[0], t_l));
        if let Some([_, after]) = m.face_neck_de {
            include(finite_ratio(after, 4.0));
        }
    }
    if let Some(dev) = face.skin_line_dev_deg {
        let t_deg = g06_dev_limit(ctx);
        include(finite_ratio(dev, t_deg));
    }
    best
}

fn features_bar(face: &FaceInputs) -> Option<f32> {
    let m = face.features.as_ref()?;
    let teeth = m
        .teeth_l_star
        .map(|[_, after]| finite_ratio(after, FEATURE_L_STAR_LIMIT));
    let sclera = m
        .sclera_l_star
        .map(|[_, after]| finite_ratio(after, FEATURE_L_STAR_LIMIT));
    match (teeth, sclera) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    }
}
