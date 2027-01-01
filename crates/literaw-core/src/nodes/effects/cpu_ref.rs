//! SPEC-L03 T-L03-02 — CPU reference for N16 (contracts/effects-math.md §1–§7).
//!
//! Not called by the Develop chain yet: T-L03-06/07 wire it in.

// Pixel indices, u32 hashes and f64 filter sums are narrowed to the pipeline's f32 on purpose;
// tap counts are positive.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::sync::Arc;

use literaw_color::curvespace::{decode, encode, perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use rayon::prelude::*;

use crate::graph::{ExecError, Roi};
use crate::nodes::presence::texture::gaussian;
use crate::nodes::tone::Y_REC2020;
use crate::ops::pyramid::Plane;
use crate::params::{EffVignette, Effects, Glow, GlowMode, Grain};
use crate::pyramid::LinearImage;
use crate::tiles::global::GlobalData;

/// Fixed in v1 (Q7).
const HALATION_THRESHOLD: f32 = 0.80;
/// Red-orange tint before normalisation to unit luminance.
const HALATION_TINT: [f32; 3] = [1.00, 0.35, 0.08];
/// Level of the shared global passes: 1/8 resolution.
const L3_SCALE: f64 = 8.0;
/// Below this luminance grain is added instead of multiplied.
const GRAIN_BLACK_Y: f32 = 1.0 / 65536.0;
/// `∫₀¹ [(1−s)² + s²] dt` for the quintic `s`: std of the 2-D value noise with unit-variance nodes.
const VALUE_NOISE_STD: f32 = 181.0 / 231.0;
/// At footprints wider than this, integrate with a regular midpoint grid.
const GRAIN_GRID_WIDTH: u32 = 16;

/// Where a buffer sits in the image, and how S maps to V.
pub struct EffectsFrame<'a> {
    /// Pixels held by the buffer, at `level`.
    pub roi: Roi,
    pub level: u8,
    /// S at L0.
    pub source_size: (u32, u32),
    /// V at L0, before the export resize.
    pub view_size: (u32, u32),
    /// Export size / `view_size`; 1 for preview.
    pub resize_scale: f64,
    /// `RenderCtx::source_fast_hash`.
    pub source_fast_hash: &'a str,
    /// S → V in L0 pixels (`GeomMap::source_to_view`).
    pub source_to_view: &'a (dyn Fn([f64; 2]) -> Option<[f64; 2]> + Sync),
}

#[derive(Debug, Clone)]
pub struct EffectsOutput {
    /// Interleaved RGB; the input handle itself when every amount is 0.
    pub pixels: Arc<[f32]>,
    /// NaN/Inf components replaced by 0, in the input and in the result.
    pub non_finite: u64,
    /// Pixels whose Orton decode was clamped (P06 flag).
    pub orton_clamped: u64,
}

/// Glow and halation fields of the full L3 image `x0`, in that order, active ones only.
/// `view` is V at L0.
#[must_use]
pub fn prepare_light(x0: &LinearImage, e: &Effects, view: (u32, u32)) -> Vec<LinearImage> {
    let (w, h) = (x0.w as usize, x0.h as usize);
    let clean = |i: usize| -> [f32; 3] {
        std::array::from_fn(|c| Some(x0.data[i][c]).filter(|v| v.is_finite()).unwrap_or(0.0))
    };
    let plane = |f: &dyn Fn(usize) -> f32| Plane {
        w,
        h,
        data: (0..x0.data.len()).map(f).collect(),
    };
    let sigma = |min: f64, range: f64, radius: i16| {
        long_edge(view) * (min + range * f64::from(radius) / 100.0) / L3_SCALE
    };
    let mut fields = Vec::new();
    if e.glow.amount != 0 {
        let sigma = sigma(0.002, 0.05, e.glow.radius);
        let threshold = perceptual_luma_inv(&DRT_V1, f32::from(e.glow.threshold) / 100.0);
        let rgb: [Plane; 3] = std::array::from_fn(|c| {
            let source = plane(&|i| {
                let px = clean(i);
                match e.glow.mode {
                    GlowMode::Bloom => px[c] * bright_weight(luma(px), threshold),
                    GlowMode::Orton => px[c],
                }
            });
            pyramid_blur(&source, sigma)
        });
        fields.push(image(&rgb));
    }
    if e.halation.amount != 0 {
        let threshold = perceptual_luma_inv(&DRT_V1, HALATION_THRESHOLD);
        let excess = plane(&|i| (luma(clean(i)) - threshold).max(0.0));
        let blurred = gaussian(&excess, sigma(0.001, 0.02, e.halation.radius));
        fields.push(image(&[blurred.clone(), blurred.clone(), blurred]));
    }
    fields
}

