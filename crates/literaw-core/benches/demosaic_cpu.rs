//! TC-PERF-DEMOS-004: CPU reference demosaic (RCD 24MP Bayer, M3 26MP X-Trans) on an 8-thread pool.
//! Budget per Tier: SPEC-P03 §5 (`bench/baselines/demosaic.json`). Results: `target/bench/demosaic-cpu.json` (tại gốc workspace).

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use std::hint::black_box;
use std::io::Write;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::nodes::demosaic::markesteijn::markesteijn3_cpu;
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::rcd_cpu;
use literaw_core::nodes::demosaic::tile::Roi;

const THREADS: usize = 8;
const BAYER: (u32, u32) = (6000, 4000);
const XTRANS: (u32, u32) = (6240, 4160);
const BLACK: [f32; 36] = [1024.0; 36];
const WHITE: f32 = 16383.0;
const WB: [f32; 3] = [1.9, 1.0, 1.6];
const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
const XTRANS_PATTERN: [[u8; 6]; 6] = [
    [1, 2, 1, 1, 0, 1],
    [0, 1, 0, 2, 1, 2],
    [1, 2, 1, 1, 0, 1],
    [1, 0, 1, 1, 2, 1],
    [2, 1, 2, 0, 1, 0],
    [1, 0, 1, 1, 2, 1],
];

/// Mosaic tổng hợp (LCG cố định seed) — đủ phân bố để không gây nhánh đoán được.
fn synth_mosaic(w: u32, h: u32) -> Vec<u16> {
    let mut s = 0x2545_f491_u32;
    (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            1024 + (s >> 18) as u16 % 15000
        })
        .collect()
}

fn pool() -> rayon::ThreadPool {
    rayon::ThreadPoolBuilder::new()
        .num_threads(THREADS)
        .build()
        .expect("rayon pool")
}

fn bench_rcd(c: &mut Criterion, pool: &rayon::ThreadPool, out: &mut Vec<String>) {
    let (w, h) = BAYER;
    let mosaic = synth_mosaic(w, h);
    let black = &BLACK[..4];
    let raw = RawMosaic {
        mosaic: &mosaic,
        width: w,
        height: h,
        cfa: &RGGB,
        black_per_cfa: black,
        white: WHITE,
        wb_ref: WB,
    };
    let roi = Roi { x: 0, y: 0, w, h };
    let data = normalize_cpu(&raw, roi).expect("n01 cpu");
    let m = NormMosaic {
        data: &data,
        width: w,
        height: h,
        cfa: &RGGB,
        wb_ref: WB,
    };
    let mut group = c.benchmark_group("cpu_demosaic");
    group.sample_size(30);
    let mut samples = Vec::new();
    group.bench_function("rcd_24mp_8t", |b| {
        b.iter_custom(|iters| {
            let start = Instant::now();
            for _ in 0..iters {
                pool.install(|| black_box(rcd_cpu(black_box(&m)).expect("rcd")));
            }
            let d = start.elapsed();
            samples.push(d.as_secs_f64() * 1e3 / iters as f64);
            d
        });
    });
    group.finish();
    out.push(json_entry("cpu/rcd_24mp_8t", &samples));
}

fn bench_m3(c: &mut Criterion, pool: &rayon::ThreadPool, out: &mut Vec<String>) {
    let (w, h) = XTRANS;
    let cfa = Cfa::XTrans(XTRANS_PATTERN);
    let mosaic = synth_mosaic(w, h);
    let raw = RawMosaic {
        mosaic: &mosaic,
        width: w,
        height: h,
        cfa: &cfa,
        black_per_cfa: &BLACK,
        white: WHITE,
        wb_ref: WB,
    };
    let data = normalize_cpu(&raw, Roi { x: 0, y: 0, w, h }).expect("n01 cpu");
    let m = NormMosaic {
        data: &data,
        width: w,
        height: h,
        cfa: &cfa,
        wb_ref: WB,
    };
    let mut group = c.benchmark_group("cpu_demosaic");
    group.sample_size(30);
    let mut samples = Vec::new();
    group.bench_function("m3_26mp_8t", |b| {
        b.iter_custom(|iters| {
            let start = Instant::now();
            for _ in 0..iters {
                pool.install(|| black_box(markesteijn3_cpu(black_box(&m)).expect("m3")));
            }
            let d = start.elapsed();
            samples.push(d.as_secs_f64() * 1e3 / iters as f64);
            d
        });
    });
    group.finish();
    out.push(json_entry("cpu/m3_26mp_8t", &samples));
}

/// p95 đơn giản (nearest-rank) trên mẫu ms/iter.
fn json_entry(name: &str, samples: &[f64]) -> String {
    let mut s = samples.to_vec();
    s.sort_by(f64::total_cmp);
    let p95 = s
        .get(((s.len() as f64) * 0.95).ceil().max(1.0) as usize - 1)
        .copied()
        .unwrap_or(f64::NAN);
    format!(
        "{{\"name\":\"{name}\",\"n\":{},\"p95_ms\":{p95:.3}}}",
        s.len()
    )
}

fn write_results(out: &[String]) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::File::create(dir.join("demosaic-cpu.json")) {
        let _ = writeln!(
            f,
            "{{\"spec\":\"SPEC-P03\",\"results\":[{}]}}",
            out.join(",")
        );
    }
}

fn demosaic_cpu(c: &mut Criterion) {
    let pool = pool();
    let mut out = Vec::new();
    bench_rcd(c, &pool, &mut out);
    bench_m3(c, &pool, &mut out);
    write_results(&out);
}

criterion_group!(benches, demosaic_cpu);
criterion_main!(benches);
