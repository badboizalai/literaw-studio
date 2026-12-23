//! TC-PERF-COLOR-003: build moxcms transform + bake LUT (65³, budget ≤ 150 ms).
#![allow(clippy::expect_used, missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};

fn bake(c: &mut Criterion) {
    let icc = icc_bytes_for(TargetKind::DisplayP3).expect("icc");
    c.bench_function("icc_bake_65", |b| {
        // Fresh cache every iteration, so nothing is served from it.
        b.iter(|| {
            IccTransformCache::default()
                .get_or_bake(&icc)
                .expect("bake")
        });
    });
}

criterion_group!(benches, bake);
criterion_main!(benches);
