//! SPEC-P05 — N08 `ToneNode` CPU: cache lưới bilateral toàn ảnh, áp theo tile và bỏ qua khi trung tính.
//! CHG-0076: guided/LLF chỉ có khi bật `patent-review-filters`.

use std::sync::Arc;

#[cfg(feature = "patent-review-filters")]
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::bilateral::{BilateralCache, apply_tile, validate_rgb};
#[cfg(feature = "patent-review-filters")]
use super::guided::{
    GuidedCoefCache, GuidedCoefGrid, apply_guided_tile, build_tone_coef_grid, coef_grid_key,
    extract_log_lum_plane, guided_radius_px, subsample_factor,
};
#[cfg(feature = "patent-review-filters")]
use super::llf::{self, LLF_CONSTS_V1};
use super::{TONE_CONSTS_V1, ToneConsts, ToneResolved};
#[cfg(feature = "patent-review-filters")]
use super::{ToneMethodResolved, apply_gain, tone_gain};
use crate::graph::cache::{CacheEntry, CachePayload, Roi};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::ops::bilateral_grid::BilateralGrid;
use crate::params::DevelopParams;

/// N08 CPU executor with cached full-image tone grids.
pub struct ToneNode {
    consts: ToneConsts,
    bilateral_cache: BilateralCache,
    #[cfg(feature = "patent-review-filters")]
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
            bilateral_cache: BilateralCache::default(),
            #[cfg(feature = "patent-review-filters")]
            coef_cache: Arc::new(GuidedCoefCache::default()),
        }
    }

    #[cfg(feature = "patent-review-filters")]
    #[must_use]
    pub fn with_consts(consts: ToneConsts, coef_cache: Arc<GuidedCoefCache>) -> Self {
        Self {
            consts,
            coef_cache,
            bilateral_cache: BilateralCache::default(),
        }
    }

    #[cfg(feature = "patent-review-filters")]
    #[must_use]
    pub fn coef_cache(&self) -> &Arc<GuidedCoefCache> {
        &self.coef_cache
    }

    #[cfg(feature = "patent-review-filters")]
    /// Dựng hoặc tái sử dụng lưới hệ số toàn ảnh (tối ưu exposure-shift theo `base_input_key`).
    ///
    /// Trả `(grid, delta_ev)` với `delta_ev = current_ev − built_at_ev` để truyền trực tiếp vào
    /// [`ToneNode::run_tile`].
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn prepare_coef_grid(
        &self,
        base_input_key: &[u8; 32],
        level: u8,
        long_edge_l0: u32,
        full_rgb: &[f32],
        full_w: usize,
        full_h: usize,
        current_ev: f32,
    ) -> (Arc<GuidedCoefGrid>, f32) {
        let r_px = guided_radius_px(long_edge_l0, level, &self.consts);
        let s = subsample_factor(r_px);
        let key = coef_grid_key(
            base_input_key,
            level,
            self.consts.guided_r_rel,
            self.consts.guided_eps,
            s,
            ToneMethodResolved::Guided,
        );
        self.coef_cache.get_or_build(key, current_ev, || {
            build_tone_coef_grid(full_rgb, full_w, full_h, r_px, &self.consts)
        })
    }

    #[cfg(feature = "patent-review-filters")]
    /// Áp N08 guided lên một tile bằng lưới hệ số toàn ảnh đã chuẩn bị sẵn.
    ///
    /// # Errors
    /// Trả [`ExecError`] khi bị huỷ hoặc kích thước bộ đệm không khớp `roi`.
    pub fn run_tile(
        &self,
        p: &DevelopParams,
        tile_rgb: &[f32],
        roi: Roi,
        grid: &GuidedCoefGrid,
        delta_ev: f32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ExecError> {
        let tone = ToneResolved::from_params(&p.tone, &self.consts);
        apply_guided_tile(
            tile_rgb,
            roi,
            grid,
            &tone,
            delta_ev,
            &self.consts,
            Some(cancel),
        )
    }

    /// Prepare a shared bilateral grid for a full N07 frame at the given pyramid level.
    ///
    /// # Errors
    /// Returns an error for inconsistent frame dimensions or cancellation.
    pub fn prepare_bilateral_grid(
        &self,
        rgb: &[f32],
        width: u32,
        height: u32,
        level: u8,
        cancel: &CancellationToken,
    ) -> Result<Arc<BilateralGrid>, ExecError> {
        self.bilateral_cache
            .prepare(rgb, [width, height], level, cancel)
    }

    /// Apply default N08 tone using the tile's full-image coordinates and the shared grid.
    ///
    /// # Errors
    /// Returns an error for an out-of-bounds tile, a mismatched buffer or cancellation.
    pub fn run_bilateral_tile(
        &self,
        p: &DevelopParams,
        tile_rgb: &[f32],
        roi: Roi,
        grid: &BilateralGrid,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ExecError> {
        let [width, height] = grid.size;
        if roi.x.checked_add(roi.w).is_none_or(|edge| edge > width)
            || roi.y.checked_add(roi.h).is_none_or(|edge| edge > height)
        {
            return Err(ExecError::Other(
                "N08 tile lies outside the bilateral grid".into(),
            ));
        }
        validate_rgb(tile_rgb, roi.w, roi.h)?;
        let tone = ToneResolved::from_params(&p.tone, &self.consts);
        apply_tile(tile_rgb, roi, Some(grid), &tone, &self.consts, cancel)
    }

    #[cfg(feature = "patent-review-filters")]
    fn run_llf_frame(
        &self,
        src: &[f32],
        w: usize,
        h: usize,
        tone: &ToneResolved,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ExecError> {
        let l = extract_log_lum_plane(src, w, h);
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let l1 = llf::llf(&l, tone, &self.consts, &LLF_CONSTS_V1);
        let mut out = vec![0.0_f32; src.len()];
        let row_floats = (w * 3).max(1);
        out.par_chunks_mut(row_floats)
            .zip(src.par_chunks(row_floats))
            .enumerate()
            .try_for_each(|(y, (dst_row, src_row))| {
                if cancel.is_cancelled() {
                    return Err(ExecError::Cancelled);
                }
                let row_off = y * w;
                for (x, (dst, px)) in dst_row
                    .chunks_exact_mut(3)
                    .zip(src_row.chunks_exact(3))
                    .enumerate()
                {
                    let rgb = [px[0], px[1], px[2]].map(|v| if v.is_finite() { v } else { 0.0 });
                    let lv = l.data[row_off + x];
                    let l3 = tone.pointwise(l1.data[row_off + x], &self.consts);
                    let g = tone_gain(lv, l3, &self.consts);
                    dst.copy_from_slice(&apply_gain(rgb, g));
                }
                Ok(())
            })?;
        Ok(out)
    }
}

impl NodeExec for ToneNode {
    fn id(&self) -> NodeId {
        NodeId("N08")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let src = match input.inputs {
            [entry] => match &entry.payload {
                CachePayload::Cpu(data) => data,
                _ => return Err(ExecError::Other("N08 needs f32 input".into())),
            },
            _ => return Err(ExecError::Other("N08 needs exactly one input".into())),
        };
        let roi = Roi {
            x: 0,
            y: 0,
            ..input.roi
        };
        validate_rgb(src, roi.w, roi.h)?;

        let tone = ToneResolved::from_params(&p.tone, &self.consts);
        if tone.is_identity() {
            // REQ-P05-11, REQ-P05-21: tham số trung tính ⇒ passthrough cùng payload.
            let bytes = size_of_val(&src[..]) as u64;
            return Ok(CacheEntry::new(
                CachePayload::Cpu(Arc::clone(src)),
                bytes,
                self.id(),
                input.level,
                String::new(),
            ));
        }
        if input.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }

        let out = if src.is_empty() {
            Vec::new()
        } else if tone.a_h == 0.0 && tone.a_s == 0.0 {
            apply_tile(src, roi, None, &tone, &self.consts, input.cancel)?
        } else {
            match tone.method {
                #[cfg(feature = "patent-review-filters")]
                ToneMethodResolved::Guided => {
                    let input_hash = *blake3::hash(bytemuck::cast_slice(src)).as_bytes();
                    #[allow(clippy::cast_possible_truncation)]
                    let r_px = (f64::from(self.consts.guided_r_rel)
                        * f64::from(input.roi.w.max(input.roi.h)))
                        as f32;
                    let s = subsample_factor(r_px);
                    let key = coef_grid_key(
                        &input_hash,
                        input.level,
                        self.consts.guided_r_rel,
                        self.consts.guided_eps,
                        s,
                        ToneMethodResolved::Guided,
                    );
                    let (grid, delta_ev) = self.coef_cache.get_or_build(key, 0.0, || {
                        build_tone_coef_grid(
                            src,
                            roi.w as usize,
                            roi.h as usize,
                            r_px,
                            &self.consts,
                        )
                    });
                    apply_guided_tile(
                        src,
                        roi,
                        &grid,
                        &tone,
                        delta_ev,
                        &self.consts,
                        Some(input.cancel),
                    )?
                }
                #[cfg(feature = "patent-review-filters")]
                ToneMethodResolved::Llf => {
                    self.run_llf_frame(src, roi.w as usize, roi.h as usize, &tone, input.cancel)?
                }
                _ => {
                    let grid =
                        self.prepare_bilateral_grid(src, roi.w, roi.h, input.level, input.cancel)?;
                    apply_tile(src, roi, Some(&grid), &tone, &self.consts, input.cancel)?
                }
            }
        };

        let bytes = size_of_val(out.as_slice()) as u64;
        Ok(CacheEntry::new(
            CachePayload::Cpu(Arc::from(out)),
            bytes,
            self.id(),
            input.level,
            String::new(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::cache::Roi;
    use crate::nodes::demosaic::Quality;
    #[cfg(feature = "patent-review-filters")]
    use crate::params::ToneMethod;

    #[cfg(feature = "patent-review-filters")]
    #[test]
    fn tone_node_llf_and_pointwise_fast_path() {
        let (w, h) = (32u32, 32u32);
        let roi = Roi { x: 0, y: 0, w, h };
        let src: Arc<[f32]> = Arc::from(vec![0.1845_f32; (w * h * 3) as usize]);
        let node = ToneNode::new();
        let cancel = CancellationToken::new();

        // Pointwise-only (whites/blacks/contrast, H=S=0) không chạm coef_cache
        let mut p = DevelopParams::default();
        p.tone.whites = 50;
        p.tone.contrast = 20;
        let entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(Arc::clone(&src)),
            0,
            NodeId("N07"),
            0,
            String::new(),
        ));
        let out = node
            .run_cpu(
                &p,
                NodeInput {
                    inputs: &[Arc::clone(&entry)],
                    roi,
                    level: 0,
                    quality: Quality::Settled,
                    cancel: &cancel,
                },
            )
            .expect("pointwise");
        assert!(matches!(out.payload, CachePayload::Cpu(_)));
        assert_eq!(node.coef_cache().stats().misses, 0);

        // LLF path cũng hoạt động qua ToneNode
        let mut p_llf = DevelopParams::default();
        p_llf.tone.shadows = 50;
        p_llf.tone.method = ToneMethod::Llf;
        let out_llf = node
            .run_cpu(
                &p_llf,
                NodeInput {
                    inputs: &[entry],
                    roi,
                    level: 0,
                    quality: Quality::Export,
                    cancel: &cancel,
                },
            )
            .expect("llf");
        let CachePayload::Cpu(d) = &out_llf.payload else {
            panic!("cpu payload");
        };
        assert!(d.iter().all(|v| v.is_finite()));
    }

    // TC-INT-PIPE-012: 1 luồng vs 4 luồng rayon cho kết quả bit-identical
    #[test]
    fn guided_is_bit_identical_across_rayon_threads() {
        let (w, h) = (96u32, 64u32);
        let roi = Roi { x: 0, y: 0, w, h };
        let (wu, hu) = (w as usize, h as usize);
        #[allow(clippy::cast_precision_loss)]
        let src: Arc<[f32]> = Arc::from(
            (0..wu * hu)
                .flat_map(|i| {
                    let v = 0.05 + 0.5 * ((i % wu) as f32 / wu as f32);
                    [v * 1.1, v, v * 0.8]
                })
                .collect::<Vec<_>>(),
        );
        let mut p = DevelopParams::default();
        p.tone.highlights = -60;
        p.tone.shadows = 70;
        p.tone.contrast = 15;
        #[cfg(feature = "patent-review-filters")]
        {
            p.tone.method = ToneMethod::Guided;
        }

        let run = |threads| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("pool")
                .install(|| {
                    let node = ToneNode::new();
                    let entry = Arc::new(CacheEntry::new(
                        CachePayload::Cpu(Arc::clone(&src)),
                        0,
                        NodeId("N07"),
                        0,
                        String::new(),
                    ));
                    let cancel = CancellationToken::new();
                    let out = node
                        .run_cpu(
                            &p,
                            NodeInput {
                                inputs: &[entry],
                                roi,
                                level: 0,
                                quality: Quality::Export,
                                cancel: &cancel,
                            },
                        )
                        .expect("run");
                    let CachePayload::Cpu(d) = &out.payload else {
                        panic!("cpu");
                    };
                    d.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
                })
        };
        assert_eq!(run(1), run(4));
    }
}
