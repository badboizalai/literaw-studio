//! Local CPU approximation of the T-R01-02 canonical ROI budget.
//! Run with cargo test --release -p literaw-retouch --bench skin_bands -- --ignored --nocapture.

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use std::hint::black_box;
use std::time::Instant;

use literaw_retouch::skin::{
    bands::{decompose, prepare_roi},
    stats::robust_sigma,
};

#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn canonical_face_roi_1024() {
    let size = 1024;
    let face_width = 1024.0;
    let (luminance, support) = syn_skin::sample(size, size, face_width, 2026);
    let process = || {
        let Some(roi) = prepare_roi(black_box(&luminance), &support, size, size, face_width) else {
            panic!("benchmark support must be nonempty");
        };
        assert_eq!((roi.width, roi.height), (size, size));
        let bands = decompose(
            &roi.luminance,
            &roi.support,
            roi.width,
            roi.height,
            roi.face_width,
            2.0,
        );
        black_box((
            robust_sigma(&bands.t, &roi.support),
            robust_sigma(&bands.m, &roi.support),
            bands,
        ));
    };
    for _ in 0..5 {
        process();
    }
    let mut ms: Vec<_> = (0..30)
        .map(|_| {
            let start = Instant::now();
            process();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
    println!(
        "1024×1024 CPU ROI: median {:.2} ms, p95 {p95:.2} ms (30 samples; Tier B budget 60 ms)",
        ms[ms.len() / 2]
    );
}
