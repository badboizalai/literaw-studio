//! REQ-M06-08 — give a classic Remove fill the grain of its surroundings.
// Pixel counts are far below 2^52.
#![allow(clippy::cast_precision_loss)]

use super::{
    HealError, RoiAlpha, RoiImage,
    clone::{Source, copy_roi},
    op_seed,
};

/// Pixels with more alpha than this were rebuilt.
const HOLE_ALPHA: f32 = 0.01;
/// Width of the reference ring outside the hole, in L0 pixels.
const RING: usize = 8;
/// Radius of the window behind the local mean.
const LOCAL: usize = 2;

/// Add signal-dependent Gaussian noise to `filled` where `hole > 0.01`, so that the fill
/// is as grainy as the 8 px ring around it. `filled` and `hole` are L0 ROI buffers.
///
/// Per channel the added variance is `max(0, σ_ring² − σ_fill²) · μ_local / μ_ring`,
/// scaled by the hole alpha. The random stream is seeded by `op_id` alone.
///
/// # Errors
/// Returns an error for invalid buffers or alpha, or if allocating the output fails.
pub fn match_noise(filled: &RoiImage, hole: &RoiAlpha, op_id: &str) -> Result<RoiImage, HealError> {
    Source::new(filled, hole, [0.0; 2])?;
    let mut out = copy_roi(filled)?;
    let (w, h) = (filled.w as usize, filled.h as usize);
    let inside = |p: usize| hole.a[p] > HOLE_ALPHA;

    // Pixels within `RING` of the hole: grow it along rows, then along columns.
    let row: Vec<bool> = (0..w * h)
        .map(|p| {
            let (x, start) = (p % w, p - p % w);
            (start + x.saturating_sub(RING)..=start + (x + RING).min(w - 1)).any(inside)
        })
        .collect();
    let near = |p: usize| {
        let (x, y) = (p % w, p / w);
        (y.saturating_sub(RING)..=(y + RING).min(h - 1)).any(|v| row[v * w + x])
    };

    // Laplacian stencils that stay entirely on one side of the hole edge.
    let (mut ring, mut fill) = (Vec::new(), Vec::new());
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let p = y * w + x;
            let side = inside(p);
            if [p - 1, p + 1, p - w, p + w]
                .iter()
                .any(|&q| inside(q) != side)
            {
                continue;
            }
            if side {
                fill.push(p);
            } else if near(p) {
                ring.push(p);
            }
        }
    }
    // Nothing to compare: a hole too thin for the stencil, or no known pixels around it.
    if ring.is_empty() || fill.is_empty() {
        return Ok(out);
    }

    let mut deficit = [0.0; 3];
    let mut ring_mean = [0.0; 3];
    for c in 0..3 {
        deficit[c] = (sigma(filled, &ring, c).powi(2) - sigma(filled, &fill, c).powi(2)).max(0.0);
        ring_mean[c] = ring
            .iter()
            .map(|&p| f64::from(filled.px[3 * p + c]))
            .sum::<f64>()
            / ring.len() as f64;
    }

    let mut random = blake3::Hasher::new_keyed(&op_seed(op_id)).finalize_xof();
    let mut uniform = move || {
        let mut bytes = [0; 4];
        random.fill(&mut bytes);
        (f64::from(u32::from_le_bytes(bytes)) + 0.5) / 4_294_967_296.0
    };
    for p in (0..w * h).filter(|&p| inside(p)) {
        let (x, y) = (p % w, p / w);
        let xs = x.saturating_sub(LOCAL)..=(x + LOCAL).min(w - 1);
        let ys = y.saturating_sub(LOCAL)..=(y + LOCAL).min(h - 1);
        let count = (xs.clone().count() * ys.clone().count()) as f64;
        for c in 0..3 {
            let local = ys
                .clone()
                .flat_map(|v| xs.clone().map(move |u| v * w + u))
                .map(|q| f64::from(filled.px[3 * q + c]))
                .sum::<f64>()
                / count;
            // A black or negative ring carries no signal level to scale by.
            let gain = if ring_mean[c] > 0.0 {
                (local / ring_mean[c]).max(0.0)
            } else {
                1.0
            };
            let normal = (-2.0 * uniform().ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
            let noise = f64::from(hole.a[p]) * (deficit[c] * gain).sqrt() * normal;
            #[allow(clippy::cast_possible_truncation)]
            {
                out.px[3 * p + c] = (f64::from(filled.px[3 * p + c]) + noise) as f32;
            }
        }
    }
    Ok(out)
}

/// `1.4826 · median(|Laplacian|) / √20`: √20 is the Laplacian's gain on white noise.
fn sigma(img: &RoiImage, at: &[usize], c: usize) -> f64 {
    let w = img.w as usize;
    let v = |p: usize| f64::from(img.px[3 * p + c]);
    let mut high: Vec<f64> = at
        .iter()
        .map(|&p| (4.0 * v(p) - v(p - 1) - v(p + 1) - v(p - w) - v(p + w)).abs())
        .collect();
    let middle = high.len() / 2;
    let (_, median, _) = high.select_nth_unstable_by(middle, f64::total_cmp);
    1.4826 * *median / 20.0_f64.sqrt()
}
