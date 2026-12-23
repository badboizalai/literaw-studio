//! SPEC-P06 TC-PERF-CRV-001 (REQ-P06-12, AC-P06-10): `curve_sample` ≤ 1 ms for a 16-point curve.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::field_reassign_with_default
)] // bench only

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved};
use literaw_core::params::Curve;

fn bench_curve_sample(c: &mut Criterion) {
    let mut curve = Curve::default();
    curve.rgb = (0..16)
        .map(|i| {
            let x = i as f32 / 15.0;
            [x, x * x]
        })
        .collect();
    curve.r = vec![[0.0, 0.0], [0.5, 0.6], [1.0, 1.0]];
    curve.lift_blacks = 20;
    curve.parametric.highlights = -30;
    c.bench_function("curve_sample_257x4", |b| {
        b.iter(|| {
            let r = CurveResolved::from_params(black_box(&curve), &CURVE_CONSTS);
            black_box(r.sample_257())
        });
    });
}

criterion_group!(benches, bench_curve_sample);
criterion_main!(benches);
