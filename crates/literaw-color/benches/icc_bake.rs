//! TC-PERF-COLOR-003: build moxcms transform + bake LUT (budget 33³ ≤ 30 ms, 65³ ≤ 150 ms).
#![allow(clippy::expect_used, missing_docs)]

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_color::icc::{IccTransformCache, TargetKind, icc_bytes_for};

fn bake(c: &mut Criterion) {
    let icc = icc_bytes_for(TargetKind::DisplayP3).expect("icc");
    for size in [33, 65] {
        c.bench_function(&format!("icc_bake_{size}"), |b| {
            // Fresh cache every iteration, so nothing is served from it.
            b.iter(|| {
                IccTransformCache::default()
                    .get_or_bake(&icc, size)
                    .expect("bake")
            });
        });
    }
}

criterion_group!(benches, bake);
criterion_main!(benches);
