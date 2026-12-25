//! SPEC-P05 T-P05-11 — N08 guided CPU: lưới hệ số toàn ảnh, áp theo tile, cache hệ số và tối ưu
//! dịch exposure (plan §4.2, §10.1, §11; REQ-P05-12..14).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::{ToneConsts, ToneMethodResolved, ToneResolved, apply_gain, log_lum, tone_gain};
use crate::graph::cache::{CacheKey, Roi};
use crate::graph::exec_cpu::ExecError;
pub use crate::ops::guided::{GuidedCoefGrid, guided_coefs, subsample_factor};
use crate::ops::pyramid::Plane;

/// Bán kính guided theo px tại `level`: `r_rel · long_edge_l0 / 2^level` (plan §4.1, REQ-P05-13).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn guided_radius_px(long_edge_l0: u32, level: u8, k: &ToneConsts) -> f32 {
    let scale = 2.0_f64.powi(i32::from(level));
    (f64::from(k.guided_r_rel) * f64::from(long_edge_l0) / scale) as f32
}

#[inline]
fn sanitize_rgb(px: &[f32]) -> [f32; 3] {
    [px[0], px[1], px[2]].map(|v| if v.is_finite() { v } else { 0.0 })
}

/// Trích mặt phẳng log-luminance `ℓ` từ ảnh RGB tuyến tính xen kẽ `w × h`.
/// Giá trị không hữu hạn (`NaN`/`±Inf`) được chuẩn hoá về `0` trước khi tính (REQ-P05-20).
///
/// # Panics
/// Khi `rgb.len() != w * h * 3`.
#[must_use]
pub fn extract_log_lum_plane(rgb: &[f32], w: usize, h: usize) -> Plane {
    assert_eq!(rgb.len(), w * h * 3, "rgb buffer size mismatch");
    if w == 0 || h == 0 {
        return Plane::new(w, h, 0.0);
    }
    let mut data = vec![0.0_f32; w * h];
    let row_floats = w * 3;
    data.par_chunks_mut(w)
        .zip(rgb.par_chunks(row_floats))
        .for_each(|(dst, src_row)| {
            for (o, px) in dst.iter_mut().zip(src_row.chunks_exact(3)) {
                *o = log_lum(sanitize_rgb(px));
            }
        });
    Plane { w, h, data }
}

/// Dựng lưới hệ số fast-guided toàn ảnh cho N08 từ ảnh RGB tuyến tính `full_w × full_h`.
#[must_use]
pub fn build_tone_coef_grid(
    full_rgb: &[f32],
    full_w: usize,
    full_h: usize,
    r_px: f32,
    k: &ToneConsts,
) -> GuidedCoefGrid {
    let l = extract_log_lum_plane(full_rgb, full_w, full_h);
    guided_coefs(&l, r_px, k.guided_eps)
}

/// Áp N08 guided cho một tile `roi` bằng lưới hệ số toàn ảnh `grid` và độ dịch exposure `delta_ev`.
///
/// Khi `tone.is_identity()`, trả về bản sao nguyên bit của `tile_rgb` (REQ-P05-11).
///
/// # Errors
/// Trả [`ExecError::Cancelled`] nếu `cancel` đã kích hoạt, hoặc [`ExecError::Other`] nếu kích
/// thước bộ đệm không khớp `roi`.
pub fn apply_guided_tile(
    tile_rgb: &[f32],
    roi: Roi,
    grid: &GuidedCoefGrid,
    tone: &ToneResolved,
    delta_ev: f32,
    k: &ToneConsts,
    cancel: Option<&CancellationToken>,
) -> Result<Vec<f32>, ExecError> {
    let tile_w = roi.w as usize;
    let tile_h = roi.h as usize;
    let expected = tile_w
        .checked_mul(tile_h)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| ExecError::Other("N08 tile size overflow".into()))?;
    if tile_rgb.len() != expected {
        return Err(ExecError::Other(format!(
            "N08 tile has {} floats, roi {}x{} needs {expected}",
            tile_rgb.len(),
            roi.w,
            roi.h
        )));
    }
    if cancel.is_some_and(CancellationToken::is_cancelled) {
        return Err(ExecError::Cancelled);
    }
    if tone.is_identity() || expected == 0 {
        return Ok(tile_rgb.to_vec());
    }

    let needs_base = tone.a_h != 0.0 || tone.a_s != 0.0;
    let row_floats = tile_w * 3;
    let roi_x = roi.x as usize;
    let roi_y = roi.y as usize;
    let mut out = vec![0.0_f32; expected];

    out.par_chunks_mut(row_floats)
        .zip(tile_rgb.par_chunks(row_floats))
        .enumerate()
        .try_for_each(|(ty, (dst_row, src_row))| {
            if cancel.is_some_and(CancellationToken::is_cancelled) {
                return Err(ExecError::Cancelled);
            }
            let full_y = roi_y + ty;
            for (tx, (dst, src)) in dst_row
                .chunks_exact_mut(3)
                .zip(src_row.chunks_exact(3))
                .enumerate()
            {
                let rgb = sanitize_rgb(src);
                let lv = log_lum(rgb);
                let l3 = if needs_base {
                    let full_x = roi_x + tx;
                    let base = if delta_ev == 0.0 {
                        grid.eval_base(full_x, full_y, lv)
                    } else {
                        grid.eval_base_shifted(full_x, full_y, lv, delta_ev)
                    };
                    tone.map_log_lum(lv, base, k)
                } else {
                    tone.pointwise(lv, k)
                };
                let gain = tone_gain(lv, l3, k);
                dst.copy_from_slice(&apply_gain(rgb, gain));
            }
            Ok(())
        })?;

    Ok(out)
}

