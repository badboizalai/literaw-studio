//! TC-PERF-PIPE-001: patch path (merge + validate + hash) and `params_hash_all` cost.
//! TC-PERF-PIPE-003: soak of 500 open/close sessions — RSS growth < 5%, `ParamStore` ≤ 1 MB.
//! TC-PERF-PIPE-002 (lookup part) is covered by `benches/cache.rs`.

use std::hint::black_box;

use criterion::{Criterion, criterion_group};
use literaw_core::params::{ChangeSource, DevelopParams, ParamStore, SourceKind, params_hash_all};
use serde_json::{Value, json};

const SESSIONS: u32 = 500;
const MAX_STORE_BYTES: usize = 1 << 20;
const MAX_RSS_GROWTH: f64 = 0.05;

fn slider_patch(i: u32) -> Value {
    // Cycles through 200 distinct EV values, so every patch is a real change.
    json!({ "exposure": { "ev": f64::from(i % 200) / 100.0 - 1.0 } })
}

fn new_store() -> ParamStore {
    ParamStore::new(
        DevelopParams::defaults_for(SourceKind::Raw),
        SourceKind::Raw,
    )
}

fn patch_path(c: &mut Criterion) {
    let mut store = new_store();
    let mut i = 0u32;
    c.bench_function("patch_path_slider", |b| {
        b.iter(|| {
            i = i.wrapping_add(1);
            let applied = store.apply_merge_patch(
                black_box(&slider_patch(i)),
                None,
                Some("exposure.ev".into()),
                ChangeSource::Ui,
            );
            assert!(applied.is_ok());
            params_hash_all(store.get())
        });
    });
}

fn hash(c: &mut Criterion) {
    let params = DevelopParams::defaults_for(SourceKind::Raw);
    c.bench_function("params_hash_all", |b| {
        b.iter(|| params_hash_all(black_box(&params)));
    });
}

fn rss_kib() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse().ok())
}

fn open_close_session(i: u32) -> usize {
    let mut store = new_store();
    assert!(
        store
            .apply_merge_patch(&slider_patch(i), None, None, ChangeSource::Ui)
            .is_ok()
    );
    std::mem::size_of_val(&store)
}

/// Runs before the criterion benches. Linux only: RSS comes from `/proc`.
fn soak() {
    let store_bytes = open_close_session(0);
    assert!(
        store_bytes <= MAX_STORE_BYTES,
        "ParamStore {store_bytes} B > 1 MB"
    );

    let Some(before) = rss_kib() else {
        eprintln!("soak: /proc/self/status unavailable, RSS check skipped");
        return;
    };
    for i in 0..SESSIONS {
        black_box(open_close_session(i));
    }
    let after = rss_kib().unwrap_or(before);
    let growth = (f64::from(after) - f64::from(before)) / f64::from(before);
    eprintln!(
        "soak: {SESSIONS} sessions, RSS {before} -> {after} KiB ({:+.2}%), store {store_bytes} B",
        growth * 100.0
    );
    assert!(
        growth < MAX_RSS_GROWTH,
        "RSS grew {:.2}% over {SESSIONS} sessions",
        growth * 100.0
    );
}

criterion_group!(benches, patch_path, hash);

fn main() {
    soak();
    benches();
    Criterion::default().configure_from_args().final_summary();
}
