//! SPEC-P07 T-P07-04 — N11 CPU: vibrance → saturation (P05) → HSL 8 dải trên pixel RGB interleaved.
use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use rayon::prelude::*;

use super::bands::BandCenters;
use super::{HslResolved, hsl_apply};
use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::registry::NodeId;
use crate::nodes::presence::{SKIN_BAND_V1, VIBSAT_CONSTS_V1};
use crate::ops::vibsat;
use crate::params::DevelopParams;

/// N11 CPU executor; giữ bảng Oklab và tâm dải đã tính sẵn.
pub struct HslNode {
    work: OklabWork,
    centers: BandCenters,
}

impl HslNode {
    /// # Errors
    /// [`ExecError::Other`] nếu ma trận Oklab không dựng được.
    pub fn new() -> Result<Self, ExecError> {
        let work = OklabWork::new().map_err(|e| ExecError::Other(e.to_string()))?;
        Ok(Self {
            work,
            centers: BandCenters::compute(),
        })
    }
}

impl NodeExec for HslNode {
    fn id(&self) -> NodeId {
        NodeId("N11")
    }

    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let src = match input.inputs {
            [entry] => match &entry.payload {
                CachePayload::Cpu(data) => data,
                _ => return Err(ExecError::Other("N11 needs f32 input".into())),
            },
            _ => return Err(ExecError::Other("N11 needs exactly one input".into())),
        };
        let row = input.roi.w as usize;
        let n = row * input.roi.h as usize * 3;
        if src.len() != n {
            return Err(ExecError::Other(format!(
                "N11 input has {} floats, roi needs {n}",
                src.len()
            )));
        }
        let hsl = HslResolved::from_params(&p.hsl, p.vibrance, p.saturation);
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
                    let rgb =
                        [px_in[0], px_in[1], px_in[2]].map(|v| if v.is_finite() { v } else { 0.0 });
                    let v = vibsat::apply(
                        &self.work,
                        rgb,
                        p.vibrance,
                        p.saturation,
                        &VIBSAT_CONSTS_V1,
                        &SKIN_BAND_V1,
                    );
                    // REQ-P07-08: 8 dải HSL bằng 0 ⇒ bỏ qua HSL (giữ nguyên bit).
                    let o = if hsl.has_bands() {
                        hsl_apply(&self.work, &self.centers, &hsl, v.map(f64::from))
                    } else {
                        v.map(f64::from)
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
    use crate::params::{Hsl, HslBand};
    use tokio_util::sync::CancellationToken;

    fn run(
        node: &HslNode,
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
            _ => unreachable!("N11 trả f32"),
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

    // TC-UNIT-CURVE-011: params mặc định ⇒ N11 bỏ qua, đầu ra bằng đầu vào (ΔE00 < 0,01)
    #[test]
    fn default_params_are_identity() {
        let node = HslNode::new().unwrap();
        let px = patches();
        let out = run(&node, &DevelopParams::default(), roi(5, 1), px.clone()).unwrap();
        assert_eq!(out, px);
    }

    // AC-P07-01: vibrance +50 rồi HSL Cam S −20 ⇒ khớp bước CPU vibsat → hsl (±1e-6)
    #[test]
    fn vibsat_then_hsl_order() {
        let node = HslNode::new().unwrap();
        let p = DevelopParams {
            vibrance: 50,
            hsl: Hsl {
                orange: HslBand { h: 0, s: -20, l: 0 },
                ..Hsl::default()
            },
            ..DevelopParams::default()
        };
        let px = patches();
        let out = run(&node, &p, roi(5, 1), px.clone()).unwrap();
        let work = OklabWork::new().unwrap();
        let hsl = HslResolved::from_params(&p.hsl, p.vibrance, p.saturation);
        for (i, rgb) in px.chunks_exact(3).enumerate() {
            let v = vibsat::apply(
                &work,
                [rgb[0], rgb[1], rgb[2]],
                50,
                0,
                &VIBSAT_CONSTS_V1,
                &SKIN_BAND_V1,
            );
            let want = hsl_apply(&work, &node.centers, &hsl, v.map(f64::from));
            for c in 0..3 {
                let got = f64::from(out[i * 3 + c]);
                assert!(
                    (got - want[c]).abs() < 1e-6,
                    "px {i} ch {c}: {got} vs {}",
                    want[c]
                );
            }
        }
    }

    // TC-INT-PIPE-019 (CPU): NaN/±Inf/0/±2¹⁶/laser một kênh ⇒ đầu ra hữu hạn; xám tuyệt đối giữ 0
    #[test]
    fn stress_inputs_stay_finite() {
        let node = HslNode::new().unwrap();
        let p = DevelopParams {
            vibrance: 100,
            saturation: 100,
            hsl: Hsl {
                orange: HslBand {
                    h: 100,
                    s: 100,
                    l: 100,
                },
                ..Hsl::default()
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
        let node = HslNode::new().unwrap();
        assert!(run(&node, &DevelopParams::default(), roi(2, 1), vec![0.0; 3]).is_err());
    }
}
