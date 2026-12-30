//! REQ-M06-03 — deterministic automatic source selection for Heal/Clone.
//!
//! Costs are summed over fixed-point Oklab integers, so equal candidates tie exactly
//! and last-digit differences between math libraries do not change the choice.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use literaw_color::oklab::oklab_from_linear_srgb;

use super::{CancelToken, HealError, RoiImage, SourcePickParams, clone::invalid, op_seed};

const DIRECTIONS: usize = 24;
/// Grid radii in units of the spot radius.
const RADII: [f64; 5] = [2.0, 3.0, 4.0, 5.0, 6.0];
const RANDOM: usize = 32;
const RING_WIDTH: f64 = 0.25;
const GRADIENT_WEIGHT: f64 = 0.5;
const VARIANCE_WEIGHT: f64 = 1.0;
const FORBIDDEN_ALPHA: f32 = 0.5;
/// Fixed-point steps per Oklab unit.
const SCALE: f64 = 16_384.0;
/// Clamp at Oklab 8 (linear 512), so the squared sums of a ring fit in `i64`.
const LIMIT: f64 = 8.0 * SCALE;
/// cos(15° · i); a table keeps offsets identical across math libraries.
const COS_15: [f64; 7] = [
    1.0,
    0.965_925_826_289_068_3,
    0.866_025_403_784_438_6,
    std::f64::consts::FRAC_1_SQRT_2,
    0.5,
    0.258_819_045_102_520_74,
    0.0,
];

type Offset = [i32; 2];

/// Pick the source offset (`source - target`, whole pixels) with the lowest ring cost.
///
/// `img` must be linear sRGB: for RAW, the caller first applies its fixed as-shot
/// transform. `center_px` uses pixel indices, so the first pixel is centred at `[0, 0]`.
/// The ring is at least one pixel wide, which matters below a radius of 4 px.
///
/// # Errors
/// Returns `no_source` when every candidate leaves the image or meets a forbidden
/// region, and an error for invalid input, cancellation or allocation failure.
pub fn pick_source(
    img: &RoiImage,
    p: &SourcePickParams<'_>,
    cancel: &dyn CancelToken,
) -> Result<[f32; 2], HealError> {
    pick(img, p, None, cancel)
}

/// Pick the best source other than `current_px` (`heal_pick_again`).
///
/// # Errors
/// As [`pick_source`]; also rejects a non-finite `current_px`.
pub fn pick_again(
    img: &RoiImage,
    p: &SourcePickParams<'_>,
    current_px: [f32; 2],
    cancel: &dyn CancelToken,
) -> Result<[f32; 2], HealError> {
    if current_px.iter().any(|v| !v.is_finite()) {
        return Err(invalid("offset_px", "non_finite"));
    }
    pick(img, p, Some(current_px), cancel)
}

fn pick(
    img: &RoiImage,
    p: &SourcePickParams<'_>,
    current_px: Option<[f32; 2]>,
    cancel: &dyn CancelToken,
) -> Result<[f32; 2], HealError> {
    validate(img, p)?;
    let radius = f64::from(p.radius_px);
    let last = [img.w - 1, img.h - 1].map(f64::from);
    // Also bounds every allocation and i32 coordinate below by the image size.
    if 2.0 * radius > last[0].min(last[1]) {
        return Err(invalid("source", "no_source"));
    }
    let center = p.center_px.map(f64::from);
    let scene = Scene::new(img, center, radius, cancel)?;

    let mut best: Option<(f64, Offset)> = None;
    for v in candidates(radius, p.op_id) {
        check_cancel(cancel)?;
        let is_current = current_px.is_some_and(|current| {
            (0..2).all(|i| (f64::from(current[i]) - f64::from(v[i])).abs() <= 0.5)
        });
        let inside = (0..2).all(|i| {
            let source = center[i] + f64::from(v[i]);
            source - radius >= 0.0 && source + radius <= last[i]
        });
        if is_current || !inside || scene.is_forbidden(img, p, v) {
            continue;
        }
        if let Some(cost) = scene.cost(v)
            && best.is_none_or(|(lowest, _)| cost < lowest)
        {
            best = Some((cost, v));
        }
    }
    best.map(|(_, v)| v.map(|c| c as f32))
        .ok_or_else(|| invalid("source", "no_source"))
}

