//! CPU reference for manual dodge and burn (REQ-R01-18).

use literaw_ai::parsing::smoothstep;

use super::{DnbSign, DnbStroke};

/// Add one stroke's signed contribution using the M01 R16 footprint.
/// Keep the sum unclipped until all strokes have contributed.
///
/// # Panics
/// Panics if the footprint and sum have different lengths.
pub fn accumulate_stroke(sum: &mut [f64], footprint: &[u16], stroke: &DnbStroke) {
    assert_eq!(sum.len(), footprint.len());
    let sign = match stroke.sign {
        DnbSign::Dodge => 1.0,
        DnbSign::Burn => -1.0,
    };
    let strength = sign * (f64::from(stroke.flow_pct) / 100.0) * 0.1;
    for (gain, &coverage) in sum.iter_mut().zip(footprint) {
        *gain += strength * (f64::from(coverage) / f64::from(u16::MAX));
    }
}

/// Clamp the signed sum, then weight it by the same B1 tone curve as Mode C.
/// The caller applies skin alpha during Oklab recombination.
#[must_use]
pub fn manual_delta(sum: f64, b1: f32) -> f32 {
    let tone = smoothstep(0.02, 0.10, b1) * (1.0 - smoothstep(0.92, 1.0, b1));
    #[allow(clippy::cast_possible_truncation)] // The clamped gain is an f32 pixel delta.
    let gain = sum.clamp(-0.15, 0.15) as f32;
    tone * gain
}
