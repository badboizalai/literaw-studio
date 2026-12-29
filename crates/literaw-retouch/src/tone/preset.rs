//! Locked v1 preset table (`contracts/tone-presets.md` §1).

use literaw_ai::parsing::smoothstep;

use super::{TonePreset, caps::C_FLOOR_OK};

/// Version of the v1 table and its implementation; part of the render cache key.
/// Changing a number needs a CHG and a bump.
pub const IMPL_VERSION: u32 = 1;

/// One preset row at `amount` 100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetDef {
    /// ΔL in Oklab×100 at L = 0.70.
    pub dl_x100: f32,
    /// Oklab hue shift in degrees.
    pub dh_deg: f32,
    /// Chroma factor.
    pub kappa: f32,
    /// Highlight softening above the face q90.
    pub highlight_soft: f32,
}

const fn row(dl_x100: f32, dh_deg: f32, kappa: f32, highlight_soft: f32) -> PresetDef {
    PresetDef {
        dl_x100,
        dh_deg,
        kappa,
        highlight_soft,
    }
}

/// Rows in [`TonePreset`] declaration order.
pub const TABLE: [PresetDef; 5] = [
    row(0.0, 0.0, 1.00, 0.0),  // keep
    row(4.0, -4.0, 0.88, 0.0), // cool_white
    row(3.0, 1.0, 0.95, 0.0),  // warm_white
    row(2.0, 2.0, 0.88, 0.30), // cream
    row(-1.0, 3.0, 1.08, 0.0), // honey
];

/// The v1 row of `preset`.
#[must_use]
pub const fn preset_def(preset: TonePreset) -> PresetDef {
    TABLE[preset as usize]
}

/// Builds the v1 Oklab LCh candidate before q90 softening and Lab D50 caps.
/// Hue is in degrees, and both weight and Amount are normalized to `[0, 1]`.
#[must_use]
#[allow(clippy::many_single_char_names)] // Oklab LCh and the contract's w, A and p
pub fn apply_tone_lch(l: f32, c: f32, h_deg: f32, w: f32, a: f32, p: PresetDef) -> (f32, f32, f32) {
    let strength = a * w;
    if strength == 0.0 || p == preset_def(TonePreset::Keep) {
        return (l, c, h_deg);
    }
    let candidate_l = l * (1.0 + strength * p.dl_x100 / 70.0);
    let next_l = if candidate_l > l {
        l + (candidate_l - l) * (1.0 - smoothstep(0.95, 1.0, l))
    } else {
        candidate_l
    };
    let next_c = (c * (1.0 + strength * (p.kappa - 1.0))).max(c.min(C_FLOOR_OK));
    (next_l, next_c, h_deg + strength * p.dh_deg)
}

/// Compresses the preset candidate's lightness above the face's Oklab q90.
#[must_use]
pub fn soften_highlight(lightness: f32, q90: f32, strength: f32, amount: f32, weight: f32) -> f32 {
    let compression = strength * amount * weight;
    if lightness > q90 && compression > 0.0 {
        q90 + (lightness - q90) * (1.0 - compression)
    } else {
        lightness
    }
}
