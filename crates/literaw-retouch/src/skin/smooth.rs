//! CPU reference for High-pass and Frequency Separation skin smoothing (SPEC-R01).

#![allow(clippy::cast_possible_truncation)]

use literaw_ai::parsing::smoothstep;
use literaw_color::oklab::OklabWork;

use super::SkinSmoothParams;

/// Lightness deltas in P/T/M/C order, before masking and recombination.
/// `amount` and `texture` are validated percentages, and `sigma_t` is the
/// robust scale of T measured on the canonical face ROI.
#[must_use]
pub fn highpass_band_deltas(p: f32, t: f32, sigma_t: f32, amount: u8, texture: u8) -> [f32; 4] {
    let s = f32::from(amount) / 100.0;
    let pore_delta = -s * (1.0 - f32::from(texture) / 100.0) * p;
    let fine_gate = 1.0 - smoothstep(3.0, 6.0, t.abs() / sigma_t.max(1e-6));
    let fine_delta = -s * 0.85 * fine_gate * t;
    [pore_delta, fine_delta, 0.0, 0.0]
}

/// Frequency Separation deltas in P/T/M/C order, before masking and
/// recombination. Split `[p, t, m]` with `params.fs_radius`; `sigma_t` and
/// `sigma_m` are the robust scales of T and M on the canonical face ROI.
#[must_use]
pub fn freqsep_band_deltas(
    [p, t, m]: [f32; 3],
    [sigma_t, sigma_m]: [f32; 2],
    params: &SkinSmoothParams,
) -> [f32; 4] {
    if params.amount == 0 {
        // Keeps the identity for non-finite bands, where 0 * NaN is NaN.
        return [0.0; 4];
    }
    let [pore_delta, fine_delta, ..] =
        highpass_band_deltas(p, t, sigma_t, params.amount, params.texture);
    let [s, w_low, w_high] =
        [params.amount, params.fs_low, params.fs_high].map(|pct| f32::from(pct) / 100.0);
    let medium_gate = 1.0 - smoothstep(2.5, 5.0, m.abs() / sigma_m.max(1e-6));
    let medium_delta = -s * w_low * 0.75 * medium_gate * m;
    [pore_delta, w_high * fine_delta, medium_delta, 0.0]
}

/// Apply an enabled High-pass pass to linear Rec.2020 pixels in place.
///
/// Pass the prepared lightness planes in P/T order and effective alpha
/// (the layer mask multiplied by opacity). The pass keeps Oklab a and b.
///
/// # Panics
/// Panics if any plane length differs from the pixel count.
pub fn apply_highpass(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    alpha: &[f32],
    [p, t]: [&[f32]; 2],
    sigma_t: f32,
    amount: u8,
    texture: u8,
) {
    assert_eq!(alpha.len(), pixels.len());
    assert_eq!(p.len(), pixels.len());
    assert_eq!(t.len(), pixels.len());
    if amount == 0 {
        return;
    }

    apply_delta(oklab, pixels, alpha, |i| {
        highpass_band_deltas(p[i], t[i], sigma_t, amount, texture)
            .into_iter()
            .sum()
    });
}

/// Add `alpha * delta(i)` to the Oklab lightness of each linear Rec.2020 pixel
/// in place, keeping a and b. Pixels with a zero masked delta keep every bit.
///
/// `delta` returns the total of one layer. To combine High-pass or Frequency
/// Separation with dodge and burn, add its delta to the band sum here: all
/// terms then share one input and P applies once (REQ-R01-07).
///
/// # Panics
/// Panics if `alpha` and `pixels` differ in length.
pub fn apply_delta(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    alpha: &[f32],
    delta: impl Fn(usize) -> f32,
) {
    assert_eq!(alpha.len(), pixels.len());
    for (i, (pixel, &alpha)) in pixels.iter_mut().zip(alpha).enumerate() {
        if alpha == 0.0 {
            continue;
        }
        let delta = alpha * delta(i);
        if delta != 0.0 {
            let mut lab = oklab.from_work(pixel.map(f64::from));
            lab[0] += f64::from(delta);
            *pixel = oklab.to_work(lab).map(|c| c as f32);
        }
    }
}
