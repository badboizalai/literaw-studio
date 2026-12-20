//! TC-PERF-SIDE-001 (write 1, sync 200) and TC-PERF-SIDE-003 (load + migrate 64 KB), SPEC-P13 §5.
//! Criterion reports the mean; the budgets are p95, so each case also prints a measured p95.
#![allow(clippy::unwrap_used)]

use std::{path::PathBuf, time::Instant};

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use literaw_io::sidecar::{
    PatchOp, SidecarWriter, apply_batch_patch, load, sidecar_path, write_atomic,
};
use serde_json::{Value, json};

const HASH: &str = "b3:9f2c4e1a0b7d6c5e8f9a1b2c3d4e5f60";
const SIZE: u64 = 52_428_800;

/// The v1 `full` fixture (so loading migrates) with its History padded to 64 KB.
fn doc_64k() -> Vec<u8> {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/sidecars/v1/full.literaw.json"
    ))
    .unwrap();
    let mut entry = doc["history"]["entries"][1].clone();
    entry["patch"] = vec![entry["patch"][0].clone(); 8].into();
    loop {
        let bytes = serde_json::to_vec_pretty(&doc).unwrap();
        if bytes.len() >= 64 * 1024 {
            return bytes;
        }
        let entries = doc["history"]["entries"].as_array_mut().unwrap();
        entry["i"] = (entries.len() + 1).into();
        entries.push(entry.clone());
        let head = entries.len();
        doc["history"]["head"] = head.into();
    }
}

fn print_p95<S>(name: &str, runs: usize, mut setup: impl FnMut() -> S, mut f: impl FnMut(S)) {
    let mut ms: Vec<f64> = (0..runs)
        .map(|_| {
            let input = setup();
            let start = Instant::now();
            f(input);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!("{name}: p95 = {:.2} ms (n={runs})", ms[runs * 95 / 100]);
}

fn benches(c: &mut Criterion) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bench-sidecar");
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = doc_64k();

    let path = dir.join("one.literaw.json");
    std::fs::write(&path, &bytes).unwrap();
    let read = || load(&path, HASH, SIZE).unwrap().unwrap();
    print_p95("load_migrate_64k", 200, || (), |()| drop(read()));
    c.bench_function("load_migrate_64k", |b| b.iter(read));

    let doc = read().doc;
    let target = dir.join("out.literaw.json");
    let write = || {
        let out = serde_json::to_vec_pretty(&doc.to_value().unwrap()).unwrap();
        write_atomic(&target, &out, true).unwrap();
    };
    print_p95("write_64k", 200, || (), |()| write());
    c.bench_function("write_64k", |b| b.iter(write));

    let images: Vec<PathBuf> = (0..200).map(|i| dir.join(format!("{i:04}.RAF"))).collect();
    let writer = SidecarWriter::start();
    let ops = vec![PatchOp::Replace {
        path: "/params/tone/shadows".to_owned(),
        value: json!(30),
        old: json!(25),
    }];
    // Fresh copies each run: the patch only applies to the original value.
    let reset = || {
        for image in &images {
            std::fs::write(sidecar_path(image), &bytes).unwrap();
        }
    };
    let sync = |()| {
        for image in &images {
            apply_batch_patch(&writer, image, &doc.source, ops.clone(), "B1").unwrap();
        }
    };
    print_p95("sync_200", 20, reset, sync);
    let mut group = c.benchmark_group("sync");
    group.sample_size(10);
    group.bench_function("sync_200", |b| {
        b.iter_batched(reset, sync, BatchSize::PerIteration);
    });
    group.finish();
}

criterion_group!(sidecar, benches);
criterion_main!(sidecar);