/// Runs N16 on one buffer. `light` holds [`prepare_light`] of the same edit; it is needed only
/// while glow or halation is on.
///
/// # Errors
/// [`ExecError::Other`] when the buffer does not match `frame.roi` or an active field is missing.
pub fn apply(
    x0: &Arc<[f32]>,
    e: &Effects,
    frame: &EffectsFrame<'_>,
    light: Option<&GlobalData<LinearImage>>,
) -> Result<EffectsOutput, ExecError> {
    let (glow, halation) = (e.glow.amount != 0, e.halation.amount != 0);
    if !glow && !halation && e.vignette.amount == 0 && e.grain.amount == 0 {
        return Ok(EffectsOutput {
            pixels: Arc::clone(x0),
            non_finite: 0,
            orton_clamped: 0,
        });
    }
    let width = frame.roi.w as usize;
    if x0.len() != width * frame.roi.h as usize * 3 {
        return Err(ExecError::Other("N16 buffer does not match its ROI".into()));
    }
    let field = |index: usize, uv: [f64; 2]| {
        light
            .and_then(|l| l.sample(index, uv))
            .map(|[r, g, b, _]| [r, g, b])
            .ok_or_else(|| ExecError::Other("N16 light field is missing".into()))
    };

    let px_l0 = f64::from(1_u32 << frame.level);
    let grain = GrainField::resolve(
        &e.grain,
        frame.source_fast_hash,
        frame.view_size,
        frame.level,
        frame.resize_scale,
    );
    let tint =
        HALATION_TINT.map(|c| 1.5 * f32::from(e.halation.amount) / 100.0 * c / luma(HALATION_TINT));

    let mut out = x0.to_vec();
    let (non_finite, orton_clamped) = out
        .as_chunks_mut::<3>()
        .0
        .par_iter_mut()
        .enumerate()
        .map(|(i, px)| {
            let mut non_finite = clean_pixel(px);
            let mut clamped = false;
            let s = [
                (f64::from(frame.roi.x) + (i % width) as f64 + 0.5) * px_l0,
                (f64::from(frame.roi.y) + (i / width) as f64 + 0.5) * px_l0,
            ];
            let uv = [
                s[0] / f64::from(frame.source_size.0),
                s[1] / f64::from(frame.source_size.1),
            ];
            if glow {
                (*px, clamped) = apply_glow(*px, field(0, uv)?, &e.glow);
            }
            if halation {
                let [energy, ..] = field(usize::from(glow), uv)?;
                // Outside the kernel support the pixel keeps its bits, including -0.
                if energy != 0.0 {
                    *px = std::array::from_fn(|c| px[c] + tint[c] * energy);
                }
            }
            if (e.vignette.amount != 0 || grain.is_some())
                && let Some(v) = (frame.source_to_view)(s)
            {
                if e.vignette.amount != 0 {
                    let exposure = vignette_gain(v, *px, &e.vignette, frame.view_size);
                    *px = px.map(|x| x * exposure);
                }
                if let Some(grain) = &grain {
                    *px = grain.apply(*px, v.map(|v| v as f32));
                }
            }
            non_finite += clean_pixel(px);
            Ok((non_finite, u64::from(clamped)))
        })
        .try_reduce(|| (0, 0), |a, b| Ok((a.0 + b.0, a.1 + b.1)))?;
    Ok(EffectsOutput {
        pixels: out.into(),
        non_finite,
        orton_clamped,
    })
}

/// NaN/Inf → 0; returns how many components changed.
fn clean_pixel(px: &mut [f32; 3]) -> u64 {
    let mut count = 0;
    for v in px.iter_mut().filter(|v| !v.is_finite()) {
        *v = 0.0;
        count += 1;
    }
    count
}

fn luma(px: [f32; 3]) -> f32 {
    px[0] * Y_REC2020[0] + px[1] * Y_REC2020[1] + px[2] * Y_REC2020[2]
}

fn long_edge(view: (u32, u32)) -> f64 {
    f64::from(view.0.max(view.1))
}

