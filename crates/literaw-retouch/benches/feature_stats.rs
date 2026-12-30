//! cargo test --release -p literaw-retouch --bench feature_stats -- --ignored --nocapture

#![allow(clippy::unwrap_used)]

use std::{hint::black_box, time::Instant};

use literaw_ai::face::FaceId;
use literaw_retouch::features::{
    stats::{FeatureRoi, FeatureStatsKey, prepare},
    vessel::vesselness_from_bits,
};

#[path = "../../literaw-testkit/tests/fixtures/syn_features/scene.rs"]
mod syn_features;

const KEY: FeatureStatsKey = FeatureStatsKey {
    mask: [1; 32],
    face_id: FaceId(1),
    input: [2; 32],
    impl_version: 1,
};

fn scores(plane: &[u16], roi: FeatureRoi, points: &[[u32; 2]]) -> Vec<f32> {
    points
        .iter()
        .map(|&[x, y]| {
            let [col, row] = [x, y].map(|v| u64::from(v) * 2 + 1);
            let locate = |coord, i: usize| {
                (coord - 2 * u64::from(roi.origin[i])) * u64::from(roi.size[i])
                    / (2 * u64::from(roi.source_size[i]))
            };
            let index = locate(row, 1) * u64::from(roi.size[0]) + locate(col, 0);
            vesselness_from_bits(plane[usize::try_from(index).unwrap()])
        })
        .collect()
}

fn percentile(samples: &mut [f32], percent: usize) -> f32 {
    samples.sort_unstable_by(f32::total_cmp);
    samples[(samples.len() * percent).div_ceil(100) - 1]
}

// TC-PERF-FEAT-001 (CPU preparation only, SPEC-R04 §5).
#[test]
#[ignore = "measure in a release build on the target CPU"]
fn prepare_one_face_and_iso6400_spike() {
    for iso6400 in [false, true] {
        let mut vessel = Vec::new();
        let mut bg = Vec::new();
        let mut timings = Vec::new();
        for case in 0..3 {
            // Canonical source crop from a 24 MP frame, one face at IOD = 400 px.
            let scene =
                syn_features::Scene::new([960, 640], 400.0, [42, 73, 201][case], case, iso6400);
            let run = || {
                prepare(
                    KEY,
                    black_box(&scene.oklab),
                    scene.size,
                    scene.masks(),
                    &scene.lips_outer,
                    scene.iod,
                )
                .unwrap()
            };
            let output = run();
            let roi = output.eye_roi.unwrap();
            assert_eq!(roi.size.into_iter().max(), Some(512));
            assert!(output.stats.lips.is_some() && output.stats.teeth.is_some());
            vessel.extend(scores(&output.stats.vesselness, roi, &scene.vessel));
            bg.extend(scores(&output.stats.vesselness, roi, &scene.background));
            for _ in 0..10 {
                let start = Instant::now();
                black_box(run());
                timings.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        timings.sort_unstable_by(f64::total_cmp);
        let p95 = timings[(timings.len() * 95).div_ceil(100) - 1];
        let hits = vessel.iter().filter(|&&v| v > 0.5).count();
        let false_hits = bg.iter().filter(|&&v| v >= 0.2).count();
        let vessel_len = vessel.len();
        let bg_len = bg.len();
        let vessel_p50 = percentile(&mut vessel, 50);
        let bg_p95 = percentile(&mut bg, 95);
        println!(
            "ISO6400={iso6400} prepare p95={p95:.2} ms ({} runs); vessel p50={vessel_p50:.3}, >0.5={hits}/{vessel_len}; background p95={bg_p95:.3}, >=0.2={false_hits}/{bg_len}",
            timings.len(),
        );
        assert!(p95 <= 30.0, "CPU preparation p95 exceeded 30 ms");
    }
}