fn validate(img: &RoiImage, p: &SourcePickParams<'_>) -> Result<(), HealError> {
    let pixels = (img.w as usize).checked_mul(img.h as usize);
    if img.w == 0 || img.h == 0 || pixels.and_then(|n| n.checked_mul(3)) != Some(img.px.len()) {
        return Err(invalid("image", "invalid_roi"));
    }
    if p.forbidden
        .is_some_and(|f| (f.w, f.h) != (img.w, img.h) || Some(f.a.len()) != pixels)
    {
        return Err(invalid("forbidden", "invalid_roi_alpha"));
    }
    // Below one pixel the annulus may hold no whole-pixel offset: use a finer level.
    if !(p.radius_px.is_finite() && p.radius_px >= 1.0) {
        return Err(invalid("radius_px", "radius_out_of_range"));
    }
    let [x, y] = p.center_px.map(f64::from);
    if !(0.0..=f64::from(img.w - 1)).contains(&x) || !(0.0..=f64::from(img.h - 1)).contains(&y) {
        return Err(invalid("center_px", "outside_image"));
    }
    Ok(())
}

fn check_cancel(cancel: &dyn CancelToken) -> Result<(), HealError> {
    if cancel.is_cancelled() {
        return Err(HealError::Cancelled);
    }
    Ok(())
}

/// 24 directions × 5 radii, nearest circle first, then 32 ChaCha8 offsets.
fn candidates(radius: f64, op_id: &str) -> Vec<Offset> {
    let mut out = Vec::with_capacity(RADII.len() * DIRECTIONS + RANDOM);
    for scale in RADII {
        for direction in 0..DIRECTIONS {
            let (cos, sin) = (COS_15[direction % 6], COS_15[6 - direction % 6]);
            let v = match direction / 6 {
                0 => [cos, sin],
                1 => [-sin, cos],
                2 => [-cos, -sin],
                _ => [sin, -cos],
            };
            out.push(v.map(|c| {
                let c = c * scale * radius;
                // Round the outer circles into the annulus [2r, 6r].
                let c = if scale <= 2.0 {
                    c.abs().ceil().copysign(c)
                } else if scale >= 6.0 {
                    c.trunc()
                } else {
                    c.round()
                };
                c as i32
            }));
        }
    }
    let key = op_seed(op_id);
    let reach = (6.0 * radius).floor() as i32;
    let span = u64::from(2 * reach.unsigned_abs() + 1);
    let mut counter = 0;
    while out.len() < RADII.len() * DIRECTIONS + RANDOM {
        for pair in chacha_block::<4>(&key, counter).chunks_exact(2) {
            let v = [pair[0], pair[1]].map(|n| ((u64::from(n) * span) >> 32) as i32 - reach);
            let length = f64::from(v[0]).hypot(f64::from(v[1]));
            if (2.0 * radius..=6.0 * radius).contains(&length)
                && out.len() < RADII.len() * DIRECTIONS + RANDOM
            {
                out.push(v);
            }
        }
        counter += 1;
    }
    out
}

