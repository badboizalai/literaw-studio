//! CPU reference for High-pass skin smoothing (SPEC-R01).

#![allow(clippy::cast_possible_truncation)]

use literaw_ai::parsing::smoothstep;
use literaw_color::oklab::OklabWork;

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

    for (i, (pixel, &alpha)) in pixels.iter_mut().zip(alpha).enumerate() {
        if alpha == 0.0 {
            continue;
        }
        let deltas = highpass_band_deltas(p[i], t[i], sigma_t, amount, texture);
        let delta = alpha * deltas.into_iter().sum::<f32>();
        if delta != 0.0 {
            let mut lab = oklab.from_work(pixel.map(f64::from));
            lab[0] += f64::from(delta);
            *pixel = oklab.to_work(lab).map(|c| c as f32);
        }
    }
}
