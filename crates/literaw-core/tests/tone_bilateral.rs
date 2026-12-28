//! SPEC-P05 T-P05-29 — N08 CPU bilateral-grid gates.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used
)]

use std::sync::Arc;

use golden_gen::syn_edge::{EdgeKind, syn_edge};
use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_core::graph::{CacheEntry, CachePayload, NodeExec, NodeId, NodeInput, Quality, Roi};
use literaw_core::nodes::tone::{GREY, ToneNode, log_lum};
use literaw_core::params::DevelopParams;
use literaw_testkit::tone_metrics;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

fn render(
    node: &ToneNode,
    params: &DevelopParams,
    width: u32,
    height: u32,
    level: u8,
    quality: Quality,
    rgb: Arc<[f32]>,
) -> Arc<[f32]> {
    let input = Arc::new(CacheEntry::new(
        CachePayload::Cpu(rgb),
        0,
        NodeId("N07"),
        level,
        String::new(),
    ));
    let result = node
        .run_cpu(
            params,
            NodeInput {
                inputs: &[input],
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: width,
                    h: height,
                },
                level,
                quality,
                cancel: &CancellationToken::new(),
            },
        )
        .unwrap();
    let CachePayload::Cpu(rgb) = result.payload else {
        panic!("expected CPU RGB output");
    };
    rgb
}

// TC-UNIT-TONE-006: the N08 base smooths fine contrast around the shadow knee.
// A per-pixel base would crush this 0.2 EV detail to roughly 0.08 EV.
#[test]
fn auto_shadows_preserve_fine_detail() {
    let (w, h) = (128, 96);
    let mut rgb = vec![GREY * (-2.6_f32).exp2(); (w * h * 3) as usize];
    let detail = (w * (h / 2) + w / 2) as usize * 3;
    rgb[detail..detail + 3].fill(GREY * (-2.4_f32).exp2());
    let mut p = DevelopParams::default();
    p.tone.shadows = 100;
    let out = render(&ToneNode::new(), &p, w, h, 0, Quality::Settled, rgb.into());
    let difference = log_lum([out[detail]; 3]) - log_lum([out[detail + 3]; 3]);
    assert!(difference >= 0.18, "detail fell to {difference:.6} EV");
}

// TC-UNIT-TONE-006: normalized splat, blur and slice preserve a flat base at frame borders.
#[test]
fn constant_image_has_constant_base() {
    let node = ToneNode::new();
    let cancel = CancellationToken::new();
    for ev in [-18.0_f32, -3.3, 0.0, 7.2, 14.0] {
        let rgb = vec![GREY * ev.exp2(); 93 * 71 * 3];
        let expected = log_lum([rgb[0]; 3]);
        let grid = node
            .prepare_bilateral_grid(&rgb, 93, 71, 0, &cancel)
            .unwrap();
        for (x, y) in [(0, 0), (92, 0), (0, 70), (33, 41), (92, 70)] {
            let base = grid.slice(x, y, expected);
            assert!(
                (base - expected).abs() <= 1e-5,
                "{ev} EV at ({x}, {y}): {base}"
            );
        }
    }
}

// TC-GOLD-TONE-003
#[test]
fn syn_edge_mt1_halo_at_l0_and_l2() {
    let node = ToneNode::new();
    let mt0 = Mt0::new().unwrap();
    let mut p = DevelopParams::default();
    p.tone.highlights = -100;
    p.tone.shadows = 100;
    for level in [0, 2] {
        let (w, h) = (6000_u32 >> level, 4000_u32 >> level);
        for kind in [EdgeKind::Vertical, EdgeKind::Circle, EdgeKind::Diagonal30] {
            let mut edge = syn_edge(kind, w as usize, h as usize, 0.1, 1);
            let rgb = Arc::from(bytemuck::cast_slice(&edge.rgb));
            edge.rgb = Vec::new();
            let out = render(&node, &p, w, h, level, Quality::Settled, rgb);
            let profile: Vec<_> = out
                .par_chunks_exact(3)
                .map(|rgb| mt0.mt1([rgb[0], rgb[1], rgb[2]])[0] as f32)
                .collect();
            let halo = tone_metrics::halo(&profile, edge.width, edge.height, |x, y| {
                edge.distance(x, y)
            });
            eprintln!("{kind:?} L{level}: {halo:.6} ΔL*");
            assert!(halo <= 3.0, "{kind:?} L{level}: {halo:.6} ΔL*");
        }
    }
}