/// ChaCha block (Bernstein 2008) with a zero nonce; ChaCha8 has four double rounds.
fn chacha_block<const DOUBLE_ROUNDS: usize>(key: &[u8; 32], counter: u32) -> [u32; 16] {
    let mut input = [0u32; 16];
    input[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for (word, bytes) in input[4..12].iter_mut().zip(key.chunks_exact(4)) {
        *word = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    input[12] = counter;
    let mut s = input;
    for _ in 0..DOUBLE_ROUNDS {
        for [a, b, c, d] in [
            [0, 4, 8, 12],
            [1, 5, 9, 13],
            [2, 6, 10, 14],
            [3, 7, 11, 15],
            [0, 5, 10, 15],
            [1, 6, 11, 12],
            [2, 7, 8, 13],
            [3, 4, 9, 14],
        ] {
            for (rotate_d, rotate_b) in [(16, 12), (8, 7)] {
                s[a] = s[a].wrapping_add(s[b]);
                s[d] = (s[d] ^ s[a]).rotate_left(rotate_d);
                s[c] = s[c].wrapping_add(s[d]);
                s[b] = (s[b] ^ s[c]).rotate_left(rotate_b);
            }
        }
    }
    std::array::from_fn(|i| s[i].wrapping_add(input[i]))
}

/// Inclusive pixel span of one disc row.
struct Row {
    y: i32,
    x0: i32,
    x1: i32,
}

#[derive(Clone, Copy)]
struct Sample {
    lab: [i32; 3],
    /// Twice the central-difference gradient of L.
    gradient: [i32; 2],
}

/// Fixed-point Oklab around the target, with the target's disc and ring.
struct Scene {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    samples: Vec<Sample>,
    /// Row integrals of `[L, L²]`, one more column than `samples`.
    integral: Vec<[i64; 2]>,
    disc: Vec<Row>,
    /// Ring pixels inside the image.
    ring: Vec<[i32; 2]>,
    ring_variance: f64,
}

impl Scene {
    fn new(
        img: &RoiImage,
        center: [f64; 2],
        radius: f64,
        cancel: &dyn CancelToken,
    ) -> Result<Self, HealError> {
        let outer = radius + (RING_WIDTH * radius).max(1.0);
        // Farthest source, its ring and one pixel for the gradient.
        let reach = 6.0 * radius + outer + 2.0;
        let low = center.map(|c| (c - reach).floor().max(0.0) as i32);
        let [x1, y1] = [(center[0], img.w), (center[1], img.h)]
            .map(|(c, size)| (c + reach).ceil().min(f64::from(size - 1)) as i32 + 1);
        let [x0, y0] = low;
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);

        let mut samples = with_capacity(w * h)?;
        let mut integral = with_capacity((w + 1) * h)?;
        for y in y0..y1 {
            check_cancel(cancel)?;
            let mut sum = [0i64; 2];
            integral.push(sum);
            let start = 3 * (y as usize * img.w as usize + x0 as usize);
            for px in img.px[start..start + 3 * w].chunks_exact(3) {
                if px.iter().any(|v| !v.is_finite()) {
                    return Err(invalid("image", "invalid_roi"));
                }
                let lab = oklab_from_linear_srgb([px[0], px[1], px[2]].map(f64::from))
                    .map(|v| (v * SCALE).round().clamp(-LIMIT, LIMIT) as i32);
                let l = i64::from(lab[0]);
                sum = [sum[0] + l, sum[1] + l * l];
                integral.push(sum);
                samples.push(Sample {
                    lab,
                    gradient: [0; 2],
                });
            }
        }
        for y in 0..h {
            for x in 0..w {
                let l = |x: usize, y: usize| samples[y * w + x].lab[0];
                let gradient = [
                    l((x + 1).min(w - 1), y) - l(x.saturating_sub(1), y),
                    l(x, (y + 1).min(h - 1)) - l(x, y.saturating_sub(1)),
                ];
                samples[y * w + x].gradient = gradient;
            }
        }

        let mut scene = Self {
            x0,
            y0,
            x1,
            y1,
            samples,
            integral,
            disc: disc_rows(center, radius),
            ring: Vec::new(),
            ring_variance: 0.0,
        };
        let mut sum = [0i64; 2];
        for Row { y, x0, x1 } in disc_rows(center, outer) {
            for x in x0..=x1 {
                let d = [f64::from(x) - center[0], f64::from(y) - center[1]];
                if d[0] * d[0] + d[1] * d[1] <= radius * radius {
                    continue;
                }
                if let Some(sample) = scene.sample(x, y) {
                    let l = i64::from(sample.lab[0]);
                    sum = [sum[0] + l, sum[1] + l * l];
                    scene.ring.push([x, y]);
                }
            }
        }
        scene.ring_variance = variance(sum, scene.ring.len() as i64);
        Ok(scene)
    }

    /// `None` outside the crop. A reachable ring only leaves the crop at the image edge.
    fn sample(&self, x: i32, y: i32) -> Option<&Sample> {
        ((self.x0..self.x1).contains(&x) && (self.y0..self.y1).contains(&y)).then(|| {
            &self.samples
                [(y - self.y0) as usize * (self.x1 - self.x0) as usize + (x - self.x0) as usize]
        })
    }

    /// Whether the source disc, already known to be inside the image, meets a forbidden pixel.
    fn is_forbidden(&self, img: &RoiImage, p: &SourcePickParams<'_>, v: Offset) -> bool {
        p.forbidden.is_some_and(|forbidden| {
            self.disc.iter().any(|row| {
                let start = (row.y + v[1]) as usize * img.w as usize;
                forbidden.a[start + (row.x0 + v[0]) as usize..=start + (row.x1 + v[0]) as usize]
                    .iter()
                    .any(|&a| a >= FORBIDDEN_ALPHA)
            })
        })
    }

    /// Ring SSD, gradient SSD and texture variance in Oklab units; `None` without ring samples.
    fn cost(&self, v: Offset) -> Option<f64> {
        let (mut n, mut colour, mut gradient) = (0i64, 0i64, 0i64);
        for &[x, y] in &self.ring {
            if let (Some(a), Some(b)) = (self.sample(x, y), self.sample(x + v[0], y + v[1])) {
                n += 1;
                colour += squared_distance(a.lab, b.lab);
                gradient += squared_distance(a.gradient, b.gradient);
            }
        }
        if n == 0 {
            return None;
        }
        let stride = (self.x1 - self.x0) as usize + 1;
        let (mut count, mut sum) = (0i64, [0i64; 2]);
        for row in &self.disc {
            let start = (row.y + v[1] - self.y0) as usize * stride;
            let low = self.integral[start + (row.x0 + v[0] - self.x0) as usize];
            let high = self.integral[start + (row.x1 + v[0] - self.x0) as usize + 1];
            count += i64::from(row.x1 - row.x0 + 1);
            sum = [sum[0] + high[0] - low[0], sum[1] + high[1] - low[1]];
        }
        // The stored gradient is doubled, hence a quarter of its square.
        let ssd = (colour as f64 + GRADIENT_WEIGHT * 0.25 * gradient as f64) / n as f64;
        let texture = (variance(sum, count) - self.ring_variance).abs();
        Some((ssd + VARIANCE_WEIGHT * texture) / (SCALE * SCALE))
    }
}

fn disc_rows(center: [f64; 2], radius: f64) -> Vec<Row> {
    ((center[1] - radius).ceil() as i32..=(center[1] + radius).floor() as i32)
        .filter_map(|y| {
            let dy = f64::from(y) - center[1];
            let half = (radius * radius - dy * dy).max(0.0).sqrt();
            let (x0, x1) = (
                (center[0] - half).ceil() as i32,
                (center[0] + half).floor() as i32,
            );
            (x0 <= x1).then_some(Row { y, x0, x1 })
        })
        .collect()
}

fn squared_distance<const N: usize>(a: [i32; N], b: [i32; N]) -> i64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            let d = i64::from(a - b);
            d * d
        })
        .sum()
}

