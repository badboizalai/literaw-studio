//! SPEC-P05 T-P05-17, T-P05-31 — N10 dehaze CPU (plan §5.1, CHG-0076 §4.4).
//!
//! Computes image-level normalization `S = p99.5(Y)`, atmospheric light `A` and the haze field `t̂`,
//! all independent of slider `d`. By default `t̂` is a luminance-percentile veil on coarse L3 cells;
//! `patent-review-filters` switches to the dark channel prior with guided refinement.

// Math notation of plan §5.1 (S, A, t, d, w, h).
#![allow(clippy::many_single_char_names, clippy::similar_names)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;

use super::{HazeStats, PresenceConsts};
use crate::graph::cache::CacheKey;
#[cfg(not(feature = "patent-review-filters"))]
use crate::mask::refine::{JointBilateral, joint_bilateral_multi};
use crate::nodes::tone::Y_REC2020;
#[cfg(feature = "patent-review-filters")]
use crate::ops::{
    guided::{GuidedCoefGrid, guided_coefs_cross},
    minfilter::min_filter_plane,
    pyramid::Plane,
};

/// Floor for normalization constant `S` (`2^-8`, plan §5.1).
const NORM_S_FLOOR: f32 = 1.0 / 256.0;
/// Clamping bounds for atmospheric light channels `A_c ∈ [0.05, 1.0]` (plan §5.1).
const ATMOS_MIN: f32 = 0.05;
const ATMOS_MAX: f32 = 1.0;
/// Lower bound multiplier on recovered radiance: `J_c >= 2^-4 · I_c` (plan §5.1).
const RECOVER_FLOOR_RATIO: f32 = 1.0 / 16.0;
/// Minimum edge length kept when downsampling to L3 for `S`/`A` estimation.
const MIN_L3_EDGE: usize = 16;

/// Algorithm label in the cache key.
#[cfg(feature = "patent-review-filters")]
const ALGORITHM: &[u8] = b"dcp";
#[cfg(not(feature = "patent-review-filters"))]
const ALGORITHM: &[u8] = b"lum_veil";
/// Smallest veil cell edge (px at L3), so that a full cell gives the percentile 16 samples.
#[cfg(not(feature = "patent-review-filters"))]
const MIN_CELL: usize = 4;
/// Weight every neighbor cell keeps, so a pixel unlike all of them gets the bilinear veil.
#[cfg(not(feature = "patent-review-filters"))]
const MIN_RANGE_WEIGHT: f32 = 1e-3;

/// Haze field `t̂` evaluated per pixel.
#[cfg(feature = "patent-review-filters")]
pub type HazeGrid = GuidedCoefGrid;
#[cfg(not(feature = "patent-review-filters"))]
pub type HazeGrid = VeilGrid;

/// Veil on coarse cells: the share of airlight in each cell, in `[0, 1]`.
#[cfg(not(feature = "patent-review-filters"))]
#[derive(Debug, Clone, PartialEq)]
pub struct VeilGrid {
    w: usize,
    h: usize,
    /// Cell edge in pixels of the rendered level.
    spacing: f32,
    /// Veil and Oklab lightness of each cell.
    cells: Vec<[f32; 2]>,
}

#[cfg(not(feature = "patent-review-filters"))]
impl VeilGrid {
    /// Veil at the center of pixel `(x, y)`: joint bilateral upsampling (Kopf et al. 2007) from the
    /// four nearest cells, so haze does not leak across a depth edge. `luma` is `Y/S` of the pixel.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(crate) fn eval_base(&self, x: usize, y: usize, luma: f32) -> f32 {
        let axis = |i: usize, n: usize| {
            let u = ((i as f32 + 0.5) / self.spacing - 0.5).clamp(0.0, (n - 1) as f32);
            let (i0, f) = (u as usize, u.fract());
            [(i0, 1.0 - f), ((i0 + 1).min(n - 1), f)]
        };
        let lightness = luma.cbrt();
        let columns = axis(x, self.w);
        let (mut sum, mut norm) = (0.0, 0.0);
        for (j, wy) in axis(y, self.h) {
            for (i, wx) in columns {
                let [veil, cell_lightness] = self.cells[j * self.w + i];
                let range = (cell_lightness - lightness) / JointBilateral::SIGMA_R;
                let weight = wx * wy * ((-0.5 * range * range).exp() + MIN_RANGE_WEIGHT);
                sum += weight * veil;
                norm += weight;
            }
        }
        sum / norm
    }
}

