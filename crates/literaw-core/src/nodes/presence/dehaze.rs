//! SPEC-P05 T-P05-17 — N10 dehaze CPU (He, Sun, Tang 2009 dark channel prior, plan §5.1).
//!
//! Computes image-level normalization `S = p99.5(Y)` and atmospheric light `A` at L3, dark channel
//! `dc` via separable 2D min filter, and cross-guided transmission `t̂` independent of slider `d`.

// Math notation of plan §5.1 (S, A, t, d, w, h).
#![allow(clippy::many_single_char_names, clippy::similar_names)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;

use super::{HazeStats, PresenceConsts};
use crate::graph::cache::CacheKey;
use crate::nodes::tone::Y_REC2020;
use crate::ops::guided::{GuidedCoefGrid, guided_coefs_cross};
use crate::ops::minfilter::min_filter_plane;
use crate::ops::pyramid::Plane;

/// Floor for normalization constant `S` (`2^-8`, plan §5.1).
const NORM_S_FLOOR: f32 = 1.0 / 256.0;
/// Clamping bounds for atmospheric light channels `A_c ∈ [0.05, 1.0]` (plan §5.1).
const ATMOS_MIN: f32 = 0.05;
const ATMOS_MAX: f32 = 1.0;
/// Lower bound multiplier on recovered radiance: `J_c >= 2^-4 · I_c` (plan §5.1).
const RECOVER_FLOOR_RATIO: f32 = 1.0 / 16.0;
/// Minimum edge length kept when downsampling to L3 for `S`/`A` estimation.
const MIN_L3_EDGE: usize = 16;

/// Cached dehaze intermediate data independent of slider `d` (plan §5.1, §11).
#[derive(Debug, Clone, PartialEq)]
pub struct DehazePrepared {
    pub stats: HazeStats,
    pub t_hat_grid: GuidedCoefGrid,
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

/// Cache key for N10 dehaze `t̂` (plan §11): `blake3("N10haze" ‖ input_key ‖ level ‖ ρ ‖ r)`.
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
    h.update(input_key);
    h.update(&[level]);
    h.update(&(rho_px as u64).to_le_bytes());
    h.update(&r_refine_px.to_le_bytes());
    CacheKey(*h.finalize().as_bytes())
}

/// Dark channel min-filter patch radius in pixels: `round(0.0075 · long_edge_px)`.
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

/// Guided filter refinement radius in pixels: `0.02 · long_edge_px`.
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

    let mut y_vals: Vec<f32> = rgb_l3
        .chunks_exact(3)
        .take(n)
        .map(|px| luma_rec2020(finite_nonneg_rgb(px)))
        .collect();
    let norm_s = percentile_f32(&mut y_vals, k.haze_norm_pct).max(NORM_S_FLOOR);

    let inv_s = 1.0 / norm_s;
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
    let dc = min_filter_plane(&min_c, patch_radius_px(long_edge_px, k));

    let top_count = ((n as f64 * f64::from(k.haze_top_frac)).ceil() as usize).clamp(1, n);
    let mut indices: Vec<usize> = (0..n).collect();
    let cmp = |a: &usize, b: &usize| dc.data[*b].total_cmp(&dc.data[*a]).then_with(|| a.cmp(b));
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

/// Prepare slider-independent dehaze intermediates (`S`, `A`, and cross-guided `t̂` grid).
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
    let mut step = 1usize;
    if level < 3 {
        let target_step = 1usize << (3 - level);
        while step < target_step
            && w.div_ceil(step * 2) >= MIN_L3_EDGE
            && h.div_ceil(step * 2) >= MIN_L3_EDGE
        {
            step *= 2;
        }
    }

    let stats = if step > 1 {
        let (wl, hl, rgb_l3) = downsample_rgb_box(rgb, w, h, step);
        estimate_haze_stats(&rgb_l3, wl, hl, long_edge_px / step as f64, k)
    } else {
        estimate_haze_stats(rgb, w, h, long_edge_px, k)
    };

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
    let t_hat_grid = guided_coefs_cross(&guide, &dc, refine_radius_px(long_edge_px, k), k.haze_eps);

    DehazePrepared { stats, t_hat_grid }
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
                    let t_hat = prepared.t_hat_grid.eval_base(x, y, guide);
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
