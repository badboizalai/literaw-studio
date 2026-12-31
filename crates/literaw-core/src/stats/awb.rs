//! SPEC-P05 T-P05-20 — Auto WB (shades-of-gray p = 6, loại trừ, `AutoWbCache`, plan §2.4).
use std::borrow::Borrow;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use literaw_color::dng::CameraColorModel;
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::{D65_XY, Mat3, mat_vec};
use rayon::prelude::*;

use crate::geom::VignetteParamsGpu;
use crate::graph::RenderCtx;
use crate::nodes::color_base::ColorBaseSource;
use crate::nodes::tone::Y_REC2020;
pub use crate::nodes::wb::{AWB_CONSTS_V1, AwbConsts};
use crate::nodes::wb::{
    TEMP_RANGE, TINT_RANGE, WbResolved, WbSource, multipliers_from_temp_tint,
    temp_tint_from_multipliers,
};
use crate::ops::skin::{SKIN_BAND_V1, weight_oklch};
use crate::pyramid::PreviewPyramid;

/// Số mục mặc định của [`AutoWbCache`].
pub const DEFAULT_AWB_CACHE_CAP: usize = 64;

const IDENTITY_MAT3: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Cache kết quả Auto WB theo khóa N04@L3 (plan §2.4, §11; thread-safe, bounded LRU).
#[derive(Debug)]
pub struct AutoWbCache {
    cap: usize,
    inner: Mutex<LruInner>,
}

#[derive(Debug, Default)]
struct LruInner {
    tick: u64,
    map: HashMap<[u8; 32], (u64, WbResolved)>,
}

impl Default for AutoWbCache {
    fn default() -> Self {
        Self::new(DEFAULT_AWB_CACHE_CAP)
    }
}

impl AutoWbCache {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            cap: capacity.max(1),
            inner: Mutex::new(LruInner::default()),
        }
    }

    #[must_use]
    pub fn get(&self, key: &[u8; 32]) -> Option<WbResolved> {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.tick = guard.tick.wrapping_add(1);
        let tick = guard.tick;
        let entry = guard.map.get_mut(key)?;
        entry.0 = tick;
        Some(entry.1)
    }

    pub fn insert(&self, key: [u8; 32], value: WbResolved) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.tick = guard.tick.wrapping_add(1);
        let tick = guard.tick;
        if !guard.map.contains_key(&key)
            && guard.map.len() >= self.cap
            && let Some(oldest) = guard
                .map
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| *k)
        {
            guard.map.remove(&oldest);
        }
        guard.map.insert(key, (tick, value));
    }

    /// Trả kết quả trong cache nếu có; nếu miss thì tính ngoài lock rồi lưu lại.
    pub fn get_or_compute(
        &self,
        key: [u8; 32],
        compute: impl FnOnce() -> WbResolved,
    ) -> WbResolved {
        if let Some(hit) = self.get(&key) {
            return hit;
        }
        let val = compute();
        self.insert(key, val);
        val
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .map
            .len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.map.clear();
    }
}

/// A sensor value from here up counts as clipped.
const CLIP_LEVEL: f32 = 0.98;

/// Auto WB of one N04 seed, shared by preview and export (REQ-P05-05, T-P05-35). `pyramid`
/// gives the preview seed (N02 applied, `vignette` names it) and only runs on a cache miss.
///
/// The preview pyramid carries no clip mask, so an L3 pixel counts as clipped if any L1 pixel
/// under it reaches [`CLIP_LEVEL`].
///
/// shortcut: a pixel lifted past the level by N02 counts too; take the N04 clip mask once the
/// pyramid keeps it.
///
/// # Errors
/// Whatever `pyramid` returns.
pub fn seed_auto_wb<P: Borrow<PreviewPyramid>, E>(
    ctx: &RenderCtx,
    color: &ColorBaseSource,
    vignette: Option<&VignetteParamsGpu>,
    pyramid: impl FnOnce() -> Result<P, E>,
) -> Result<WbResolved, E> {
    static CACHE: OnceLock<AutoWbCache> = OnceLock::new();
    let cache = CACHE.get_or_init(AutoWbCache::default);
    let as_shot = color.wb_as_shot.unwrap_or_default();
    let mut h = blake3::Hasher::new();
    h.update(b"awb-l3-v1");
    h.update(ctx.source_fast_hash.as_bytes());
    h.update(ctx.decoder_version.as_bytes());
    h.update(&color.camera_model_hash());
    h.update(bytemuck::bytes_of(&as_shot));
    if let Some(v) = vignette.filter(|v| v.enabled != 0 && v.v != 0.0) {
        h.update(bytemuck::bytes_of(&v.v));
        h.update(bytemuck::bytes_of(&v.k));
        // Preview rescales the radius from its level size; ignore the float rounding.
        h.update(&v.r_norm.round().to_le_bytes());
    }
    let key = *h.finalize().as_bytes();
    if let Some(hit) = cache.get(&key) {
        return Ok(hit);
    }
    let pyramid = pyramid()?;
    let pixels = analysis_pixels(pyramid.borrow());
    let auto = auto_wb(&pixels, as_shot, &color.model, &AWB_CONSTS_V1);
    cache.insert(key, auto);
    Ok(auto)
}

