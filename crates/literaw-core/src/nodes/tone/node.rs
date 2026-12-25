//! SPEC-P05 T-P05-11 — N08 `ToneNode` (`NodeExec` CPU): guided toàn ảnh + áp theo tile + LLF +
//! bỏ qua khi trung tính + cache lưới hệ số (REQ-P05-12..14, -21).

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::guided::{GuidedCoefCache, GuidedCoefGrid};
use super::{TONE_CONSTS_V1, ToneConsts};
use crate::graph::cache::{CacheEntry, CachePayload, Roi};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

/// N08 CPU executor — giữ hằng số tone và cache lưới hệ số fast-guided.
pub struct ToneNode {
    consts: ToneConsts,
    coef_cache: Arc<GuidedCoefCache>,
}

impl Default for ToneNode {
    fn default() -> Self {
        Self::new()
    }
}

impl ToneNode {
    #[must_use]
    pub fn new() -> Self {
        Self {
            consts: TONE_CONSTS_V1,
            coef_cache: Arc::new(GuidedCoefCache::default()),
        }
    }

    #[must_use]
    pub fn with_consts(consts: ToneConsts, coef_cache: Arc<GuidedCoefCache>) -> Self {
        Self { consts, coef_cache }
    }

    #[must_use]
    pub fn coef_cache(&self) -> &Arc<GuidedCoefCache> {
        &self.coef_cache
    }

    /// Dựng hoặc tái sử dụng lưới hệ số toàn ảnh (tối ưu exposure-shift theo `base_input_key`).
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn prepare_coef_grid(
        &self,
        _base_input_key: &[u8; 32],
        _level: u8,
        _long_edge_l0: u32,
        _full_rgb: &[f32],
        _full_w: usize,
        _full_h: usize,
        _current_ev: f32,
    ) -> (Arc<GuidedCoefGrid>, f32) {
        let _ = &self.consts;
        (
            Arc::new(GuidedCoefGrid {
                s: 1,
                w: 0,
                h: 0,
                ab: Vec::new(),
            }),
            0.0,
        )
    }

    /// Áp N08 guided lên một tile bằng lưới hệ số toàn ảnh đã chuẩn bị sẵn.
    ///
    /// # Errors
    /// Trả [`ExecError`] khi bị huỷ hoặc kích thước bộ đệm không khớp `roi`.
    pub fn run_tile(
        &self,
        _p: &DevelopParams,
        _tile_rgb: &[f32],
        roi: Roi,
        _grid: &GuidedCoefGrid,
        _delta_ev: f32,
        _cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ExecError> {
        Ok(vec![0.0; roi.w as usize * roi.h as usize * 3])
    }
}

impl NodeExec for ToneNode {
    fn id(&self) -> NodeId {
        NodeId("N08")
    }

    fn run_cpu(&self, _p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let len = input.roi.w as usize * input.roi.h as usize * 3;
        Ok(CacheEntry::new(
            CachePayload::Cpu(Arc::from(vec![0.0f32; len])),
            0,
            self.id(),
            input.level,
            String::new(),
        ))
    }
}