/// Khoá cache lưới hệ số N08 (plan §11): `blake3("N08coef" ‖ input_key ‖ level ‖ r_rel ‖ ε ‖ s ‖ method)`.
/// Không phụ thuộc giá trị các slider tone.
#[must_use]
pub fn coef_grid_key(
    input_key_fullframe: &[u8; 32],
    level: u8,
    r_rel: f32,
    eps: f32,
    s: u32,
    method: ToneMethodResolved,
) -> CacheKey {
    let mut h = blake3::Hasher::new();
    h.update(b"N08coef");
    h.update(input_key_fullframe);
    h.update(&[level]);
    h.update(&r_rel.to_le_bytes());
    h.update(&eps.to_le_bytes());
    h.update(&s.to_le_bytes());
    h.update(&[match method {
        ToneMethodResolved::Guided => 0u8,
        ToneMethodResolved::Llf => 1u8,
    }]);
    CacheKey(*h.finalize().as_bytes())
}

/// Thống kê cache lưới hệ số.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoefCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub entries: usize,
}

#[derive(Debug)]
struct CachedGrid {
    grid: Arc<GuidedCoefGrid>,
    built_at_ev: f32,
}

#[derive(Debug, Default)]
struct CacheInner {
    entries: HashMap<CacheKey, CachedGrid>,
    order: VecDeque<CacheKey>,
    hits: u64,
    misses: u64,
}

/// Cache lưới hệ số guided toàn ảnh theo khoá đầu vào + mức EV dựng ban đầu (plan §10.1, §11).
///
/// - Khi chỉ đổi slider tone: cùng khoá và cùng `current_ev` ⇒ cache hit, `delta_ev = 0`.
/// - Khi chỉ đổi `exposure.ev`: cùng khoá đầu vào trước exposure ⇒ cache hit, `delta_ev = current_ev − built_at_ev`,
///   cho phép tái sử dụng lưới qua `b̄' = b̄ + (1 − ā)·Δ`.
#[derive(Debug)]
pub struct GuidedCoefCache {
    capacity: usize,
    inner: Mutex<CacheInner>,
}

impl Default for GuidedCoefCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_CAPACITY)
    }
}

impl GuidedCoefCache {
    pub const DEFAULT_CAPACITY: usize = 16;

    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            inner: Mutex::new(CacheInner::default()),
        }
    }

    /// Lấy lưới từ cache hoặc dựng mới khi miss.
    /// Trả `(grid, delta_ev)` với `delta_ev = current_ev − built_at_ev`.
    pub fn get_or_build(
        &self,
        key: CacheKey,
        current_ev: f32,
        build: impl FnOnce() -> GuidedCoefGrid,
    ) -> (Arc<GuidedCoefGrid>, f32) {
        {
            let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(hit) = guard.entries.get(&key) {
                let grid = Arc::clone(&hit.grid);
                let delta_ev = current_ev - hit.built_at_ev;
                guard.hits += 1;
                return (grid, delta_ev);
            }
        }

        // Dựng ngoài lock để không chặn các tile khác cùng chạy song song.
        let grid_arc = Arc::new(build());

        let mut guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = guard.entries.get(&key) {
            let grid = Arc::clone(&hit.grid);
            let delta_ev = current_ev - hit.built_at_ev;
            guard.hits += 1;
            return (grid, delta_ev);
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
            guard.entries.insert(
                key,
                CachedGrid {
                    grid: Arc::clone(&grid_arc),
                    built_at_ev: current_ev,
                },
            );
        }
        (grid_arc, 0.0)
    }

    #[must_use]
    pub fn stats(&self) -> CoefCacheStats {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        CoefCacheStats {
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
