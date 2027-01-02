//! SPEC-P07 T-P07-08 — N12 CPU: Color grading 3-way trên pixel RGB interleaved.
use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use rayon::prelude::*;

use super::GradingResolved;
use super::masks::GRADING_CONSTS;
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

/// N12 CPU executor; giữ bảng Oklab dùng cho tint.
pub struct GradingNode {
    work: OklabWork,
}

impl GradingNode {
    /// # Errors
    /// [`ExecError::Other`] nếu ma trận Oklab không dựng được.
    pub fn new() -> Result<Self, ExecError> {
        let work = OklabWork::new().map_err(|e| ExecError::Other(e.to_string()))?;
        Ok(Self { work })
    }
}

impl NodeExec for GradingNode {
    fn id(&self) -> NodeId {
        NodeId("N12")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let src = match input.inputs {
            [entry] => match &entry.payload {
                CachePayload::Cpu(data) => data,
                _ => return Err(ExecError::Other("N12 needs f32 input".into())),
            },
            _ => return Err(ExecError::Other("N12 needs exactly one input".into())),
        };
        let row = input.roi.w as usize;
        let n = row * input.roi.h as usize * 3;
        if src.len() != n {
            return Err(ExecError::Other(format!(
                "N12 input has {} floats, roi needs {n}",
                src.len()
            )));
        }
        let grading = GradingResolved::from_params(&p.grading);
        // REQ-P07-08: grading trung tính ⇒ bỏ qua (blending/balance không ảnh hưởng).
        let skip = grading.is_identity();
        let mut out = vec![0.0f32; n];
        let row_floats = (row * 3).max(1);
        out.par_chunks_mut(row_floats)
            .zip(src.par_chunks(row_floats))
            .try_for_each(|(row_out, row_in)| {
                if input.cancel.is_cancelled() {
                    return Err(ExecError::Cancelled);
                }
                for (px_in, px_out) in row_in.chunks_exact(3).zip(row_out.chunks_exact_mut(3)) {
                    // REQ-P07-15: NaN/±Inf coi = 0 trước khi xử lý.
                    let rgb = [px_in[0], px_in[1], px_in[2]]
                        .map(|v| if v.is_finite() { f64::from(v) } else { 0.0 });
                    let o = if skip {
                        rgb
                    } else {
                        grading.apply(&self.work, &GRADING_CONSTS, rgb)
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    for (dst, x) in px_out.iter_mut().zip(o) {
                        *dst = x as f32;
                    }
                }
                Ok(())
            })?;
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
    use crate::params::{Grading, Wheel};
    use tokio_util::sync::CancellationToken;

    fn run(
        node: &GradingNode,
        p: &DevelopParams,
        roi: Roi,
        px: Vec<f32>,
    ) -> Result<Vec<f32>, ExecError> {
        let entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(Arc::from(px)),
            0,
            NodeId("N11"),
            0,
            String::new(),
        ));
        let token = CancellationToken::new();
        let out = node.run_cpu(
            p,
            NodeInput {
                inputs: &[entry],
                roi,
                level: 0,
                quality: Quality::Export,
                cancel: &token,
            },
        )?;
        match &out.payload {
            CachePayload::Cpu(d) => Ok(d.to_vec()),
            _ => unreachable!("N12 trả f32"),
        }
    }

    fn roi(w: u32, h: u32) -> Roi {
        Roi { x: 0, y: 0, w, h }
    }

    fn patches() -> Vec<f32> {
        vec![
            0.0, 0.0, 0.0, 0.18, 0.18, 0.18, 1.0, 0.5, 0.2, 0.2, 0.6, 0.9, 2.5, 0.1, 0.05,
        ]
    }

    // TC-INT-HSL-001 (phần N12): params mặc định ⇒ N12 skipped, đầu ra bit-identical
    #[test]
    fn default_params_are_skipped() {
        let node = GradingNode::new().unwrap();
        let px = patches();
        let out = run(&node, &DevelopParams::default(), roi(5, 1), px.clone()).unwrap();
        assert_eq!(out, px);
    }

    // TC-INT-HSL-001 (phần N12): chỉ đổi blending/balance ⇒ vẫn skipped
    #[test]
    fn blending_and_balance_only_are_skipped() {
        let node = GradingNode::new().unwrap();
        let p = DevelopParams {
            grading: Grading {
                blending: 70,
                balance: -40,
                ..Grading::default()
            },
            ..DevelopParams::default()
        };
        let px = patches();
        let out = run(&node, &p, roi(5, 1), px.clone()).unwrap();
        assert_eq!(out, px);
    }

    // TC-INT-HSL-001 (phần N12): wheel khác 0 ⇒ không skip, đầu ra đổi
    #[test]
    fn non_neutral_grading_changes_output() {
        let node = GradingNode::new().unwrap();
        let p = DevelopParams {
            grading: Grading {
                mids: Wheel { h: 0, s: 0, l: 50 },
                ..Grading::default()
            },
            ..DevelopParams::default()
        };
        let px = patches();
        let out = run(&node, &p, roi(5, 1), px.clone()).unwrap();
        assert_ne!(out, px);
    }

    // TC-INT-PIPE-019 (CPU, N12): NaN/±Inf/0/±2¹⁶/laser ⇒ đầu ra hữu hạn; xám tuyệt đối giữ 0
    #[test]
    fn stress_inputs_stay_finite() {
        let node = GradingNode::new().unwrap();
        let wheel = || Wheel {
            h: 210,
            s: 100,
            l: 100,
        };
        let p = DevelopParams {
            grading: Grading {
                shadows: wheel(),
                mids: wheel(),
                highlights: wheel(),
                global: wheel(),
                ..Grading::default()
            },
            ..DevelopParams::default()
        };
        let vals = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            0.0,
            -65536.0,
            65536.0,
            1e4,
        ];
        let px: Vec<f32> = vals
            .iter()
            .flat_map(|&v| [v, 0.0, 0.0])
            .chain([0.0; 3])
            .collect();
        let out = run(&node, &p, roi(8, 1), px).unwrap();
        assert!(out.iter().all(|v| v.is_finite()), "{out:?}");
        assert_eq!(&out[out.len() - 3..], &[0.0, 0.0, 0.0]);
    }

    #[test]
    fn rejects_bad_length() {
        let node = GradingNode::new().unwrap();
        assert!(run(&node, &DevelopParams::default(), roi(2, 1), vec![0.0; 3]).is_err());
    }
}