/// Cached dehaze intermediate data independent of slider `d` (plan §5.1, §11).
#[derive(Debug, Clone, PartialEq)]
pub struct DehazePrepared {
    pub stats: HazeStats,
    pub t_hat_grid: HazeGrid,
}

/// Statistics for [`DehazeCache`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DehazeCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub entries: usize,
}

#[derive(Debug, Default)]
struct CacheInner {
    entries: HashMap<CacheKey, Arc<DehazePrepared>>,
    order: VecDeque<CacheKey>,
    hits: u64,
    misses: u64,
}

/// Cache of [`DehazePrepared`] keyed by input image + geometry (`t̂` independent of `d`, plan §11).
#[derive(Debug)]
pub struct DehazeCache {
    capacity: usize,
    inner: Mutex<CacheInner>,
}

impl Default for DehazeCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl DehazeCache {
    pub const DEFAULT_CAPACITY: usize = 16;

    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            inner: Mutex::new(CacheInner::default()),
        }
    }

    /// Return cached [`DehazePrepared`] or build outside the lock on a miss.
    pub fn get_or_build(
        &self,
        key: CacheKey,
        build: impl FnOnce() -> DehazePrepared,
    ) -> Arc<DehazePrepared> {
        {
            let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(hit) = guard.entries.get(&key) {
                let hit = Arc::clone(hit);
                guard.hits += 1;
                return hit;
            }
        }

        let built = Arc::new(build());

        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = guard.entries.get(&key) {
            let hit = Arc::clone(hit);
            guard.hits += 1;
            return hit;
        }
        guard.misses += 1;
        if self.capacity > 0 {
            while guard.entries.len() >= self.capacity {
                if let Some(oldest) = guard.order.pop_front() {
                    guard.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            guard.order.push_back(key);
            guard.entries.insert(key, Arc::clone(&built));
        }
        built
    }

    #[must_use]
    pub fn stats(&self) -> DehazeCacheStats {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        DehazeCacheStats {
            hits: guard.hits,
            misses: guard.misses,
            entries: guard.entries.len(),
        }
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.entries.clear();
        guard.order.clear();
    }
}

/// Cache key for N10 dehaze `t̂` (plan §11): `blake3("N10haze" ‖ algorithm ‖ input_key ‖ level ‖ ρ ‖ r)`.
/// Independent of slider value `d`.
#[must_use]
pub fn dehaze_cache_key(
    input_key: &[u8; 32],
    level: u8,
    rho_px: usize,
    r_refine_px: f32,
) -> CacheKey {
    let mut h = blake3::Hasher::new();
    h.update(b"N10haze");
    h.update(ALGORITHM);
    h.update(input_key);
    h.update(&[level]);
    h.update(&(rho_px as u64).to_le_bytes());
    h.update(&r_refine_px.to_le_bytes());
    CacheKey(*h.finalize().as_bytes())
}

/// Haze patch radius in pixels (the edge of a veil cell): `round(0.0075 · long_edge_px)`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn patch_radius_px(long_edge_px: f64, k: &PresenceConsts) -> usize {
    if !long_edge_px.is_finite() || long_edge_px <= 0.0 {
        return 0;
    }
    (f64::from(k.haze_patch_rel) * long_edge_px)
        .round()
        .max(0.0) as usize
}

/// Edge-aware refinement radius in pixels: `0.02 · long_edge_px`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn refine_radius_px(long_edge_px: f64, k: &PresenceConsts) -> f32 {
    if !long_edge_px.is_finite() || long_edge_px <= 0.0 {
        return 0.0;
    }
    (f64::from(k.haze_refine_r_rel) * long_edge_px) as f32
}

#[inline]
fn finite_nonneg_rgb(px: &[f32]) -> [f32; 3] {
    [px[0], px[1], px[2]].map(|v| if v.is_finite() && v > 0.0 { v } else { 0.0 })
}

