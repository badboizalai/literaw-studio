//! TC-PERF-SKIN-070 — R03 CPU timings at the N15 node boundary.
//! Run: cargo test --release -p literaw-retouch --bench tone -- --ignored --nocapture
#![allow(clippy::expect_used)]

#[path = "../../../testdata/golden/tone/scene.rs"]
mod scene;

use std::{hint::black_box, time::Instant};

use literaw_core::{
    graph::Roi,
    mask::coord::RenderRegion,
    nodes::retouch::tone::{ToneEdit, ToneNode},
};
use literaw_retouch::tone::{ChromaBands, SkinColorStats, ToneLayer, TonePreset};
use literaw_testkit::syn_tone::DEFAULT_SEED;
use scene::{Scene, even, redness, tone};
use tokio_util::sync::CancellationToken;

fn p95_ms(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[(samples.len() * 95).div_ceil(100) - 1]
}

fn edits<'a>(scene: &'a Scene, roi: Roi, layers: &'a [ToneLayer; 3]) -> [ToneEdit<'a>; 3] {
    layers.each_ref().map(|layer| ToneEdit {
        layer: Some(layer),
        face: Some(&scene.face),
        canonical_roi: roi,
        opacity: 100,
        enabled: true,
        automatic: false,
    })
}

// TC-PERF-SKIN-070
#[test]
#[ignore = "release-only timing; use reference hardware for product budgets"]
fn cpu_reference_statistics() {
    let face_w = 512;
    let portrait = literaw_testkit::syn_tone::syn_tone(1, face_w, DEFAULT_SEED);
    let [w, h] = [portrait.width, 1024];
    let n = (w * h) as usize;
    let (lab, skin, neck) = (&portrait.lab[..n], &portrait.face[..n], &portrait.neck[..n]);
    let patches: Vec<_> = (0..n)
        .map(|i| portrait.regions[..3].iter().any(|region| region[i]))
        .collect();
    let bands = ChromaBands::new(lab, skin, w, h, portrait.face_w);
    let mut samples = [0.0; 30];
    for sample in &mut samples {
        let start = Instant::now();
        black_box(
            SkinColorStats::measure("syn-tone", lab, skin, &bands, &patches, Some(neck))
                .expect("SYN-TONE reference statistics"),
        );
        *sample = start.elapsed().as_secs_f64() * 1000.0;
    }
    println!(
        "TC-PERF-SKIN-070 CPU reference statistics with precomputed bands ({w}×{h}): p95 {:.2} ms (CPU budget 120 ms)",
        p95_ms(&mut samples)
    );
}

// TC-PERF-SKIN-070
#[test]
#[ignore = "release-only timing; use reference hardware for product budgets"]
fn cpu_cold_preparation_preview_and_24mp_tiled_render() {
    let [w, h] = [6000, 4000];
    let scene = Scene::in_frame(1, 512, DEFAULT_SEED, Some([w, h]));
    let roi = Roi {
        x: 0,
        y: 0,
        w: scene.t.width,
        h: 1024,
    };
    let mut cold = [0.0; 10];
    let mut full = [0.0; 5];
    let stack = |amount| [redness(40), even(50, 50), tone(TonePreset::Cream, amount)];
    let cancel = CancellationToken::new();
    let read = |region| Ok(scene.read(region));
    let inputs = scene.inputs(&read, &cancel);
    let layers = stack(40);
    let baseline = edits(&scene, roi, &layers);

    for sample in &mut cold {
        let node = ToneNode::default();
        let start = Instant::now();
        black_box(node.prepare(inputs, &baseline).expect("prepare R03 layers"));
        *sample = start.elapsed().as_secs_f64() * 1000.0;
    }

    let node = ToneNode::default();
    let preview = RenderRegion {
        level: 2,
        x: 0,
        y: 0,
        w: w / 4,
        h: h / 4,
    };
    let warm = node.prepare(inputs, &baseline).expect("prepare R03 layers");
    black_box(warm.render(preview).expect("warm R03 preview"));

    for (slider, label) in ["redness", "even", "tone"].into_iter().enumerate() {
        let mut samples = [0.0; 100];
        for (amount, sample) in (1_u8..=100).zip(&mut samples) {
            let mut layers = stack(40);
            layers[slider] = match slider {
                0 => redness(amount),
                1 => even(amount, 50),
                _ => tone(TonePreset::Cream, amount),
            };
            let edits = edits(&scene, roi, &layers);
            let start = Instant::now();
            black_box(
                node.prepare(inputs, &edits)
                    .expect("prepare R03 layers")
                    .render(preview)
                    .expect("R03 preview"),
            );
            *sample = start.elapsed().as_secs_f64() * 1000.0;
        }
        println!(
            "TC-PERF-SKIN-070 CPU N15 L2 1500×1000 {label} slider, 100 frames: p95 {:.2} ms (R03 CPU budget 40 ms)",
            p95_ms(&mut samples)
        );
    }

    for sample in &mut full {
        let node = ToneNode::default();
        let start = Instant::now();
        let prepared = node.prepare(inputs, &baseline).expect("prepare R03 layers");
        for y in (0..h).step_by(1024) {
            for x in (0..w).step_by(1024) {
                let tile = RenderRegion {
                    level: 0,
                    x,
                    y,
                    w: (w - x).min(1024),
                    h: (h - y).min(1024),
                };
                black_box(prepared.render(tile).expect("R03 CPU export tile"));
            }
        }
        *sample = start.elapsed().as_secs_f64() * 1000.0;
    }
    println!(
        "TC-PERF-SKIN-070 CPU N15 cold preparation including reference statistics (ROI ≤ 1024): p95 {:.2} ms",
        p95_ms(&mut cold)
    );
    println!(
        "TC-PERF-SKIN-070 CPU N15 24 MP tiled, including cold preparation: p95 {:.2} ms (24 MP CPU budget 1200 ms)",
        p95_ms(&mut full)
    );
    println!(
        "Tier A/B/C frame p95 budgets: 16/33/60 ms, Tier B R03: 5 ms, Tier B GPU 24 MP: 500 ms. Measure through the shared renderer on reference hardware."
    );
}
