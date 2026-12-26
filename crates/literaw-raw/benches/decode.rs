//! TC-PERF-RAW-001: Criterion benchmark for `LibRawDecoder::decode` (open + unpack + copy active)
//! on a synthetic DNG with a warm page cache. Real 24MP/26MP/61MP camera files on Tier B are still
//! needed for the final p95 budget.
#![allow(clippy::unwrap_used, missing_docs)]

#[path = "../tests/common/mod.rs"]
mod common;

use std::io::Write;
use std::path::Path;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_raw::{DecodeLimits, DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use tokio_util::sync::CancellationToken;

fn decode_once(path: &Path, with_meta: bool) {
    let limits = DecodeLimits::default();
    let cancel = CancellationToken::new();
    let src = RawSource::open(path, &limits, &cancel).unwrap();
    let opts = DecodeOptions { limits, with_meta };
    let img = LibRawDecoder.decode(&src, &opts, &cancel).unwrap();
    assert!(!img.mosaic.is_empty());
}

// TC-PERF-RAW-001
fn bench(c: &mut Criterion) {
    let bytes = common::dng(1, &[]);
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&bytes).unwrap();
    let path = file.path();

    let mut group = c.benchmark_group("decode");
    group.bench_function("dng_open_unpack_active", |b| {
        b.iter(|| decode_once(path, false));
    });
    group.bench_function("dng_full_with_meta", |b| {
        b.iter(|| decode_once(path, true));
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
