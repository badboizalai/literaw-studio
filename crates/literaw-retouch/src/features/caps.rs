//! Candidate Oklab constants and hard-cap helpers (SPEC-R04 `feature-color-math.md` §5).
//! Changing these constants requires an approved CHG.

/// Sclera Oklab L ceiling (~L* 92).
pub const SCLERA_L_MAX_OK: f32 = 0.931;
/// Sclera max mean Oklab ΔL (~ΔL* +12).
pub const SCLERA_DL_MAX_OK: f32 = 0.103;
/// Sclera absolute Oklab chroma floor.
pub const SCLERA_C_FLOOR_ABS: f32 = 0.006;
/// Sclera relative Oklab chroma floor (`0.35 * median(C_sclera)`).
pub const SCLERA_C_FLOOR_REL: f32 = 0.35;
/// Maximum residual redness removal (leaves ≥ 20 %).
pub const VESSEL_MAX_REMOVAL: f32 = 0.8;
/// Iris max mean Oklab ΔL (~ΔL* +8).
pub const IRIS_DL_MAX_OK: f32 = 0.069;
/// Minimum sclera–iris contrast retention ratio.
pub const IRIS_CONTRAST_KEEP: f32 = 0.85;
/// Teeth Oklab L ceiling (~L* 92, BR-013).
pub const TEETH_L_MAX_OK: f32 = 0.931;
/// Teeth max mean Oklab ΔL (~ΔL* +10).
pub const TEETH_DL_MAX_OK: f32 = 0.086;
/// Teeth absolute Oklab b floor.
pub const TEETH_B_FLOOR_ABS: f32 = 0.006;
/// Teeth relative Oklab b floor (`0.35 * median(b_teeth)`).
pub const TEETH_B_FLOOR_REL: f32 = 0.35;
/// Lip chroma multiplier range `1 ± LIP_C_GAIN` (`×[0.6; 1.4]`).
pub const LIP_C_GAIN: f32 = 0.4;
/// Lip hue shift limit in degrees (`±20°`).
pub const LIP_HUE_MAX_DEG: f32 = 20.0;

/// C¹ soft-clip: identity for `x <= knee`, smoothly approaches `ceil` above `knee`.
#[must_use]
pub fn soft_clip(x: f32, knee: f32, ceil: f32) -> f32 {
    if x <= knee {
        x
    } else {
        let span = ceil - knee;
        knee + span * ((x - knee) / span).tanh()
    }
}
