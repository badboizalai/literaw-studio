//! SPEC-P05 T-P05-07: giai đoạn H `off`/`clip` (plan §3) và nối hook N04 của P03.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::sync::Arc;

use literaw_color::oklab::OklabWork;
use literaw_core::graph::cache::{CachePayload, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{
    CLIP_FRAC, DemosaicNode, DemosaicSource, HighlightStage, Quality,
};
use literaw_core::nodes::highlight::HighlightRecon;
use literaw_core::params::{DevelopParams, HlReconstruct};
use tokio_util::sync::CancellationToken;

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
const WB: [f32; 3] = [2.0, 1.0, 1.5];
const L_MIN: f32 = CLIP_FRAC;

/// Chạy `apply` trên tile 12×12 phẳng; mẫu CFA tại (2, 2) (kênh R) bị clip.
fn apply(mode: HlReconstruct, px: [f32; 3]) -> Vec<[f32; 3]> {
    let mut data = vec![0.5_f32; 144];
    data[2 * 12 + 2] = WB[0];
    let m = NormMosaic {
        data: &data,
        width: 12,
        height: 12,
        cfa: &RGGB,
        wb_ref: WB,
    };
    let mut rgb = vec![px; 144];
    HighlightRecon.apply(mode, &m, &mut rgb);
    rgb
}

// TC-UNIT-TONE-001: clip — A ≠ 0 (khối 3×3 quanh (2,2)) ⇒ trung tính; A = 0 giữ nguyên bit.
#[test]
fn clip_neutralises_only_clipped_pixels() {
    let px = [1.7, 1.0, 1.2];
    let out = apply(HlReconstruct::Clip, px);
    for (i, got) in out.iter().enumerate() {
        let (x, y) = (i % 12, i / 12);
        let clipped = (1..=3).contains(&x) && (1..=3).contains(&y);
        let want = if clipped { [L_MIN; 3] } else { px };
        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "({x}, {y})");
    }
    // Chỉ kẹp xuống: kênh dưới L_min không bị nâng.
    let low = apply(HlReconstruct::Clip, [1.7, 0.4, 1.2])[13];
    assert_eq!(low.map(f32::to_bits), [L_MIN, 0.4, L_MIN].map(f32::to_bits));
}

// TC-UNIT-TONE-001: off = identity.
#[test]
fn off_is_identity() {
    let px = [1.7_f32, 1.0, 1.2];
    let out = apply(HlReconstruct::Off, px);
    assert!(
        out.iter()
            .all(|p| p.map(f32::to_bits) == px.map(f32::to_bits))
    );
}

/// N04 (mặc định, không `with_highlight`) trên dải xám HDR 0,4 → 4,0, clip tại cảm biến trước WB.
fn run_ramp(mode: HlReconstruct, w: u32, h: u32) -> Vec<f32> {
    let mosaic: Vec<u16> = (0..w * h)
        .map(|i| {
            let (y, x) = (i / w, i % w);
            let scene = 0.4 + 3.6 * x as f32 / (w - 1) as f32;
            let raw = (scene / WB[usize::from(RGGB.color_at(y, x))]).min(1.0);
            (raw * 16_000.0).round() as u16
        })
        .collect();
    let node = DemosaicNode::new(Arc::new(DemosaicSource {
        mosaic: mosaic.into(),
        width: w,
        height: h,
        cfa: RGGB,
        black_per_cfa: vec![0.0; 4],
        white: 16_000.0,
        wb_ref: WB,
        partial: false,
    }));
    let mut p = DevelopParams::default();
    p.exposure.hl_reconstruct = mode;
    let token = CancellationToken::new();
    let render = || {
        let input = NodeInput {
            inputs: &[],
            roi: Roi { x: 0, y: 0, w, h },
            level: 0,
            quality: Quality::Settled,
            cancel: &token,
        };
        node.run_cpu(&p, input).unwrap()
    };
    render(); // Khung đầu luôn half-size (bỏ qua giai đoạn H).
    let entry = render();
    match &entry.payload {
        CachePayload::Cpu(d) => d.to_vec(),
        _ => unreachable!("N04 trả f32"),
    }
}

// TC-GOLD-TONE-002 (phần clip): vùng cháy trung tính (C Oklab ≤ 0,01), không viền magenta.
#[test]
fn clip_leaves_no_magenta_on_a_neutral_highlight_ramp() {
    let (w, h) = (384_u32, 48_u32);
    let oklab = OklabWork::new().unwrap();
    // Chroma lớn nhất sau cân bằng as-shot (×wb_ref), bỏ viền ảnh (phản xạ làm lệch dải dốc).
    let worst = |d: &[f32]| {
        let mut max = 0.0_f64;
        for y in 8..h - 8 {
            for x in 8..w - 8 {
                let i = ((y * w + x) * 4) as usize;
                let rgb = [0, 1, 2].map(|c| f64::from(d[i + c] * WB[c]));
                max = max.max(oklab.lch_from_work(rgb)[1]);
            }
        }
        max
    };
    let off = worst(&run_ramp(HlReconstruct::Off, w, h));
    assert!(off > 0.05, "cảnh phải tạo magenta khi off: {off}");
    let clip = worst(&run_ramp(HlReconstruct::Clip, w, h));
    assert!(clip <= 0.01, "C max = {clip}");
}