// TC-INT-PIPE-009: 512² tiles include right/bottom partial tiles and use global grid coordinates.
#[test]
fn full_frame_matches_512_tiles_in_mt1() {
    let (w, h) = (6001_u32, 4001_u32);
    let rgb: Arc<[f32]> = (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let base = if x + y / 3 < w * 3 / 5 { -3.0 } else { 1.5 };
            let lum = GREY * (base + 0.3 * (x as f32 * 0.31).sin()).exp2();
            [lum, lum * 0.8, lum * (0.9 + y as f32 / h as f32)]
        })
        .collect();
    let node = ToneNode::new();
    let mut p = DevelopParams::default();
    p.tone.highlights = -75;
    p.tone.shadows = 90;
    let full = render(&node, &p, w, h, 0, Quality::Export, Arc::clone(&rgb));
    let cancel = CancellationToken::new();
    let grid = node.prepare_bilateral_grid(&rgb, w, h, 0, &cancel).unwrap();
    let mt0 = Mt0::new().unwrap();
    let mut sum = 0.0;
    let mut max = 0.0_f64;
    for y in (0..h).step_by(512) {
        for x in (0..w).step_by(512) {
            let roi = Roi {
                x,
                y,
                w: (w - x).min(512),
                h: (h - y).min(512),
            };
            let row_range = |row| {
                let start = ((row * w + x) * 3) as usize;
                start..start + (roi.w * 3) as usize
            };
            let tile: Vec<_> = (y..y + roi.h)
                .flat_map(|row| rgb[row_range(row)].iter().copied())
                .collect();
            let out = node
                .run_bilateral_tile(&p, &tile, roi, &grid, &cancel)
                .unwrap();
            assert_eq!(out.len(), tile.len());
            for (row, actual) in (y..y + roi.h).zip(out.chunks_exact((roi.w * 3) as usize)) {
                for (a, b) in actual
                    .chunks_exact(3)
                    .zip(full[row_range(row)].chunks_exact(3))
                {
                    // Identical RGB has exactly zero MT-1 ΔE00.
                    if a != b {
                        let de =
                            delta_e_2000(mt0.mt1([a[0], a[1], a[2]]), mt0.mt1([b[0], b[1], b[2]]));
                        sum += de;
                        max = max.max(de);
                    }
                }
            }
        }
    }
    let mean = sum / f64::from(w * h);
    eprintln!("512² tiles vs full: ΔE00 mean {mean:.6}, max {max:.6}");
    assert!(mean <= 0.02 && max <= 0.2, "mean={mean}, max={max}");
}

// TC-UNIT-TONE-006 / TC-INT-PIPE-019: cache reuse, quality determinism and finite stress output.
#[test]
fn auto_is_quality_invariant_and_reuses_grid_on_slider_change() {
    let (w, h) = (127, 73);
    let mut rgb = vec![0.04_f32; (w * h * 3) as usize];
    rgb[..9].copy_from_slice(&[
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.05,
        0.0,
        65536.0,
        f32::MAX,
        f32::MAX,
        f32::MAX,
    ]);
    let rgb: Arc<[f32]> = rgb.into();
    let node = ToneNode::new();
    let mut p = DevelopParams::default();
    let cancel = CancellationToken::new();
    p.tone.shadows = 70;
    p.tone.highlights = 100;
    let reference = render(&node, &p, w, h, 0, Quality::Interactive, Arc::clone(&rgb));
    assert!(reference.iter().all(|v| v.is_finite()));
    for quality in [Quality::Settled, Quality::Export] {
        let out = render(&node, &p, w, h, 0, quality, Arc::clone(&rgb));
        assert!(
            out.iter()
                .zip(&*reference)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
    }

    let grid = node.prepare_bilateral_grid(&rgb, w, h, 0, &cancel).unwrap();
    p.tone.shadows = 100;
    let edited = render(&node, &p, w, h, 0, Quality::Settled, Arc::clone(&rgb));
    assert_ne!(edited[10].to_bits(), reference[10].to_bits());
    let cached = node.prepare_bilateral_grid(&rgb, w, h, 0, &cancel).unwrap();
    assert!(Arc::ptr_eq(&grid, &cached));
    let other_level = node.prepare_bilateral_grid(&rgb, w, h, 1, &cancel).unwrap();
    assert!(!Arc::ptr_eq(&grid, &other_level));
    let mut changed = rgb.to_vec();
    changed[10] *= 2.0;
    let other_input = node
        .prepare_bilateral_grid(&changed, w, h, 0, &cancel)
        .unwrap();
    assert!(!Arc::ptr_eq(&grid, &other_input));
}
