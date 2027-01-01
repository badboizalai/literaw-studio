//! Skin line deviation on the vectorscope (`guardrail-rules.md` §5).

/// Vectorscope angle of the skin line, in degrees.
const SKIN_LINE_DEG: f64 = 123.0;
/// Below this chroma the angle means nothing.
const MIN_CHROMA: f64 = 0.02;

fn luma([r, g, b]: [f64; 3]) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Angle between the mean skin colour and the skin line, 0..=180 degrees.
///
/// `rgb` is the displayed preview (encoded sRGB, 0..=1), already reduced by the caller to
/// a long edge of 512 px; `face_skin` is the mask of one face on the same pixels. `None`
/// without unclipped skin or when the mean colour is nearly grey.
///
/// # Panics
/// Panics if the planes differ in length.
#[must_use]
pub fn skin_line_dev_deg(rgb: &[[f32; 3]], face_skin: &[f32]) -> Option<f32> {
    assert_eq!(rgb.len(), face_skin.len());
    let (mut sum, mut count) = ([0.0; 3], 0.0);
    for (pixel, &alpha) in rgb.iter().zip(face_skin) {
        let pixel = pixel.map(f64::from);
        if alpha >= 0.5 && (0.03..=0.97).contains(&luma(pixel)) {
            for (total, value) in sum.iter_mut().zip(pixel) {
                *total += value;
            }
            count += 1.0;
        }
    }
    if count == 0.0 {
        return None;
    }
    let mean = sum.map(|total| total / count);
    let y = luma(mean);
    let cb = (mean[2] - y) / 1.8556;
    let cr = (mean[0] - y) / 1.5748;
    if cb.hypot(cr) < MIN_CHROMA {
        return None;
    }
    let off = (cr.atan2(cb).to_degrees() - SKIN_LINE_DEG).rem_euclid(360.0);
    #[allow(clippy::cast_possible_truncation)] // 0..=180
    Some(off.min(360.0 - off) as f32)
}
