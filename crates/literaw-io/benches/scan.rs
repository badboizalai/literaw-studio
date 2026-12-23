//! `scan_10k`: first scan and unchanged refresh of 10 000 files (SPEC-U02 T-U02-03).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use literaw_io::library::{LibraryIndex, scan_folder};

fn scan_10k(c: &mut Criterion) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scan_10k");
    let _ = fs::remove_dir_all(&root);
    let photos = root.join("photos");
    fs::create_dir_all(&photos).unwrap();
    for i in 0..10_000 {
        fs::write(photos.join(format!("{i:05}.jpg")), b"x").unwrap();
    }
    let db = root.join("index.db");

    let mut group = c.benchmark_group("scan_10k");
    group.sample_size(10);
    group.bench_function("first", |b| {
        b.iter_batched(
            || {
                for suffix in ["", "-wal", "-shm"] {
                    let _ = fs::remove_file(root.join(format!("index.db{suffix}")));
                }
                LibraryIndex::open(&db).unwrap()
            },
            |index| {
                scan_folder(&index, &photos, false).unwrap();
                index
            },
            BatchSize::PerIteration,
        );
    });
    let index = LibraryIndex::open(&db).unwrap();
    scan_folder(&index, &photos, false).unwrap();
    group.bench_function("refresh", |b| {
        b.iter(|| scan_folder(&index, &photos, false).unwrap());
    });
    group.finish();
}

criterion_group!(benches, scan_10k);
criterion_main!(benches);
