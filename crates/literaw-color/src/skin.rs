//! Skin protection weight — CPU reference (SPEC-P08 REQ-P08-09, plan §2.7, DEC-037/058).
//! The GPU twin is `literaw-gpu/shaders/color/skin.wgsl`.

// f64 math narrowed to the pipeline's f32 is the intent here.
#![allow(clippy::cast_possible_truncation)]

use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::curvespace::perceptual_luma;
use crate::drt::DRT_V1;
use crate::measure::Mt0;

/// DEC-037(2) band and gates (hue in degrees of CIELAB D50).
pub struct SkinBandConsts;

impl SkinBandConsts {
    /// Lower hue edge.
    pub const H_LO: f32 = 20.0;
    /// Hue of weight 1.
    pub const H_PEAK: f32 = 48.0;
    /// Upper hue edge.
    pub const H_HI: f32 = 75.0;
    /// Chroma fade-in.
    pub const C_GATE: (f32, f32) = (4.0, 8.0);
    /// Chroma fade-out.
    pub const C_FADE: (f32, f32) = (45.0, 60.0);
    /// Perceptual-luma fade-in.
    pub const LP_GATE_LO: (f32, f32) = (0.05, 0.12);
    /// Perceptual-luma fade-out.
    pub const LP_GATE_HI: (f32, f32) = (0.97, 1.0);
    /// Luminance the input is normalized to before Lab.
    pub const Y_NORM: f32 = 0.18;
}

/// Below this luminance there is no chromaticity to protect.
const Y_MIN: f64 = 1e-6;

/// Built once; `None` cannot happen for the fixed white points and would mean "protect nothing".
static LAB_D50: LazyLock<Option<Mt0>> = LazyLock::new(|| Mt0::new().ok());

/// Hermite smoothstep.
fn ss((e0, e1): (f32, f32), t: f64) -> f64 {
    let x = ((t - f64::from(e0)) / f64::from(e1 - e0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Skin weight in `[0, 1]` of a linear Rec.2020 working value, times the optional AI mask.
///
/// Depends only on chromaticity (the input is normalized to Y = 0.18) except for the
/// perceptual-luma gate. Non-finite channels act as 0.
pub fn protect_weight(x_working: [f32; 3], mask_ai: Option<f32>) -> f32 {
    use SkinBandConsts as K;
    let x = x_working.map(|c| if c.is_finite() { c } else { 0.0 });
    let y = 0.2627 * f64::from(x[0]) + 0.6780 * f64::from(x[1]) + 0.0593 * f64::from(x[2]);
    let Some(mt0) = LAB_D50.as_ref().filter(|_| y > Y_MIN) else {
        return 0.0;
    };
    let lab = mt0.lab(x, (f64::from(K::Y_NORM) / y) as f32);
    let c = lab[1].hypot(lab[2]);
    let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
    let (lo, peak, hi) = (f64::from(K::H_LO), f64::from(K::H_PEAK), f64::from(K::H_HI));
    if h <= lo || h >= hi {
        return 0.0;
    }
    let wh = if h < peak {
        0.5 * (1.0 - (PI * (h - lo) / (peak - lo)).cos())
    } else {
        0.5 * (1.0 + (PI * (h - peak) / (hi - peak)).cos())
    };
    let wc = ss(K::C_GATE, c) * (1.0 - ss(K::C_FADE, c));
    let lp = f64::from(perceptual_luma(&DRT_V1, x));
    let wl = ss(K::LP_GATE_LO, lp) * (1.0 - ss(K::LP_GATE_HI, lp));
    // NaN mask counts as 0 (`f32::clamp` would propagate it).
    let mask = mask_ai.map_or(1.0, |m| {
        if m.is_nan() {
            0.0
        } else {
            f64::from(m.clamp(0.0, 1.0))
        }
    });
    (wh * wc * wl * mask) as f32
}
