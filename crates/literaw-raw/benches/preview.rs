//! TC-PERF-RAW-002 (preview latency) and TC-PERF-RAW-003 (8-thread throughput) on a synthetic
//! 30 MB DNG with a warm page cache. Real 24MP files on Tier B are still needed for the budget.
#![allow(clippy::unwrap_used, missing_docs)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use literaw_raw::{DecodeLimits, RawSource, embedded_preview};
use tokio_util::sync::CancellationToken;

const THREADS: u64 = 8;

fn extract(path: &Path) {
    let limits = DecodeLimits::default();
    let src = RawSource::open(path, &limits, &CancellationToken::new()).unwrap();
    assert!(embedded_preview(&src, 2560, &limits).unwrap().is_some());
}

fn bench(c: &mut Criterion) {
    // Grow the preview to a realistic 1 MB inside the entropy data, before EOI.
    let mut preview = common::jpeg(1620, 1080, 0xC0);
    let eoi = preview.split_off(preview.len() - 2);
    preview.resize(1 << 20, 0x11);
    preview.extend_from_slice(&eoi);
    let mut bytes = common::dng(1, &[(1620, 1080, preview)]);
    bytes.resize(30 << 20, 0x5A);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&bytes).unwrap();
    let path = file.path();

    let mut group = c.benchmark_group("embedded_preview");
    group.bench_function("single", |b| b.iter(|| extract(path)));
    group.throughput(Throughput::Elements(THREADS));
    group.bench_function("8_threads", |b| {
        b.iter_custom(|iters| {
            let start = Instant::now();
            std::thread::scope(|s| {
                for _ in 0..THREADS {
                    s.spawn(|| (0..iters).for_each(|_| extract(path)));
                }
            });
            start.elapsed()
        });
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
