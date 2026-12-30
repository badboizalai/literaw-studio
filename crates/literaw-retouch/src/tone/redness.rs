//! CPU reference of the `skin_redness` layer (REQ-R03-05, CHG-0088).
#![allow(clippy::cast_possible_truncation)]

use literaw_ai::parsing::smoothstep;
use literaw_color::oklab::OklabWork;

use super::{SkinRednessParams, stats::weighted_quantile};
use crate::skin::{
    gauss::{fine_gaussian, normalized_gaussian},
    stats::robust_sigma,
};

/// Rec.2020 luminance weights.
const LUMA: [f64; 3] = [0.2627, 0.6780, 0.0593];
/// Largest share of the red excess removed.
const MAX_GAIN: f32 = 0.85;

/// Oklab `(a, b)` of the clean skin and of the red detail over one face.
#[derive(Debug, Clone, PartialEq)]
pub struct RednessBands {
    /// `(a_b, b_b)`: blur at `0.05·W_f` that leaves red pixels out.
    pub base: Vec<[f32; 2]>,
    /// `(a_d, b_d)`: the redder of the blurs at `0.004·W_f` and `0.001·W_f`.
    pub detail: Vec<[f32; 2]>,
    /// False where a blur has too little support to be a colour.
    pub valid: Vec<bool>,
    /// Robust σ of `a` over the face skin.
    pub sigma_a: f32,
}

impl RednessBands {
    /// Blurs the Oklab plane of one face; `support` is `s_f`.
    ///
    /// # Panics
    /// Panics if a plane disagrees with the dimensions or the face width is invalid.
    #[must_use]
    pub fn new(lab: &[[f32; 3]], support: &[f32], width: u32, height: u32, face_w: f32) -> Self {
        assert_eq!(support.len(), lab.len());
        let a: Vec<f32> = lab.iter().map(|p| p[1]).collect();
        let b: Vec<f32> = lab.iter().map(|p| p[2]).collect();
        let ones = vec![1.0; lab.len()];
        let sigma_a = robust_sigma(&a, support);
        let median = weighted_quantile(a.iter().copied().zip(support.iter().copied()), 0.5)
            .unwrap_or_default();
        let clean: Vec<f32> = a
            .iter()
            .zip(support)
            .map(|(&a, &s)| s * (1.0 - smoothstep(0.0, 2.0 * sigma_a, a - median)))
            .collect();

        let base = |x: &[f32]| normalized_gaussian(x, &clean, width, height, 0.05 * face_w);
        let detail =
            |x: &[f32], sigma: f32| fine_gaussian(x, support, width, height, sigma * face_w);
        let pair = |a: Vec<f32>, b: Vec<f32>| a.into_iter().zip(b).map(|(a, b)| [a, b]);
        // A blurred plane of ones drops below 1 exactly where the NG denominator is floored.
        let valid = base(&ones)
            .iter()
            .zip(detail(&ones, 0.004))
            .map(|(base, detail)| base.min(detail) > 0.999)
            .collect();
        Self {
            base: pair(base(&a), base(&b)).collect(),
            detail: pair(detail(&a, 0.004), detail(&b, 0.004))
                .zip(pair(detail(&a, 0.001), detail(&b, 0.001)))
                .map(|(wide, thin)| if thin[0] > wide[0] { thin } else { wide })
                .collect(),
            valid,
            sigma_a,
        }
    }
}

/// `ω` of REQ-R03-05: how much of the detail counts as redness, in `[0, 1]`.
#[must_use]
pub fn redness_gate(
    base: [f32; 2],
    detail: [f32; 2],
    sigma_a: f32,
    flush: f32,
    keep_flush: u8,
) -> f32 {
    let excess = detail[0] - base[0] - 0.5 * sigma_a;
    if excess <= 0.0 {
        return 0.0;
    }
    // Signed angle from the detail to the base, so it cannot wrap at ±180°.
    let cross = detail[0] * base[1] - detail[1] * base[0];
    let dot = detail[0] * base[0] + detail[1] * base[1];
    let hue_gap = cross.atan2(dot).to_degrees();
    smoothstep(0.0, 2.0 * sigma_a, excess)
        * smoothstep(1.0, 4.0, hue_gap)
        * (1.0 - f32::from(keep_flush) / 100.0 * flush)
}

/// Applies an enabled `skin_redness` layer to linear Rec.2020 pixels in place and keeps
/// their luminance. `flush` comes from [`super::flush_mask`]; `face` is `protect_weight`
/// with the face-skin alpha, times the layer opacity. Pixels with no correction keep
/// their bits.
///
/// # Panics
/// Panics if a plane length differs from the pixel count.
pub fn apply_skin_redness(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    bands: &RednessBands,
    flush: &[f32],
    face: &[f32],
    params: &SkinRednessParams,
) {
    assert_eq!(bands.base.len(), pixels.len());
    assert_eq!(bands.detail.len(), pixels.len());
    assert_eq!(bands.valid.len(), pixels.len());
    assert_eq!(flush.len(), pixels.len());
    assert_eq!(face.len(), pixels.len());
    let strength = f32::from(params.amount) / 100.0 * MAX_GAIN;
    let luminance = |rgb: [f64; 3]| -> f64 { rgb.iter().zip(LUMA).map(|(c, w)| c * w).sum() };

    for (i, pixel) in pixels.iter_mut().enumerate() {
        if !bands.valid[i] {
            continue;
        }
        let (base, detail) = (bands.base[i], bands.detail[i]);
        let omega = redness_gate(base, detail, bands.sigma_a, flush[i], params.keep_flush);
        let gain = f64::from(strength * face[i] * omega);
        let source = pixel.map(f64::from);
        let [l, a, b] = oklab.from_work(source);
        let floor = f64::from(base[0]);
        let before = luminance(source);
        if !(gain > 0.0 && a > floor && before > 0.0) {
            continue;
        }
        let [da, db] = [0, 1].map(|c| f64::from(detail[c]) - f64::from(base[c]));
        let mut gain = gain.min((a - floor) / da);
        // Restoring the luminance also scales `a`, so the clamp at the base needs another look.
        for _ in 0..3 {
            let rgb = oklab.to_work([l, a - gain * da, b - gain * db]);
            let scale = before / luminance(rgb);
            let rgb = rgb.map(|c| c * scale);
            *pixel = rgb.map(|c| c as f32);
            let after = oklab.from_work(rgb)[1];
            if after >= floor {
                break;
            }
            gain *= (a - floor) / (a - after);
        }
    }
}