#[inline]
fn luma_rec2020(rgb: [f32; 3]) -> f32 {
    Y_REC2020[0] * rgb[0] + Y_REC2020[1] * rgb[1] + Y_REC2020[2] * rgb[2]
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn percentile_f32(values: &mut [f32], pct: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_unstable_by(f32::total_cmp);
    let max_idx = (values.len() - 1) as f64;
    let pos = (max_idx * f64::from(pct) / 100.0).clamp(0.0, max_idx);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = (pos - lo as f64) as f32;
    values[lo] + (values[hi] - values[lo]) * frac
}

/// Downsample interleaved RGB by `step × step` box average (deterministic f64 accumulation).
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn downsample_rgb_box(rgb: &[f32], w: usize, h: usize, step: usize) -> (usize, usize, Vec<f32>) {
    if step <= 1 || w == 0 || h == 0 {
        return (w, h, rgb.to_vec());
    }
    let w_s = w.div_ceil(step);
    let h_s = h.div_ceil(step);
    let mut out = vec![0.0_f32; w_s * h_s * 3];
    out.par_chunks_mut(w_s * 3)
        .enumerate()
        .for_each(|(gy, row)| {
            let y0 = gy * step;
            let y1 = (y0 + step).min(h);
            for (gx, dst) in row.chunks_exact_mut(3).enumerate() {
                let x0 = gx * step;
                let x1 = (x0 + step).min(w);
                let mut sum = [0.0_f64; 3];
                for y in y0..y1 {
                    let row_off = y * w * 3;
                    for x in x0..x1 {
                        let px = finite_nonneg_rgb(&rgb[row_off + x * 3..row_off + x * 3 + 3]);
                        sum[0] += f64::from(px[0]);
                        sum[1] += f64::from(px[1]);
                        sum[2] += f64::from(px[2]);
                    }
                }
                let area = ((y1 - y0) * (x1 - x0)) as f64;
                dst[0] = (sum[0] / area) as f32;
                dst[1] = (sum[1] / area) as f32;
                dst[2] = (sum[2] / area) as f32;
            }
        });
    (w_s, h_s, out)
}

/// Estimate `S = p99.5(Y)` and atmospheric light `A` on an L3 RGB image (plan §5.1, §12).
///
/// `A` averages the 0.1% haziest pixels: the brightest luminances up to `S` (anything above counts
/// as clipped), or the largest dark channel behind `patent-review-filters`.
#[cfg_attr(not(feature = "patent-review-filters"), allow(unused_variables))]
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn estimate_haze_stats(
    rgb_l3: &[f32],
    w: usize,
    h: usize,
    long_edge_px: f64,
    k: &PresenceConsts,
) -> HazeStats {
    let n = w.saturating_mul(h);
    if n == 0 || rgb_l3.len() < n * 3 {
        return HazeStats {
            norm_s: NORM_S_FLOOR,
            atmos: [ATMOS_MAX; 3],
        };
    }

    let luma: Vec<f32> = rgb_l3
        .chunks_exact(3)
        .take(n)
        .map(|px| luma_rec2020(finite_nonneg_rgb(px)))
        .collect();
    let norm_s = percentile_f32(&mut luma.clone(), k.haze_norm_pct).max(NORM_S_FLOOR);

    #[cfg(not(feature = "patent-review-filters"))]
    let score: Vec<f32> = luma
        .iter()
        .map(|&y| if y > norm_s { -1.0 } else { y })
        .collect();
    #[cfg(feature = "patent-review-filters")]
    let inv_s = 1.0 / norm_s;
    #[cfg(feature = "patent-review-filters")]
    let min_c = Plane {
        w,
        h,
        data: rgb_l3
            .chunks_exact(3)
            .take(n)
            .map(|px| {
                let c = finite_nonneg_rgb(px);
                c[0].min(c[1]).min(c[2]) * inv_s
            })
            .collect(),
    };
    #[cfg(feature = "patent-review-filters")]
    let score = min_filter_plane(&min_c, patch_radius_px(long_edge_px, k)).data;

    let top_count = ((n as f64 * f64::from(k.haze_top_frac)).ceil() as usize).clamp(1, n);
    let mut indices: Vec<usize> = (0..n).collect();
    let cmp = |a: &usize, b: &usize| score[*b].total_cmp(&score[*a]).then_with(|| a.cmp(b));
    if top_count < n {
        indices.select_nth_unstable_by(top_count - 1, cmp);
    }
    let top = &mut indices[..top_count];
    top.sort_unstable();

    let mut sum = [0.0_f64; 3];
    for &idx in top.iter() {
        let off = idx * 3;
        let px = finite_nonneg_rgb(&rgb_l3[off..off + 3]);
        sum[0] += f64::from(px[0]) / f64::from(norm_s);
        sum[1] += f64::from(px[1]) / f64::from(norm_s);
        sum[2] += f64::from(px[2]) / f64::from(norm_s);
    }
    let denom = top_count as f64;
    let atmos = [
        ((sum[0] / denom) as f32).clamp(ATMOS_MIN, ATMOS_MAX),
        ((sum[1] / denom) as f32).clamp(ATMOS_MIN, ATMOS_MAX),
        ((sum[2] / denom) as f32).clamp(ATMOS_MIN, ATMOS_MAX),
    ];

    HazeStats { norm_s, atmos }
}

/// Box reduction to L3, stopping sooner for images too small to estimate stable percentiles.
pub(crate) fn analysis_level(w: usize, h: usize, level: u8) -> u8 {
    let mut analysis = level;
    while analysis < 3 {
        let step = 1 << (analysis + 1 - level);
        if w.div_ceil(step) < MIN_L3_EDGE || h.div_ceil(step) < MIN_L3_EDGE {
            break;
        }
        analysis += 1;
    }
    analysis
}

/// Use a veil prepared at the analysis level with the pixel coordinates of the rendered level.
#[cfg(not(feature = "patent-review-filters"))]
pub(super) fn rescale_veil(
    mut haze: Arc<DehazePrepared>,
    analysis_level: u8,
    render_level: u8,
) -> Arc<DehazePrepared> {
    if analysis_level != render_level {
        Arc::make_mut(&mut haze).t_hat_grid.spacing *=
            2.0_f32.powi(i32::from(analysis_level) - i32::from(render_level));
    }
    haze
}

/// Prepare slider-independent dehaze intermediates (`S`, `A`, and the `t̂` grid).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn prepare_dehaze(
    rgb: &[f32],
    w: usize,
    h: usize,
    long_edge_px: f64,
    level: u8,
    k: &PresenceConsts,
) -> DehazePrepared {
    let step = 1 << (analysis_level(w, h, level) - level);
    let (wl, hl, rgb_l3) = downsample_rgb_box(rgb, w, h, step);
    let edge_l3 = long_edge_px / step as f64;
    let stats = estimate_haze_stats(&rgb_l3, wl, hl, edge_l3, k);
    #[cfg(feature = "patent-review-filters")]
    let t_hat_grid = dark_channel_grid(rgb, w, h, long_edge_px, &stats, k);
    #[cfg(not(feature = "patent-review-filters"))]
    let t_hat_grid = veil_grid(&rgb_l3, wl, hl, edge_l3, step, &stats, k);

    DehazePrepared { stats, t_hat_grid }
}

