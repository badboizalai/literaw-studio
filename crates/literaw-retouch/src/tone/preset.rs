//! Locked v1 preset table (`contracts/tone-presets.md` §1).

use super::TonePreset;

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
