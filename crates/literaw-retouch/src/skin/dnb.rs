//! CPU reference for automatic neutral-gray dodge and burn (SPEC-R01).

use literaw_ai::parsing::smoothstep;

use super::{DnbScale, SkinSmoothParams, gauss::normalized_gaussian, stats::robust_sigma};

/// Dodge-and-burn data on the canonical face ROI, independent of layer strength.
#[derive(Debug)]
pub struct DnbField {
    /// Local reference R, sampled by the observation view.
    pub reference: Vec<f32>,
    /// Centered and smoothed correction H_s, sampled at the target level.
    pub smoothed: Vec<f32>,
    /// Robust scale of the contour-adjusted residual on the canonical ROI.
    pub sigma_d: f32,
}

/// Prepare R, H_s and the residual scale on one canonical face ROI.
/// Supply its luminance, fine Gaussian B0, normalized convolution support
/// and skin alpha on the same grid. Alpha weights the per-face mean.
///
/// # Panics
/// Panics if the planes disagree with the ROI dimensions or the face width is invalid.
#[must_use]
pub fn prepare_dnb(
    luminance: &[f32],
    b0: &[f32],
    support: &[f32],
    alpha: &[f32],
    [width, height]: [u32; 2],
    face_width: f32,
    params: &SkinSmoothParams,
) -> DnbField {
    assert_eq!(b0.len(), luminance.len());
    assert_eq!(alpha.len(), luminance.len());
    let blur = |plane: &[f32], sigma| normalized_gaussian(plane, support, width, height, sigma);
    let sigma_r = face_width
        * match params.dnb_scale {
            DnbScale::Fine => 0.015,
            DnbScale::Medium => 0.03,
            DnbScale::Coarse => 0.06,
        };
    let reference = blur(luminance, sigma_r);
    let mut correction: Vec<_> = b0.iter().zip(&reference).map(|(&b0, &r)| b0 - r).collect();
    if params.dnb_contour != 0 {
        let contour = blur(&correction, 2.0 * sigma_r);
        let preserve = f32::from(params.dnb_contour) / 100.0;
        for (residual, contour) in correction.iter_mut().zip(contour) {
            *residual -= preserve * contour;
        }
    }

    let sigma_d = robust_sigma(&correction, support);
    let (mut sum, mut weight) = (0.0, 0.0);
    for (sample, &alpha) in correction.iter_mut().zip(alpha) {
        *sample = raw_correction(*sample, sigma_d, params.dnb_burn);
        if alpha > 0.0 {
            sum += f64::from(alpha) * f64::from(*sample);
            weight += f64::from(alpha);
        }
    }
    if weight > 0.0 {
        #[allow(clippy::cast_possible_truncation)]
        let mean = (sum / weight) as f32;
        for sample in &mut correction {
            *sample -= mean;
        }
    }
    let smoothed = blur(&correction, 0.004 * face_width);
    DnbField {
        reference,
        smoothed,
        sigma_d,
    }
}

/// Signed correction H before subtracting the weighted face mean.
#[must_use]
pub fn raw_correction(residual: f32, sigma_d: f32, burn: u8) -> f32 {
    let gate = smoothstep(0.4, 1.2, residual.abs() / sigma_d.max(1e-6));
    let weight = if residual > 0.0 {
        f32::from(burn) / 100.0
    } else {
        1.0
    };
    -residual * gate * weight
}

/// Dodge-and-burn lightness delta at the target level, before masking.
/// Use the sampled H_s and B1 from the same input as the smoothing bands.
#[must_use]
pub fn dnb_delta(smoothed: f32, b1: f32, dnb: u8) -> f32 {
    if dnb == 0 {
        return 0.0;
    }
    let cap = 0.12_f32.min(0.25 * b1.max(0.0));
    let gain = (0.9 * (f32::from(dnb) / 100.0) * smoothed).clamp(-cap, cap);
    let tone = smoothstep(0.02, 0.10, b1) * (1.0 - smoothstep(0.92, 1.0, b1));
    tone * gain
}

/// Mode C terms in pore and dodge-and-burn order, before recombination.
/// In modes A and B, add only [`dnb_delta`] to the existing band deltas.
#[must_use]
pub fn neutral_gray_deltas(p: f32, smoothed: f32, b1: f32, params: &SkinSmoothParams) -> [f32; 2] {
    let pore_delta = if params.amount == 0 || params.texture == 100 {
        0.0
    } else {
        let amount = f32::from(params.amount) / 100.0;
        let keep = f32::from(params.texture) / 100.0;
        -amount * (1.0 - keep) * p
    };
    [pore_delta, dnb_delta(smoothed, b1, params.dnb)]
}

/// Viewer grayscale V from target B0, sampled R and the canonical residual scale.
/// A pixel outside the skin is neutral gray.
#[must_use]
pub fn observe_view(b0: f32, reference: f32, sigma_d: f32, alpha: f32) -> f32 {
    if alpha > 0.0 {
        (0.5 + 0.15 * (b0 - reference) / sigma_d.max(1e-6)).clamp(0.0, 1.0)
    } else {
        0.5
    }
}
