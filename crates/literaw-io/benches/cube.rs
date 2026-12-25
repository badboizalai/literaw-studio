//! TC-PERF-PRF-001: Nhập `.cube` 65³ (parse + chuẩn hóa + mã hóa `.lutbin` + ghi nguyên tử),
//! ngân sách SPEC-P08 §5 ≤ 200 ms.
//! Kết quả: `target/bench/look-io.json`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::hint::black_box;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_color::lut::{CubeFile, Lut3d};
use literaw_io::lut::LutInputSpace;
use literaw_io::lut::cube::{parse, write};
use literaw_io::lut::lutbin::{encode, normalize};

const BUDGET_IMPORT_65_MS: f64 = 200.0;

fn synth_cube_65_bytes() -> Vec<u8> {
    let n = 65u8;
    let at = |i: u8| f32::from(i) / f32::from(n - 1);
    let mut data = Vec::with_capacity(usize::from(n).pow(3));
    for b in 0..n {
        let bv = at(b);
        for g in 0..n {
            let gv = at(g);
            for r in 0..n {
                let rv = at(r);
                let l = 0.25 * rv + 0.65 * gv + 0.1 * bv;
                data.push([
                    rv + 0.15 * l * (1.0 - rv),
                    gv * (0.92 + 0.08 * l),
                    bv + 0.2 * (1.0 - l) * (1.0 - bv) - 0.15 * l * bv,
                ]);
            }
        }
    }
    let cube = CubeFile {
        title: Some("SYN-LOOK-65".to_owned()),
        shaper: None,
        lut3d: Some(Lut3d {
            size: u32::from(n),
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }),
    };
    write(&cube).into_bytes()
}

fn p95(mut s: Vec<f64>) -> f64 {
    s.sort_by(f64::total_cmp);
    s.get(((s.len() as f64) * 0.95).ceil().max(1.0) as usize - 1)
        .copied()
        .unwrap_or(f64::NAN)
}

struct Row {
    name: &'static str,
    p95_ms: f64,
    budget_ms: f64,
}

fn write_results(rows: &[Row]) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("look-io.json")) else {
        return;
    };
    let entries: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{{\"name\":\"{}\",\"p95_ms\":{:.3},\"budget_ms\":{:.1},\"pass\":{}}}",
                r.name,
                r.p95_ms,
                r.budget_ms,
                r.p95_ms <= r.budget_ms
            )
        })
        .collect();
    let _ = writeln!(
        f,
        "{{\"spec\":\"SPEC-P08\",\"results\":[{}]}}",
        entries.join(",")
    );
}

// TC-PERF-PRF-001
fn benches(c: &mut Criterion) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bench-cube");
    std::fs::create_dir_all(&dir).expect("create bench dir");
    let raw = synth_cube_65_bytes();
    let tmp_path = dir.join("out.lutbin.tmp");
    let dst_path = dir.join("out.lutbin");

    let mut group = c.benchmark_group("io_cube");
    group.sample_size(20);

    let mut rows = Vec::new();
    let mut run = |name: &'static str, budget_ms: f64, f: &mut dyn FnMut()| {
        let mut s = Vec::new();
        group.bench_function(name, |b| {
            b.iter_custom(|iters| {
                let mut total = 0.0;
                for _ in 0..iters {
                    let start = Instant::now();
                    f();
                    let ms = start.elapsed().as_secs_f64() * 1e3;
                    s.push(ms);
                    total += ms;
                }
                std::time::Duration::from_secs_f64(total / 1e3)
            });
        });
        rows.push(Row {
            name,
            p95_ms: p95(std::mem::take(&mut s)),
            budget_ms,
        });
    };

    run("io/cube_parse_65", BUDGET_IMPORT_65_MS, &mut || {
        let parsed = parse(black_box(&raw)).expect("parse 65^3");
        black_box(parsed);
    });

    run("io/cube_import_65", BUDGET_IMPORT_65_MS, &mut || {
        let parsed = parse(black_box(&raw)).expect("parse 65^3");
        let norm = normalize(parsed);
        let bin = encode(&norm, LutInputSpace::DisplaySrgb).expect("encode lutbin");
        std::fs::write(&tmp_path, &bin).expect("write tmp");
        std::fs::rename(&tmp_path, &dst_path).expect("rename lutbin");
        black_box(bin.len());
    });

    group.finish();
    write_results(&rows);
}

criterion_group!(cube, benches);
criterion_main!(cube);
