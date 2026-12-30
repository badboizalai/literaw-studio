//! Automatic defaults and level caps for eyes and teeth (REQ-R04-12, spec §6.1).

use super::{EyeEnhanceParams, TeethWhitenParams};

/// Implementation version for N15 cache keys; bump when coefficients change.
pub const IMPL_VERSION: u32 = 1;

/// Automatic caps per retouch level 0–3 for R06 `GuardrailEngine::limit`
/// (sources: auto/preset/sync/natural) — `[brighten, vessel, detail, teeth]`.
pub const AUTO_CAP: [[u8; 4]; 4] = [
    [0, 0, 0, 0],
    [20, 40, 15, 25],
    [35, 60, 30, 40],
    [50, 70, 40, 55],
];

/// Defaults per retouch level (spec §6.1). Level 0 and unknown levels return `None`.
/// `lip_color` is never created automatically.
#[must_use]
pub fn level_defaults(level: u8) -> Option<(EyeEnhanceParams, TeethWhitenParams)> {
    let (brighten, vessel, detail, amount) = match level {
        1 => (10, 25, 0, 15),
        2 => (20, 40, 15, 25),
        3 => (30, 50, 25, 35),
        _ => return None,
    };
    Some((
        EyeEnhanceParams {
            brighten,
            vessel,
            detail,
        },
        TeethWhitenParams { amount },
    ))
}