/// `6t⁵ − 15t⁴ + 10t³`.
fn quintic(t: f32) -> f32 {
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

fn image(rgb: &[Plane; 3]) -> LinearImage {
    let [r, g, b] = rgb;
    LinearImage {
        w: r.w as u32,
        h: r.h as u32,
        data: (0..r.data.len())
            .map(|i| [r.data[i], g.data[i], b.data[i], 1.0])
            .collect(),
    }
}

// ---- Glow (§3, §4) ----

/// Soft-knee bright pass weight `w`.
fn bright_weight(y: f32, threshold: f32) -> f32 {
    let k = 0.5 * threshold + 1e-6;
    let soft = (y - threshold + k).clamp(0.0, 2.0 * k).powi(2) / (4.0 * k);
    soft.max(y - threshold) / y.max(1e-6)
}

fn apply_glow(x0: [f32; 3], field: [f32; 3], glow: &Glow) -> ([f32; 3], bool) {
    let amount = f32::from(glow.amount) / 100.0;
    match glow.mode {
        GlowMode::Bloom => (
            std::array::from_fn(|c| x0[c] + 0.6 * amount * field[c]),
            false,
        ),
        GlowMode::Orton => {
            let (q0, residual) = encode(&DRT_V1, x0);
            let (qo, _) = encode(&DRT_V1, field);
            let q1 = std::array::from_fn(|c| {
                if q0[c] < 1.0 {
                    q0[c] + (1.0 - q0[c]) * 0.5 * amount * qo[c].clamp(0.0, 1.0)
                } else {
                    q0[c]
                }
            });
            decode(&DRT_V1, q1, residual)
        }
    }
}

/// Gaussian of `sigma` px: halve until the remaining sigma is ≤ 2 px, blur, then go back up.
/// Each halving and its later bilinear upsampling add 1.75 + 0.75 px² of variance, which is taken
/// off the remaining blur so that the total keeps `sigma`.
fn pyramid_blur(src: &Plane, sigma: f64) -> Plane {
    let mut variance = sigma * sigma;
    let mut sizes = Vec::new();
    let mut level = src.clone();
    while variance > 4.0 {
        sizes.push((level.w, level.h));
        level = downsample13(&level);
        variance = (variance - 2.5) / 4.0;
    }
    let blurred = gaussian(&level, variance.sqrt());
    sizes
        .into_iter()
        .rev()
        .fold(blurred, |p, (w, h)| upsample2x(&p, w, h))
}

/// 13-tap ×2 downsample: 2×2 boxes around the output centre, clamped at the edges.
fn downsample13(src: &Plane) -> Plane {
    const TAPS: [(isize, isize, f32); 13] = [
        (0, 0, 0.125),
        (-1, -1, 0.125),
        (1, -1, 0.125),
        (-1, 1, 0.125),
        (1, 1, 0.125),
        (-2, 0, 0.0625),
        (2, 0, 0.0625),
        (0, -2, 0.0625),
        (0, 2, 0.0625),
        (-2, -2, 0.03125),
        (2, -2, 0.03125),
        (-2, 2, 0.03125),
        (2, 2, 0.03125),
    ];
    let at = |x: usize, y: usize, dx: isize, dy: isize| {
        src.at(
            (2 * x).saturating_add_signed(dx).min(src.w - 1),
            (2 * y).saturating_add_signed(dy).min(src.h - 1),
        )
    };
    Plane::from_fn(src.w.div_ceil(2), src.h.div_ceil(2), |x, y| {
        TAPS.iter()
            .map(|&(dx, dy, weight)| {
                let (x1, y1) = (dx + 1, dy + 1);
                let sum = at(x, y, dx, dy) + at(x, y, x1, dy) + at(x, y, dx, y1) + at(x, y, x1, y1);
                weight * 0.25 * sum
            })
            .sum()
    })
}

/// Bilinear ×2 upsample to `w × h`, texel centres aligned with [`downsample13`].
fn upsample2x(src: &Plane, w: usize, h: usize) -> Plane {
    // The nearer coarse texel weighs 3/4, the other neighbour 1/4.
    let pair = |i: usize, n: usize| {
        let near = i / 2;
        let far = if i.is_multiple_of(2) {
            near.saturating_sub(1)
        } else {
            near + 1
        };
        (near, far.min(n - 1))
    };
    Plane::from_fn(w, h, |x, y| {
        let ((xn, xf), (yn, yf)) = (pair(x, src.w), pair(y, src.h));
        let row = |y| 0.75 * src.at(xn, y) + 0.25 * src.at(xf, y);
        0.75 * row(yn) + 0.25 * row(yf)
    })
}

// ---- Vignette (§7) ----

/// Gain at `v` (V, L0 px) for the pixel `x2`.
fn vignette_gain(v: [f64; 2], x2: [f32; 3], p: &EffVignette, view: (u32, u32)) -> f32 {
    let unit = |value: i16| f32::from(value) / 100.0;
    let size = [f64::from(view.0), f64::from(view.1)];
    let rho = unit(p.roundness);
    let q = if rho < 0.0 { 2.0 - 6.0 * rho } else { 2.0 };
    let sum: f32 = (0..2)
        .map(|i| {
            let u = (2.0 * v[i] / size[i] - 1.0) as f32;
            let aspect = (size[i] / long_edge(view)) as f32;
            let scale = 1.0 + rho.max(0.0) * (aspect - 1.0);
            (u * scale).abs().powf(q)
        })
        .sum();
    let start = 0.35 + 0.9 * unit(p.midpoint);
    let width = 0.05 + 1.15 * unit(p.feather);
    let falloff = quintic(((sum.powf(1.0 / q) - start) / width).clamp(0.0, 1.0));
    let amount = unit(p.amount);
    let gain = (2.0 * amount * falloff).exp2();
    if amount >= 0.0 {
        return gain;
    }
    let t = ((perceptual_luma(&DRT_V1, x2) - 0.6) / 0.4).clamp(0.0, 1.0);
    gain + (1.0 - gain) * unit(p.highlights) * t * t * (3.0 - 2.0 * t)
}

// ---- Grain (§6) ----

/// `pcg3d` (Jarzynski & Olano 2020), wrapping u32.
#[must_use]
pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mix = |[mut x, mut y, mut z]: [u32; 3]| {
        x = x.wrapping_add(y.wrapping_mul(z));
        y = y.wrapping_add(z.wrapping_mul(x));
        z = z.wrapping_add(x.wrapping_mul(y));
        [x, y, z]
    };
    let v = v.map(|v| v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    mix(mix(v).map(|v| v ^ (v >> 16)))
}

/// Roughly Gaussian node value, mean 0 and variance 1.
fn node_value(x: i32, y: i32, seed: u32) -> f32 {
    let [hx, hy, hz] = pcg3d([x.cast_unsigned(), y.cast_unsigned(), seed]);
    let sum: f32 = [hx, hy, hz, hx ^ hy ^ hz]
        .iter()
        .map(|&h| h as f32 / 4_294_967_296.0)
        .sum();
    (sum - 2.0) * 3.0_f32.sqrt()
}

fn value_noise(q: [f32; 2], seed: u32) -> f32 {
    let cell = q.map(f32::floor);
    let [sx, sy] = [quintic(q[0] - cell[0]), quintic(q[1] - cell[1])];
    let [x, y] = cell.map(|c| c as i32);
    let row = |y: i32| {
        let left = node_value(x, y, seed);
        left + (node_value(x.wrapping_add(1), y, seed) - left) * sx
    };
    let (top, bottom) = (row(y), row(y.wrapping_add(1)));
    top + (bottom - top) * sy
}

/// Grain resolved for one image, view and footprint.
#[derive(Debug, Clone, PartialEq)]
pub struct GrainField {
    pub seed: u32,
    /// Cells per L0 pixel in the first octave.
    pub frequency: f32,
    /// L0 weights, including value noise normalisation.
    pub octave_weights: [f32; 3],
    /// `A`.
    pub amplitude: f32,
    /// Number of taps per axis and their spacing in L0 pixels.
    pub sample_count: u32,
    pub sample_step: f32,
    /// Per-axis weights of the inner taps and the two outer taps.
    pub sample_weights: [f32; 2],
}

impl GrainField {
    /// Resolve the canonical L0 field and its CHG-0101 filter.
    /// `None` when neutral or when no octave contributes to the L0 field.
    #[must_use]
    pub fn resolve(
        p: &Grain,
        source_fast_hash: &str,
        view: (u32, u32),
        level: u8,
        resize_scale: f64,
    ) -> Option<Self> {
        if p.amount == 0 {
            return None;
        }
        let cell = long_edge(view) * 1.5e-4 * (f64::from(p.size) / 25.0).exp2();
        let falloff = 0.25 + 0.75 * f64::from(p.roughness) / 100.0;
        // Keep the original L0 field even when the output footprint is wider.
        let weights = [1.0, falloff, falloff * falloff];
        let weights = std::array::from_fn::<_, 3, _>(|o| {
            if cell / f64::from(1 << o) >= 0.5 {
                weights[o]
            } else {
                0.0
            }
        });
        let norm = weights.iter().map(|w| w * w).sum::<f64>().sqrt();
        if norm == 0.0 {
            return None;
        }
        let gain = cell.min(1.0) / (norm * f64::from(VALUE_NOISE_STD));
        let (sample_count, sample_step, sample_weights) = grain_filter(1 << level, resize_scale);
        Some(Self {
            seed: effective_seed(p.seed, source_fast_hash),
            frequency: (1.0 / cell) as f32,
            octave_weights: weights.map(|w| (w * gain) as f32),
            amplitude: 0.10 * f32::from(p.amount) / 100.0,
            sample_count,
            sample_step,
            sample_weights,
        })
    }

    /// Canonical L0 `n` at a V position.
    #[must_use]
    pub fn noise(&self, v: [f32; 2]) -> f32 {
        (0_u32..)
            .zip(self.octave_weights)
            .take_while(|&(_, weight)| weight != 0.0)
            .map(|(o, weight)| {
                let seed = self.seed ^ o.wrapping_mul(0x68E3_1DA4);
                let frequency = self.frequency * (1_u32 << o) as f32;
                weight * value_noise(v.map(|v| v * frequency), seed)
            })
            .sum()
    }

    fn apply(&self, x3: [f32; 3], v: [f32; 2]) -> [f32; 3] {
        let y_lin = luma(x3);
        let black = y_lin < GRAIN_BLACK_Y;
        let (base, y, gain, above) = if black {
            (0.0, 0.0, 0.15 * self.amplitude, 0.0)
        } else {
            let y = perceptual_luma(&DRT_V1, x3);
            let gain = self.amplitude * (4.0 * y * (1.0 - y)).clamp(0.15, 1.0);
            let above = (y_lin - perceptual_luma_inv(&DRT_V1, 1.0)).max(0.0);
            (y_lin, y, gain, above)
        };
        let sample = |v| {
            let delta = gain * self.noise(v);
            if delta == 0.0 {
                base
            } else {
                perceptual_luma_inv(&DRT_V1, y + delta) + above
            }
        };
        let target = if self.sample_count == 1 {
            sample(v)
        } else {
            let last = self.sample_count - 1;
            let center = 0.5 * last as f32;
            let tap = |i| {
                let edge = usize::from(i == 0 || i == last);
                (
                    (i as f32 - center) * self.sample_step,
                    self.sample_weights[edge],
                )
            };
            let mut change = 0.0;
            for j in 0..=last {
                let (dy, wy) = tap(j);
                for i in 0..=last {
                    let (dx, wx) = tap(i);
                    change += wx * wy * (sample([v[0] + dx, v[1] + dy]) - base);
                }
            }
            base + change
        };
        if black {
            return x3.map(|x| x + target);
        }
        let ratio = target / y_lin;
        x3.map(|x| x * ratio)
    }
}

/// Match the second moment of the L0 area footprint. The Lanczos-3 pass has
/// a flat low-frequency response, so this prefilter supplies the attenuation.
fn grain_filter(level_px: u32, resize_scale: f64) -> (u32, f32, [f32; 2]) {
    let level = f64::from(level_px);
    let footprint = level.max(1.0 / resize_scale);
    let limit = f64::from(GRAIN_GRID_WIDTH);
    if footprint >= limit {
        return (
            GRAIN_GRID_WIDTH,
            (footprint / limit) as f32,
            [1.0 / limit as f32; 2],
        );
    }

    // Keep the tap spacing at one L0 pixel and align the grid to the level.
    // A width-n box has variance (n² − 1)/12.
    let inner = level + 2.0 * ((footprint - level) * 0.5).floor();
    if footprint <= inner {
        return (inner as u32, 1.0, [1.0 / inner as f32; 2]);
    }
    let outer = inner + 2.0;
    let mix = (footprint * footprint - inner * inner) / (outer * outer - inner * inner);
    let edge = mix / outer;
    (
        outer as u32,
        1.0,
        [((1.0 - mix) / inner + edge) as f32, edge as f32],
    )
}

/// Saved seed, or the low 32 bits of the P01 hash (`b3:<32 hex>`) mixed with a constant.
fn effective_seed(saved: u32, source_fast_hash: &str) -> u32 {
    if saved != 0 {
        return saved;
    }
    let low = source_fast_hash
        .len()
        .checked_sub(8)
        .and_then(|start| source_fast_hash.get(start..))
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .unwrap_or(0);
    low ^ 0x9E37_79B9
}
