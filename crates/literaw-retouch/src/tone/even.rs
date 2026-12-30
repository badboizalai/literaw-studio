//! CPU reference of the `skin_even` layer (REQ-R03-02..04).
#![allow(clippy::cast_possible_truncation)]

use literaw_ai::{face::LANDMARK_COUNT, parsing::smoothstep};
use literaw_color::oklab::OklabWork;

use super::{
    ChromaBands, SkinColorStats, SkinEvenParams,
    stats::{eye_axis, raster},
};

/// Landmark `chin` of M03.
const CHIN: usize = 152;
/// Largest lightness shift of `body_match`.
const MAX_BODY_DL: f32 = 0.04;

/// Planes of one `skin_even` pass, one entry per pixel.
#[derive(Debug, Clone, Copy)]
pub struct EvenPlanes<'a> {
    /// Chroma bands sampled on this grid.
    pub bands: &'a ChromaBands,
    /// `m_flush` from [`super::flush_mask`].
    pub flush: &'a [f32],
    /// `protect_weight` with the face-skin alpha, times the layer opacity.
    pub face: &'a [f32],
    /// `protect_weight` with [`body_match_alpha`], times the layer opacity. `None` turns
    /// `body_match` off: no reliable body plane, or more than one face.
    pub body: Option<&'a [f32]>,
}

/// Correction of `(a, b)` at one pixel for a weight of 1 (REQ-R03-02, REQ-R03-03).
#[must_use]
pub fn even_delta(
    fine: [f32; 2],
    coarse: [f32; 2],
    reference: [f32; 2],
    flush: f32,
    params: &SkinEvenParams,
) -> [f32; 2] {
    let u = f32::from(params.amount) / 100.0;
    let phi = if fine[0] > coarse[0] {
        1.0 - f32::from(params.keep_flush) / 100.0 * flush
    } else {
        1.0
    };
    std::array::from_fn(|i| {
        -u * (0.8 * phi * (fine[i] - coarse[i]) + 0.5 * (coarse[i] - reference[i]))
    })
}

/// Body alpha outside the face, faded from 1 at `1.5·face_h` below the chin to 0 at
/// `4·face_h`. Pass the result to `protect_weight` as its mask.
///
/// # Panics
/// Panics if a plane disagrees with the dimensions.
#[must_use]
pub fn body_match_alpha(
    body: &[f32],
    face: &[f32],
    landmarks: &[[f32; 2]; LANDMARK_COUNT],
    width: u32,
    height: u32,
    face_h: f32,
) -> Vec<f32> {
    let [ux, uy] = eye_axis(landmarks);
    let chin = landmarks[CHIN];
    let falloff = raster(width, height, |[x, y]| {
        let below = (y - chin[1]) * ux - (x - chin[0]) * uy;
        1.0 - smoothstep(1.5 * face_h, 4.0 * face_h, below)
    });
    assert_eq!(body.len(), falloff.len());
    assert_eq!(face.len(), falloff.len());
    body.iter()
        .zip(face)
        .zip(falloff)
        .map(|((&body, &face), falloff)| body.min(1.0 - face) * falloff)
        .collect()
}

/// Applies an enabled `skin_even` layer to linear Rec.2020 pixels in place. Pixels with no
/// correction keep their bits.
///
/// # Panics
/// Panics if a plane length differs from the pixel count.
pub fn apply_skin_even(
    oklab: &OklabWork,
    pixels: &mut [[f32; 3]],
    planes: &EvenPlanes,
    stats: &SkinColorStats,
    params: &SkinEvenParams,
) {
    let bands = planes.bands;
    assert_eq!(bands.fine.len(), pixels.len());
    assert_eq!(bands.coarse.len(), pixels.len());
    assert_eq!(bands.valid.len(), pixels.len());
    assert_eq!(planes.flush.len(), pixels.len());
    assert_eq!(planes.face.len(), pixels.len());
    let reference = [stats.a_r, stats.b_r];
    let v = f32::from(params.body_match) / 100.0;
    let body = planes.body.zip(stats.neck).map(|(weight, [l, a, b])| {
        assert_eq!(weight.len(), pixels.len());
        let dl = (stats.l_face_med - l).clamp(-MAX_BODY_DL, MAX_BODY_DL);
        let shift = [dl, reference[0] - a, reference[1] - b].map(|d| v * d);
        (weight, shift)
    });

    for (i, pixel) in pixels.iter_mut().enumerate() {
        let mut delta = [0.0_f32; 3];
        let w = planes.face[i];
        if w > 0.0 && bands.valid[i] {
            let flush = planes.flush[i];
            let [a, b] = even_delta(bands.fine[i], bands.coarse[i], reference, flush, params);
            delta = [0.0, w * a, w * b];
        }
        if let Some((weight, shift)) = body {
            for (delta, shift) in delta.iter_mut().zip(shift) {
                *delta += weight[i] * shift;
            }
        }
        if delta.iter().any(|&d| d != 0.0) {
            let mut lab = oklab.from_work(pixel.map(f64::from));
            for (lab, delta) in lab.iter_mut().zip(delta) {
                *lab += f64::from(delta);
            }
            *pixel = oklab.to_work(lab).map(|c| c as f32);
        }
    }
}
