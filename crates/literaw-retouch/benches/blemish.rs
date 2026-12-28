//! Run with cargo test --release -p literaw-retouch --bench blemish -- --ignored --nocapture.

#[path = "../../literaw-testkit/tests/fixtures/syn_blem/scene.rs"]
mod syn_blem;

use std::{hint::black_box, time::Instant};

use literaw_ai::face::FaceId;
use literaw_retouch::blemish::detect::{BlemishFace, detect};

#[test]
#[ignore = "measure this budget in a release build"]
fn one_face_from_24mp() {
    // 6000×4000 L0, face width 1500 px. Sample the face crop at L1.
    let scene = syn_blem::Scene::new(1136, 750.0);
    let face = BlemishFace {
        face_id: FaceId(1),
        face_width: scene.face_width,
        owner_index: 0,
        origin: [932, 432],
        size: [scene.size; 2],
        frame_size: [3000, 2000],
        luminance: &scene.luminance,
        redness: &scene.redness,
        face_skin: &scene.face_skin,
        face_owner: &scene.face_owner,
        protect: &scene.protect,
        under_eye_l: &scene.under_eye_l,
        under_eye_r: &scene.under_eye_r,
        hair: None,
    };
    let run = || {
        let candidates = detect(black_box(&[face]), 50).unwrap();
        assert!(!candidates.is_empty());
        black_box(candidates);
    };
    for _ in 0..3 {
        run();
    }
    let mut ms: Vec<_> = (0..20)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
    println!(
        "CPU, 24 MP, W_f=1500 at L0: median {:.2} ms, p95 {p95:.2} ms (20 samples, budget 1200 ms)",
        f64::midpoint(ms[9], ms[10])
    );
    assert!(p95 <= 1200.0, "CPU detection p95 exceeded 1200 ms");
}
