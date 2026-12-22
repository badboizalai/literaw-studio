//! SPEC-P06 T-P06-06 — N09 CPU: đường cong trong Π, kênh độc lập, bỏ qua khi trung tính (REQ-P06-09/-10/-14).
use std::sync::Arc;

use literaw_color::curvespace;
use literaw_color::drt::DRT_V1;
use rayon::prelude::*;

use super::CURVE_CONSTS;
use super::bake::{CurveResolved, lut_lookup};
use super::parametric::ParametricCurve;
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

/// N09 CPU executor (không trạng thái).
pub struct CurveNode;

impl NodeExec for CurveNode {
    fn id(&self) -> NodeId {
        NodeId("N09")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let src = match input.inputs {
            [entry] => match &entry.payload {
                CachePayload::Cpu(data) => data,
                _ => return Err(ExecError::Other("N09 needs f32 input".into())),
            },
            _ => return Err(ExecError::Other("N09 needs exactly one input".into())),
        };
        let row = input.roi.w as usize * 3;
        if src.len() != row * input.roi.h as usize {
            return Err(ExecError::Other(format!(
                "N09 input has {} floats, roi needs {}",
                src.len(),
                row * input.roi.h as usize
            )));
        }
        let cur = CurveResolved::from_params(&p.curve, &CURVE_CONSTS);
        if cur.is_identity() {
            // REQ-P06-10: trung tính ⇒ đầu ra là đầu vào (cùng payload).
            let bytes = size_of_val(&src[..]) as u64;
            return Ok(CacheEntry::new(
                CachePayload::Cpu(Arc::clone(src)),
                bytes,
                self.id(),
                input.level,
                String::new(),
            ));
        }
        let lut = cur.bake();
        // Kênh không có đường cong riêng và phần chung là đồng nhất ⇒ giữ nguyên q (REQ-P06-09).
        let shared_id = cur.rgb.is_none()
            && cur.fade_b == 0.0
            && cur.parametric == ParametricCurve::new(0, 0, 0, 0, [0.25, 0.5, 0.75], &CURVE_CONSTS);
        let live = [0, 1, 2].map(|c| cur.ch[c].is_some() || !shared_id);

        let mut out = vec![0.0f32; src.len()];
        // Song song theo hàng; `collect` giữ thứ tự hàng ⇒ tổng đếm xác định.
        let counts = out
            .par_chunks_mut(row.max(1))
            .zip(src.par_chunks(row.max(1)))
            .map(|(dst, s)| -> Result<(u64, u64), ExecError> {
                if input.cancel.is_cancelled() {
                    return Err(ExecError::Cancelled);
                }
                let (mut nonfinite_in, mut clamped_out) = (0u64, 0u64);
                for (px_in, px_out) in s.chunks_exact(3).zip(dst.chunks_exact_mut(3)) {
                    let x = [px_in[0], px_in[1], px_in[2]];
                    nonfinite_in += u64::from(x.iter().any(|v| !v.is_finite()));
                    let (mut q, res) = curvespace::encode(&DRT_V1, x);
                    for (c, qc) in q.iter_mut().enumerate() {
                        if live[c] {
                            *qc = lut_lookup(&lut[..], c, *qc);
                        }
                    }
                    let (y, clamped) = curvespace::decode(&DRT_V1, q, res);
                    clamped_out += u64::from(clamped);
                    px_out.copy_from_slice(&y);
                }
                Ok((nonfinite_in, clamped_out))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (nonfinite_in, clamped_out) =
            counts.iter().fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
        tracing::debug!(nonfinite_in, clamped_out, "N09 đếm");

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
    use crate::nodes::curve::CURVE_CONSTS;
    use crate::nodes::curve::bake::{CurveResolved, lut_lookup};
    use crate::nodes::demosaic::Quality;
    use literaw_color::curvespace;
    use literaw_color::drt::DRT_V1;
    use tokio_util::sync::CancellationToken;

    fn run(
        node: &CurveNode,
        p: &DevelopParams,
        roi: Roi,
        px: Vec<f32>,
    ) -> Result<Vec<f32>, ExecError> {
        let entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(Arc::from(px)),
            0,
            NodeId("N10"),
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
            _ => unreachable!("N09 trả f32"),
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

    // TC-UNIT-CURVE-007: chỉ đặt curve.r ⇒ q_G, q_B không đổi trong Π (chỉ LUT kênh R được tra).
    #[test]
    fn only_red_curve_leaves_green_blue_bit_identical_in_pi() {
        let mut p = DevelopParams::default();
        p.curve.r = vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]];
        let px = patches();
        let out = run(&CurveNode, &p, roi(5, 1), px.clone()).unwrap();
        let lut = CurveResolved::from_params(&p.curve, &CURVE_CONSTS).bake();
        for (xi, xo) in px.chunks_exact(3).zip(out.chunks_exact(3)) {
            let (q, res) = curvespace::encode(&DRT_V1, [xi[0], xi[1], xi[2]]);
            let qr = lut_lookup(&lut[..], 0, q[0]);
            let (want, _) = curvespace::decode(&DRT_V1, [qr, q[1], q[2]], res);
            assert_eq!(xo, want);
        }
    }

    // TC-INT-CRV-001: params trung tính ⇒ N09 bỏ qua, payload đầu ra là cùng Arc với đầu vào.
    #[test]
    fn neutral_params_pass_input_through() {
        let node = CurveNode;
        let arc: Arc<[f32]> = Arc::from(patches());
        let entry = Arc::new(CacheEntry::new(
            CachePayload::Cpu(arc.clone()),
            0,
            NodeId("N10"),
            0,
            String::new(),
        ));
        let token = CancellationToken::new();
        let out = node
            .run_cpu(
                &DevelopParams::default(),
                NodeInput {
                    inputs: &[entry],
                    roi: roi(5, 1),
                    level: 0,
                    quality: Quality::Export,
                    cancel: &token,
                },
            )
            .unwrap();
        match &out.payload {
            CachePayload::Cpu(d) => assert!(Arc::ptr_eq(d, &arc)),
            _ => unreachable!("N09 trả f32"),
        }
    }

    // TC-INT-PIPE-019 (phần N09): NaN/±Inf đầu vào ⇒ đầu ra hữu hạn.
    #[test]
    fn nonfinite_input_gives_finite_output() {
        let mut p = DevelopParams::default();
        p.curve.rgb = vec![[0.0, 0.1], [1.0, 0.9]];
        let px = vec![f32::NAN, 0.2, f32::INFINITY, f32::NEG_INFINITY, 0.5, 1.0e5];
        let out = run(&CurveNode, &p, roi(2, 1), px).unwrap();
        assert!(out.iter().all(|v| v.is_finite()));
    }
}
