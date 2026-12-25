//! SPEC-P05 T-P05-11 — N08 guided CPU: lưới hệ số toàn ảnh, áp theo tile, cache hệ số và tối ưu
//! dịch exposure (plan §4.2, §10.1, §11; REQ-P05-12..14).

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{ToneConsts, ToneMethodResolved, ToneResolved};
use crate::graph::cache::{CacheKey, Roi};
use crate::graph::exec_cpu::ExecError;
pub use crate::ops::guided::{GuidedCoefGrid, guided_coefs, subsample_factor};
use crate::ops::pyramid::Plane;

/// Bán kính guided theo px tại `level`: `r_rel · long_edge_l0 / 2^level` (plan §4.1, REQ-P05-13).
#[must_use]
pub fn guided_radius_px(_long_edge_l0: u32, _level: u8, _k: &ToneConsts) -> f32 {
    0.0
}

/// Trích mặt phẳng log-luminance `ℓ` từ ảnh RGB tuyến tính xen kẽ `w × h`.
#[must_use]
pub fn extract_log_lum_plane(_rgb: &[f32], w: usize, h: usize) -> Plane {
    Plane::new(w, h, 0.0)
}

/// Dựng lưới hệ số fast-guided toàn ảnh cho N08 từ ảnh RGB tuyến tính `full_w × full_h`.
#[must_use]
pub fn build_tone_coef_grid(
    _full_rgb: &[f32],
    _full_w: usize,
    _full_h: usize,
    _r_px: f32,
    _k: &ToneConsts,
) -> GuidedCoefGrid {
    GuidedCoefGrid {
        s: 1,
        w: 0,
        h: 0,
        ab: Vec::new(),
    }
}

/// Áp N08 guided cho một tile `roi` bằng lưới hệ số toàn ảnh `grid` và độ dịch exposure `delta_ev`.
///
/// # Errors
/// Trả [`ExecError::Cancelled`] nếu `cancel` đã kích hoạt, hoặc [`ExecError::Other`] nếu kích
/// thước bộ đệm không khớp `roi`.
pub fn apply_guided_tile(
    _tile_rgb: &[f32],
    roi: Roi,
    _grid: &GuidedCoefGrid,
    _tone: &ToneResolved,
    _delta_ev: f32,
    _k: &ToneConsts,
    _cancel: Option<&CancellationToken>,
) -> Result<Vec<f32>, ExecError> {
    Ok(vec![0.0; roi.w as usize * roi.h as usize * 3])
}

/// Khoá cache lưới hệ số N08 (plan §11): `blake3("N08coef" ‖ input_key ‖ level ‖ r_rel ‖ ε ‖ s ‖ method)`.
/// Không phụ thuộc giá trị các slider tone.
#[must_use]
pub fn coef_grid_key(
    _input_key_fullframe: &[u8; 32],
    _level: u8,
    _r_rel: f32,
    _eps: f32,
    _s: u32,
    _method: ToneMethodResolved,
) -> CacheKey {
    CacheKey([0u8; 32])
}

/// Thống kê cache lưới hệ số.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoefCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub entries: usize,
}

/// Cache lưới hệ số guided toàn ảnh theo khoá đầu vào + mức EV dựng ban đầu (plan §10.1, §11).
#[derive(Debug)]
pub struct GuidedCoefCache {
    _capacity: usize,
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
            _capacity: capacity,
        }
    }

    /// Lấy lưới từ cache hoặc dựng mới khi miss.
    /// Trả `(grid, delta_ev)` với `delta_ev = current_ev − built_at_ev`.
    pub fn get_or_build(
        &self,
        _key: CacheKey,
        _current_ev: f32,
        build: impl FnOnce() -> GuidedCoefGrid,
    ) -> (Arc<GuidedCoefGrid>, f32) {
        (Arc::new(build()), 0.0)
    }

    #[must_use]
    pub fn stats(&self) -> CoefCacheStats {
        CoefCacheStats::default()
    }

    pub fn clear(&self) {}
}
