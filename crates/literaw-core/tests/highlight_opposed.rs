//! SPEC-P05 T-P05-08 — hợp đồng CPU cho giai đoạn H `opposed`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::unwrap_used
)]

use std::sync::Arc;

use golden_gen::syn_hl::syn_hl;
use literaw_color::oklab::OklabWork;
use literaw_core::graph::cache::{CachePayload, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{
    CLIP_FRAC, DemosaicNode, DemosaicSource, HighlightStage, Quality, finalize_px,
};
use literaw_core::nodes::highlight::HighlightRecon;
use literaw_core::params::{DevelopParams, HlReconstruct};
use tokio_util::sync::CancellationToken;

const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);

// TC-UNIT-TONE-001: chỉ sửa kênh clip, theo blend biên và giới hạn +3 EV.
#[test]
fn opposed_preserves_other_channels_and_bounds_recovery() {
    const W: usize = 13;
    const H: usize = 9;
    let wb_ref = [2.0, 1.0, 1.5];
    let l_red = CLIP_FRAC * wb_ref[0];
    let mut data = vec![0.05; W * H];
    data[4 * W + 6] = wb_ref[0]; // Mẫu R duy nhất bị clip.
    let mosaic = NormMosaic {
        data: &data,
        width: W as u32,
        height: H as u32,
        cfa: &RGGB,
        wb_ref,
    };
    let mut rgb = vec![[1.15, 0.05, 0.05]; W * H];
    rgb[4 * W + 6] = [l_red, 1.0, 1.4];
    rgb[4 * W + 7] = [0.975 * l_red, -0.0, 1.4];
    let before = rgb.clone();
    HighlightRecon.apply(HlReconstruct::Opposed, &mosaic, &mut rgb);

    for (i, (&p, &old)) in rgb.iter().zip(&before).enumerate() {
        let (x, y) = (i % W, i / W);
        if (5..=7).contains(&x) && (3..=5).contains(&y) {
            assert!((old[0]..=8.0 * l_red).contains(&p[0]), "({x}, {y})");
            assert_eq!(
                [p[1], p[2]].map(f32::to_bits),
                [old[1], old[2]].map(f32::to_bits)
            );
        } else {
            assert_eq!(p.map(f32::to_bits), old.map(f32::to_bits));
        }
    }
    assert_eq!(rgb[4 * W + 6][0], 8.0 * l_red);
    let half_blend = f32::midpoint(before[4 * W + 7][0], 8.0 * l_red);
    assert!((rgb[4 * W + 7][0] - half_blend).abs() < 1e-4);
}

// TC-UNIT-TONE-001: không có mẫu vòng biên ⇒ sắc độ (1, 1, 1), kể cả khi cả ba kênh clip.
#[test]
fn opposed_uses_neutral_chroma_without_ring_samples() {
    let mosaic = NormMosaic {
        data: &[1.0; 16],
        width: 4,
        height: 4,
        cfa: &RGGB,
        wb_ref: [1.0; 3],
    };
    let mut rgb = [[1.2, 1.0, 1.5]; 16];
    HighlightRecon.apply(HlReconstruct::Opposed, &mosaic, &mut rgb);
    assert_eq!(rgb, [[1.5; 3]; 16]);
}

// TC-GOLD-TONE-002: dùng SYN-HL seed 1 tại đầu vào H (camera ảo = Rec.2020, wb_ref = 1).
#[test]
fn opposed_recovers_syn_hl_hue() {
    let oklab = OklabWork::new().unwrap();
    let mut errors = Vec::new();
    for case in syn_hl(1) {
        let mosaic = NormMosaic {
            data: &case.mosaic,
            width: case.width as u32,
            height: case.height as u32,
            cfa: &RGGB,
            wb_ref: [1.0; 3],
        };
        let mut out = case.clipped.clone();
        HighlightRecon.apply(HlReconstruct::Opposed, &mosaic, &mut out);
        for (i, ((got, before), gt)) in out.iter().zip(&case.clipped).zip(&case.gt).enumerate() {
            let (x, y) = ((i % case.width) as i32, (i / case.width) as i32);
            let mask = finalize_px(*before, &mosaic, x - 1, y - 1, 3)[3] as u8;
            for c in 0..3 {
                if mask & (1 << c) == 0 {
                    assert_eq!(got[c].to_bits(), before[c].to_bits());
                } else {
                    assert!((before[c]..=8.0 * CLIP_FRAC).contains(&got[c]));
                }
            }
            // REQ-P05-09: vùng clip lấy từ bit A của P03; GT chỉ dùng để đo sai số hue.
            if matches!(mask.count_ones(), 1 | 2) {
                let h1 = oklab.lch_from_work(got.map(f64::from))[2];
                let h2 = oklab.lch_from_work(gt.map(f64::from))[2];
                let diff = (h1 - h2).abs().to_degrees();
                errors.push(diff.min(360.0 - diff));
            }
        }
    }
    errors.sort_by(f64::total_cmp);
    let median = f64::midpoint(errors[(errors.len() - 1) / 2], errors[errors.len() / 2]);
    eprintln!(
        "SYN-HL opposed hue median: {median:.4}° ({} pixels)",
        errors.len()
    );
    assert!(median <= 10.0);
}

// TC-UNIT-TONE-001: N04 dùng cùng ngữ cảnh vòng biên khi ROI nằm hẳn trong vùng cháy.
#[test]
fn opposed_n04_crop_uses_ring_outside_roi() {
    const W: u32 = 97;
    const H: u32 = 17;
    let mosaic: Vec<u16> = (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let rgb = if x < 28 {
                [0.45, 0.6, 0.3]
            } else {
                [0.9, 1.0, 0.6]
            };
            (rgb[usize::from(RGGB.color_at(y, x))] * 10_000.0_f32).round() as u16
        })
        .collect();
    let node = DemosaicNode::new(Arc::new(DemosaicSource {
        mosaic: mosaic.into(),
        width: W,
        height: H,
        cfa: RGGB,
        black_per_cfa: vec![0.0; 4],
        white: 10_000.0,
        wb_ref: [1.0; 3],
        partial: false,
    }));
    let mut p = DevelopParams::default();
    p.exposure.hl_reconstruct = HlReconstruct::Opposed;
    let cancel = CancellationToken::new();
    let render = |roi| {
        let entry = node
            .run_cpu(
                &p,
                NodeInput {
                    inputs: &[],
                    roi,
                    level: 0,
                    quality: Quality::Settled,
                    cancel: &cancel,
                },
            )
            .unwrap();
        let CachePayload::Cpu(data) = &entry.payload else {
            panic!("N04 phải trả f32");
        };
        Arc::clone(data)
    };
    let image = Roi {
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    render(image); // Khung đầu half-size bỏ qua H.
    let full = render(image);
    let roi = Roi {
        x: 81,
        y: 7,
        w: 3,
        h: 3,
    };
    let crop = render(roi);
    assert!(crop[1] > 1.1, "G phục hồi = {}", crop[1]);
    for y in 0..roi.h {
        for x in 0..roi.w {
            let a = ((y * roi.w + x) * 4) as usize;
            let b = (((roi.y + y) * W + roi.x + x) * 4) as usize;
            for c in 0..4 {
                assert_eq!(crop[a + c].to_bits(), full[b + c].to_bits());
            }
        }
    }
}
