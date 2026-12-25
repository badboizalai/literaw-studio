//! TC-PERF-PRESET-001 benchmark: search & index load over 2 000 presets (REQ-L01-17).
#![allow(clippy::expect_used)]

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_preset::{LibraryDirs, PresetLibrary, PresetListFilter};
use std::fs;
use std::hint::black_box;
use std::path::Path;
use tempfile::TempDir;

fn write_preset(dir: &Path, rel: &str, id: &str, name_json: &str, tags: &[&str]) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("mkdir");
    }
    let tags_json = serde_json::to_string(tags).expect("tags");
    let body = format!(
        r#"{{"schema_version":1,"id":"{id}","version":"1.0.0","name":{name_json},"category":"portrait","tags":{tags_json},"amount_default":80,"groups":["tone"],"params_schema_version":2,"params":{{"tone":{{"shadows":10}}}}}}"#
    );
    fs::write(path, body).expect("write");
}

fn build_2000_dirs() -> (TempDir, LibraryDirs) {
    let tmp = TempDir::new().expect("tempdir");
    let dirs = LibraryDirs {
        system_dir: tmp.path().join("system"),
        user_dir: tmp.path().join("user"),
        packs_dir: tmp.path().join("packs"),
    };
    fs::create_dir_all(&dirs.system_dir).expect("mkdir");
    fs::create_dir_all(&dirs.user_dir).expect("mkdir");
    fs::create_dir_all(&dirs.packs_dir).expect("mkdir");
    for i in 0..2000_u32 {
        let id = format!("p_{i:04}");
        let (dir, rel, name) = match i % 5 {
            0 => (
                &dirs.system_dir,
                format!("{id}.literaw-preset.json"),
                format!(r#"{{"key":"preset.builtin.{id}"}}"#),
            ),
            1 => (
                &dirs.user_dir,
                format!("{id}.literaw-preset.json"),
                if i == 1001 {
                    r#"{"vi":"Tone kém cổ điển","en":"Classic Cream"}"#.to_owned()
                } else {
                    format!(r#"{{"vi":"Chân dung ánh nắng {i}","en":"Sunny Portrait {i}"}}"#)
                },
            ),
            m => (
                &dirs.packs_dir,
                format!("pack_{m}/{id}.literaw-preset.json"),
                format!(r#"{{"vi":"Phim nhựa Đà Lạt {i}","en":"Film Look {i}"}}"#),
            ),
        };
        let tags: &[&str] = if i % 10 == 0 {
            &["film", "warm"]
        } else {
            &["portrait"]
        };
        write_preset(dir, &rel, &id, &name, tags);
    }
    (tmp, dirs)
}

fn bench_search(c: &mut Criterion) {
    let (_tmp, dirs) = build_2000_dirs();
    let lib = PresetLibrary::open(dirs.clone());
    let filter_text = PresetListFilter {
        text: Some("tone kem".to_owned()),
        ..Default::default()
    };
    let filter_tag = PresetListFilter {
        tag: Some("film".to_owned()),
        ..Default::default()
    };

    c.bench_function("preset_search_2000_text", |b| {
        b.iter(|| black_box(lib.list(black_box(&filter_text))));
    });
    c.bench_function("preset_search_2000_tag", |b| {
        b.iter(|| black_box(lib.list(black_box(&filter_tag))));
    });
    c.bench_function("preset_load_2000", |b| {
        b.iter(|| black_box(PresetLibrary::open(black_box(dirs.clone()))));
    });
}

criterion_group!(benches, bench_search);
criterion_main!(benches);
