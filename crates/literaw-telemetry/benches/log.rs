//! TC-PERF-LOG-001: info record cost with the subscriber enabled (p50 ≤ 2 µs, p99 ≤ 5 µs)
//! and a record filtered out by the level (≤ 20 ns). The RSS part (TC-PERF-LOG-002) is not here.

use std::hint::black_box;
use std::sync::Arc;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_telemetry::init::{LogOptions, build_subscriber};
use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::SystemClock;

fn log(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let opts = LogOptions {
        logs_dir: dir.path().to_path_buf(),
        directive: None,
        console: false,
        clock: Arc::new(SystemClock),
        redactor: Redactor::new([0; 16], None),
    };
    let (subscriber, _handle) =
        build_subscriber(opts).unwrap_or_else(|e| panic!("build subscriber: {e}"));
    tracing::subscriber::with_default(subscriber, || {
        c.bench_function("log_info_enabled", |b| {
            b.iter(|| tracing::info!(target: "literaw_core", seq = black_box(42_u64), "bench"));
        });
        c.bench_function("log_debug_filtered", |b| {
            b.iter(|| tracing::debug!(target: "literaw_core", seq = black_box(42_u64), "bench"));
        });
    });
}

criterion_group!(benches, log);
criterion_main!(benches);
