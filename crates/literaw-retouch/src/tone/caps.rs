//! Guaranteed limits of the `skin_tone` layer (`contracts/tone-presets.md` §2).

/// Caps measured in Lab D50, except `c_floor_ok` (Oklab chroma).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneCaps {
    /// Largest per-pixel |Δh_ab| in degrees.
    pub max_dh_ab: f32,
    /// Allowed C*ab after/before.
    pub c_ratio: (f32, f32),
    /// Largest mean face-skin ΔL*.
    pub max_mean_dl_star: f32,
    /// Oklab chroma floor of the preset formula.
    pub c_floor_ok: f32,
    /// Mean C*ab floor: after ≥ min(before, this).
    pub c_mean_floor_ab: f32,
}

impl ToneCaps {
    /// Caps under the resolved context limit `max_delta_l` (8 by default, 4 corporate).
    #[must_use]
    pub const fn new(max_delta_l: f32) -> Self {
        Self {
            max_dh_ab: 4.0,
            c_ratio: (0.85, 1.10),
            max_mean_dl_star: max_delta_l.min(6.0),
            c_floor_ok: 0.030,
            c_mean_floor_ab: 12.0,
        }
    }
}