/// Veil `V = p5(Y) / Y(A)` per cell of an L3 image, smoothed between cells of similar brightness.
/// `step` is the downsampling factor from the rendered level to that image.
#[cfg(not(feature = "patent-review-filters"))]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn veil_grid(
    rgb_l3: &[f32],
    w: usize,
    h: usize,
    long_edge_px: f64,
    step: usize,
    stats: &HazeStats,
    k: &PresenceConsts,
) -> VeilGrid {
    let cell = patch_radius_px(long_edge_px, k).max(MIN_CELL);
    let (gw, gh) = (w.div_ceil(cell), h.div_ceil(cell));
    let airlight = luma_rec2020(stats.atmos);
    let (mut veil, guide): (Vec<f32>, Vec<[f32; 3]>) = (0..gw * gh)
        .into_par_iter()
        .map(|i| {
            let (x0, y0) = (i % gw * cell, i / gw * cell);
            let mut luma = Vec::with_capacity(cell * cell);
            for y in y0..(y0 + cell).min(h) {
                let row = &rgb_l3[(y * w + x0) * 3..(y * w + (x0 + cell).min(w)) * 3];
                let normalized = |px| luma_rec2020(finite_nonneg_rgb(px)) / stats.norm_s;
                luma.extend(row.chunks_exact(3).map(normalized));
            }
            let mean = luma.iter().sum::<f32>() / luma.len() as f32;
            let low = percentile_f32(&mut luma, k.haze_veil_pct);
            // Oklab lightness of a neutral is the cube root of its luminance.
            ((low / airlight).min(1.0), [mean.cbrt(), 0.0, 0.0])
        })
        .unzip();
    let sigma = refine_radius_px(long_edge_px, k) / (2 * cell) as f32;
    joint_bilateral_multi(&mut [&mut veil], &guide, gw as u32, gh as u32, sigma);
    VeilGrid {
        w: gw,
        h: gh,
        spacing: (cell * step) as f32,
        cells: veil.iter().zip(&guide).map(|(v, g)| [*v, g[0]]).collect(),
    }
}

