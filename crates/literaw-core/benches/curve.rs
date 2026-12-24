//! SPEC-P06 TC-PERF-CRV-002 (REQ-P06-15, AC-P06-12): bake 3 LUT 4096 (CPU) ≤ 0,2 ms.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::field_reassign_with_default
)] // bench only

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved};
use literaw_core::params::Curve;

fn bench_curve_bake(c: &mut Criterion) {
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
    c.bench_function("curve_bake_3x4096", |b| {
        b.iter(|| {
            let r = CurveResolved::from_params(black_box(&curve), &CURVE_CONSTS);
            black_box(r.bake())
        });
    });
}

criterion_group!(benches, bench_curve_bake);
criterion_main!(benches);
