//! Defaults per retouch level (REQ-R01-08, spec §6.1).

use super::{DnbScale, SkinMode, SkinSmoothParams};

/// Maximum automatic `amount` per retouch level 0–3.
pub const LEVEL_CAP: [u8; 4] = [0, 20, 35, 50];
/// Minimum texture retention score per retouch level 0–3 (REQ-R01-09).
pub const TRS_MIN: [f32; 4] = [1.00, 0.75, 0.55, 0.40];

impl Default for SkinSmoothParams {
    /// Level 2.
    fn default() -> Self {
        Self {
            mode: SkinMode::Highpass,
            amount: LEVEL_CAP[2],
            texture: 70,
            dnb: 30,
            fs_low: 80,
            fs_high: 60,
            fs_radius: 1.0,
            dnb_scale: DnbScale::Medium,
            dnb_burn: 70,
            dnb_contour: 50,
        }
    }
}

/// Layer defaults for `level`; `None` for level 0 (no layer) and unknown levels.
/// `ctx_smoothing_pct` is the profile's `default_smoothing_pct`, capped by the level.
#[must_use]
pub fn level_defaults(level: u8, ctx_smoothing_pct: Option<u8>) -> Option<SkinSmoothParams> {
    let (mode, texture, dnb) = match level {
        1 => (SkinMode::Highpass, 85, 0),
        2 => (SkinMode::Highpass, 70, 30),
        3 => (SkinMode::Freqsep, 55, 50),
        _ => return None,
    };
    let cap = LEVEL_CAP[usize::from(level)];
    Some(SkinSmoothParams {
        mode,
        amount: ctx_smoothing_pct.map_or(cap, |pct| pct.min(cap)),
        texture,
        dnb,
        ..SkinSmoothParams::default()
    })
}