/// Cross-guided `t̂` from the dark channel of `I/A` (He, Sun, Tang 2009).
#[cfg(feature = "patent-review-filters")]
fn dark_channel_grid(
    rgb: &[f32],
    w: usize,
    h: usize,
    long_edge_px: f64,
    stats: &HazeStats,
    k: &PresenceConsts,
) -> GuidedCoefGrid {
    let n = w.saturating_mul(h);
    let inv_s = 1.0 / stats.norm_s;
    let inv_a = stats.atmos.map(|a| 1.0 / a);

    let mut guide_data = vec![0.0_f32; n];
    let mut ratio_data = vec![0.0_f32; n];
    guide_data
        .par_chunks_mut(w.max(1))
        .zip(ratio_data.par_chunks_mut(w.max(1)))
        .zip(rgb.par_chunks((w * 3).max(1)))
        .for_each(|((g_row, r_row), rgb_row)| {
            for ((g, r), px) in g_row
                .iter_mut()
                .zip(r_row.iter_mut())
                .zip(rgb_row.chunks_exact(3))
            {
                let i = finite_nonneg_rgb(px).map(|v| v * inv_s);
                *g = luma_rec2020(i);
                *r = (i[0] * inv_a[0]).min(i[1] * inv_a[1]).min(i[2] * inv_a[2]);
            }
        });

    let guide = Plane {
        w,
        h,
        data: guide_data,
    };
    let ratio = Plane {
        w,
        h,
        data: ratio_data,
    };
    let dc = min_filter_plane(&ratio, patch_radius_px(long_edge_px, k));
    guided_coefs_cross(&guide, &dc, refine_radius_px(long_edge_px, k), k.haze_eps)
}

/// Apply N10 dehaze (`d = dehaze / 100.0`) using precomputed `S`, `A`, and `t̂` grid (plan §5.1).
#[must_use]
pub fn apply_dehaze(
    rgb: &[f32],
    w: usize,
    h: usize,
    d: f32,
    prepared: &DehazePrepared,
    k: &PresenceConsts,
) -> Vec<f32> {
    apply_dehaze_at(rgb, [w, h], [0, 0], d, prepared, k)
}

pub(super) fn apply_dehaze_at(
    rgb: &[f32],
    [w, h]: [usize; 2],
    [origin_x, origin_y]: [usize; 2],
    d: f32,
    prepared: &DehazePrepared,
    k: &PresenceConsts,
) -> Vec<f32> {
    if d == 0.0 || w == 0 || h == 0 || rgb.is_empty() {
        return rgb.to_vec();
    }

    let s = prepared.stats.norm_s;
    let inv_s = 1.0 / s;
    let atmos = prepared.stats.atmos;
    let row_floats = w * 3;
    let mut out = vec![0.0_f32; rgb.len()];

    if d > 0.0 {
        let omega_d = k.haze_omega * d;
        let t0 = k.haze_t0;
        out.par_chunks_mut(row_floats)
            .zip(rgb.par_chunks(row_floats))
            .enumerate()
            .for_each(|(y, (dst_row, src_row))| {
                for (x, (dst, src)) in dst_row
                    .chunks_exact_mut(3)
                    .zip(src_row.chunks_exact(3))
                    .enumerate()
                {
                    let i = finite_nonneg_rgb(src).map(|v| v * inv_s);
                    let guide = luma_rec2020(i);
                    let t_hat = prepared
                        .t_hat_grid
                        .eval_base(origin_x + x, origin_y + y, guide);
                    let t = (1.0 - omega_d * t_hat).max(t0);
                    for c in 0..3 {
                        let recovered =
                            ((i[c] - atmos[c]) / t + atmos[c]).max(RECOVER_FLOOR_RATIO * i[c]);
                        dst[c] = recovered * s;
                    }
                }
            });
    } else {
        let tau = (1.0 + k.haze_neg_veil * d).max(0.0);
        let one_minus_tau = 1.0 - tau;
        out.par_chunks_mut(row_floats)
            .zip(rgb.par_chunks(row_floats))
            .for_each(|(dst_row, src_row)| {
                for (dst, src) in dst_row.chunks_exact_mut(3).zip(src_row.chunks_exact(3)) {
                    let i = finite_nonneg_rgb(src).map(|v| v * inv_s);
                    for c in 0..3 {
                        let veiled = (tau * i[c] + one_minus_tau * atmos[c]).max(0.0);
                        dst[c] = veiled * s;
                    }
                }
            });
    }

    out
}