/// Exact integer variance, so equal textures give equal costs anywhere in the image.
fn variance([sum, squares]: [i64; 2], n: i64) -> f64 {
    if n == 0 {
        return 0.0;
    }
    let (sum, squares, n) = (i128::from(sum), i128::from(squares), i128::from(n));
    (n * squares - sum * sum) as f64 / (n * n) as f64
}

fn with_capacity<T>(n: usize) -> Result<Vec<T>, HealError> {
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| HealError::Oom)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-HEAL-003
    #[test]
    fn chacha_block_matches_the_published_20_round_vectors() {
        // draft-nir-cfrg-chacha20-poly1305-04, vector 1.
        assert_eq!(
            chacha_block::<10>(&[0; 32], 0),
            [
                0xade0_b876,
                0x903d_f1a0,
                0xe56a_5d40,
                0x28bd_8653,
                0xb819_d2bd,
                0x1aed_8da0,
                0xccef_36a8,
                0xc70d_778b,
                0x7c59_41da,
                0x8d48_5751,
                0x3fe0_2477,
                0x374a_d8b8,
                0xf4b8_436a,
                0x1ca1_1815,
                0x69b6_87c3,
                0x8665_eeb2,
            ]
        );
    }

    // TC-UNIT-HEAL-003
    #[test]
    fn candidates_fill_the_annulus() {
        for radius in [1.0, 1.3, 2.5, 9.7, 10.0, 333.3] {
            let all = candidates(radius, "01JGB2Q9Z6M8T4V7X1C3E5H9KN");
            assert_eq!(all.len(), 152);
            for v in &all {
                let length = f64::from(v[0]).hypot(f64::from(v[1]));
                assert!(
                    (2.0 * radius - 1e-9..=6.0 * radius + 1e-9).contains(&length),
                    "{radius}: {v:?}"
                );
            }
            let other = candidates(radius, "01JGB2Q9Z6M8T4V7X1C3E5H9KP");
            assert_eq!(all[..120], other[..120]);
            assert_ne!(all[120..], other[120..]);
        }
    }
}