/// L3 RGB with the clip mask of the L1 block under each pixel in A; empty if not resident.
fn analysis_pixels(pyramid: &PreviewPyramid) -> Vec<[f32; 4]> {
    let (Some(l1), Some(l3)) = (pyramid.level(1), pyramid.level(3)) else {
        return Vec::new();
    };
    let mut out = l3.data.clone();
    let (w1, w3) = (l1.w as usize, l3.w as usize);
    for (i, px) in l1.data.iter().enumerate() {
        if px[..3].iter().any(|&c| c >= CLIP_LEVEL)
            && let Some(cell) = out.get_mut(i / w1 / 4 * w3 + i % w1 / 4)
        {
            cell[3] = 1.0;
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Candidate {
    x_b: [f32; 3],
    y_b: f32,
    chroma: f32,
    is_skin: bool,
}

fn oklab_work() -> Option<&'static OklabWork> {
    static WORK: OnceLock<Option<OklabWork>> = OnceLock::new();
    WORK.get_or_init(|| OklabWork::new().ok()).as_ref()
}

#[allow(clippy::cast_possible_truncation)]
fn normalize_as_shot(as_shot: [f32; 3], model: &CameraColorModel) -> [f32; 3] {
    if as_shot.iter().all(|c| c.is_finite() && *c > 0.0) {
        return [as_shot[0] / as_shot[1], 1.0, as_shot[2] / as_shot[1]];
    }
    model.neutral_for_xy(D65_XY).map_or([1.0; 3], |cn| {
        [(1.0 / cn[0]) as f32, 1.0, (1.0 / cn[2]) as f32]
    })
}

fn finalize_auto(model: &CameraColorModel, mul: [f32; 3]) -> WbResolved {
    let (raw_temp, raw_tint, converged) = temp_tint_from_multipliers(model, mul);
    let temp_k = if raw_temp.is_finite() {
        raw_temp.clamp(f64::from(TEMP_RANGE.0), f64::from(TEMP_RANGE.1))
    } else {
        5500.0
    };
    let tint = if raw_tint.is_finite() {
        raw_tint.clamp(f64::from(TINT_RANGE.0), f64::from(TINT_RANGE.1))
    } else {
        0.0
    };
    let clamped = !converged
        || (temp_k - raw_temp).abs() > f64::EPSILON
        || (tint - raw_tint).abs() > f64::EPSILON;
    let mul = if clamped {
        multipliers_from_temp_tint(model, temp_k, tint)
    } else {
        mul
    };
    WbResolved {
        mul,
        temp_k,
        tint,
        source: WbSource::Auto,
    }
}

fn percentile_f32(vals: &mut [f32], frac: f64) -> f32 {
    let n = vals.len();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let idx = (((n - 1) as f64) * frac.clamp(0.0, 1.0)).floor() as usize;
    *vals.select_nth_unstable_by(idx, f32::total_cmp).1
}

#[inline]
fn pow_p(x: f64, p: f64) -> f64 {
    if (p - 6.0).abs() < f64::EPSILON {
        let x2 = x * x;
        x2 * x2 * x2
    } else {
        x.powf(p)
    }
}

/// Ước lượng thô shades-of-gray trên các pixel chưa clip (bước tiền cân bằng để loại trừ
/// theo hue da có nghĩa ngay cả khi `as_shot` lệch xa nguồn sáng thật).
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn coarse_prebalance(l3_rgba: &[[f32; 4]], m_as: [f32; 3], p: f64) -> [f32; 3] {
    let mut sum = [0.0_f64; 3];
    let mut count = 0_u64;
    for &[r, g, b, a] in l3_rgba {
        if a != 0.0 || !r.is_finite() || !g.is_finite() || !b.is_finite() {
            continue;
        }
        let xr = (f64::from(r) * f64::from(m_as[0])).max(0.0);
        let xg = f64::from(g).max(0.0);
        let xb = (f64::from(b) * f64::from(m_as[2])).max(0.0);
        if xr + xg + xb <= 0.0 {
            continue;
        }
        sum[0] += pow_p(xr, p);
        sum[1] += pow_p(xg, p);
        sum[2] += pow_p(xb, p);
        count += 1;
    }
    if count == 0 {
        return m_as;
    }
    let inv_n = 1.0 / (count as f64);
    let inv_p = 1.0 / p;
    let e = sum.map(|s| (s * inv_n).powf(inv_p));
    if !e.iter().all(|v| v.is_finite() && *v > 0.0) {
        return m_as;
    }
    let mr = f64::from(m_as[0]) * (e[1] / e[0]);
    let mb = f64::from(m_as[2]) * (e[1] / e[2]);
    if mr.is_finite() && mr > 0.0 && mb.is_finite() && mb > 0.0 {
        [mr as f32, 1.0, mb as f32]
    } else {
        m_as
    }
}

#[allow(clippy::cast_possible_truncation)]
fn eval_chunk(
    chunk: &[[f32; 4]],
    m_ref: [f32; 3],
    cam_to_work: &Mat3,
    oklab: &OklabWork,
    skin_cut: f32,
) -> Vec<Candidate> {
    let y_coeff = Y_REC2020.map(f64::from);
    let mut candidates = Vec::with_capacity(chunk.len());
    for &[r, g, b, a] in chunk {
        if a != 0.0 || !r.is_finite() || !g.is_finite() || !b.is_finite() {
            continue;
        }
        let x_b = [(r * m_ref[0]).max(0.0), g.max(0.0), (b * m_ref[2]).max(0.0)];
        let work = mat_vec(cam_to_work, x_b.map(f64::from));
        let y_b = y_coeff[0] * work[0] + y_coeff[1] * work[1] + y_coeff[2] * work[2];
        if !y_b.is_finite() || y_b <= 0.0 {
            continue;
        }
        let lab = oklab.from_work(work);
        let l = lab[0] as f32;
        let c = lab[1].hypot(lab[2]) as f32;
        let is_skin = if c > SKIN_BAND_V1.c_lo.0
            && c < SKIN_BAND_V1.c_hi.1
            && l > SKIN_BAND_V1.l_lo.0
            && l < SKIN_BAND_V1.l_hi.1
        {
            let h_deg = lab[2].atan2(lab[1]).to_degrees() as f32;
            weight_oklch(l, c, h_deg, &SKIN_BAND_V1) > skin_cut
        } else {
            false
        };
        candidates.push(Candidate {
            x_b,
            y_b: y_b as f32,
            chroma: c,
            is_skin,
        });
    }
    candidates
}

/// Ước lượng Auto WB bằng shades-of-gray `p = 6` trên ảnh L3 đầu ra N04 (RGBA camera-native,
/// kênh `A != 0` là pixel clip), nhân `as_shot` trước khi lọc (REQ-P05-05, plan §2.4).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn auto_wb(
    l3_rgba: &[[f32; 4]],
    as_shot: [f32; 3],
    model: &CameraColorModel,
    k: &AwbConsts,
) -> WbResolved {
    let m_as = normalize_as_shot(as_shot, model);
    let p = k.p.max(1.0);
    let m_ref = coarse_prebalance(l3_rgba, m_as, p);
    let cn_ref = [1.0 / f64::from(m_ref[0]), 1.0, 1.0 / f64::from(m_ref[2])];
    let white_xy = model.xy_for_neutral(cn_ref).map_or(D65_XY, |(xy, _)| xy);
    let cam_to_work = model
        .cam_to_work(white_xy)
        .or_else(|_| model.cam_to_work(D65_XY))
        .unwrap_or(IDENTITY_MAT3);
    let Some(oklab) = oklab_work() else {
        return finalize_auto(model, m_as);
    };

    let eval = |chunk| eval_chunk(chunk, m_ref, &cam_to_work, oklab, k.skin_cut);
    let chunks: Vec<_> = if l3_rgba.len() >= 16_384 {
        l3_rgba.par_chunks(4096).map(eval).collect()
    } else {
        vec![eval(l3_rgba)]
    };
    // Traverse the indexed chunks in pixel order without copying candidates.
    let candidates = || chunks.iter().flatten();
    let mut percentiles = Vec::with_capacity(chunks.iter().map(Vec::len).sum());
    percentiles.extend(candidates().map(|c| c.y_b));
    if percentiles.is_empty() {
        return finalize_auto(model, m_as);
    }

    let p99_y = percentile_f32(&mut percentiles, 0.99);
    let y_min = k.dark_frac * p99_y;

    percentiles.clear();
    percentiles.extend(candidates().filter(|c| c.y_b >= y_min).map(|c| c.chroma));
    if percentiles.is_empty() {
        return finalize_auto(model, m_as);
    }
    let chroma_max = percentile_f32(&mut percentiles, 1.0 - f64::from(k.chroma_top));

    let accumulate = |strict: bool| -> ([f64; 3], u64) {
        let mut sum = [0.0_f64; 3];
        let mut count = 0_u64;
        for c in candidates() {
            if c.y_b < y_min {
                continue;
            }
            if strict && (c.is_skin || c.chroma > chroma_max) {
                continue;
            }
            sum[0] += pow_p(f64::from(c.x_b[0]), p);
            sum[1] += pow_p(f64::from(c.x_b[1]), p);
            sum[2] += pow_p(f64::from(c.x_b[2]), p);
            count += 1;
        }
        (sum, count)
    };

    let (mut sum, mut count) = accumulate(true);
    if count == 0 {
        (sum, count) = accumulate(false);
    }
    if count == 0 {
        return finalize_auto(model, m_as);
    }

    let inv_n = 1.0 / (count as f64);
    let inv_p = 1.0 / p;
    let e = sum.map(|s| (s * inv_n).powf(inv_p));
    if !e.iter().all(|v| v.is_finite() && *v > 0.0) {
        return finalize_auto(model, m_as);
    }

    let cn = [cn_ref[0] * (e[0] / e[1]), 1.0, cn_ref[2] * (e[2] / e[1])];
    let mul = [(1.0 / cn[0]) as f32, 1.0, (1.0 / cn[2]) as f32];
    finalize_auto(model, mul)
}
