//! TC-PERF-DEMOS-001/-003: GPU demosaic timings (upload, N01, RCD, HQ, M1, M3) on full frames.
//! Wall-clock quanh `queue.submit` + `device.poll(Wait)` (fallback của SPEC-P03 §5; chưa dùng timestamp query).
//! Tier chọn bằng `LITERAW_BENCH_TIER` (A|B|C, mặc định B). Kết quả: `target/bench/demosaic-gpu.json`.
//! Không có adapter wgpu → bỏ qua và ghi `skipped`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;
use std::io::Write;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::{ALGO, BLACK, WB, WHITE, XTRANS, gpu, params};
use literaw_core::nodes::demosaic::AlgoParams;
use literaw_core::nodes::demosaic::hq::HALO_HQ;
use literaw_core::nodes::demosaic::markesteijn::{HALO_M1, HALO_M3, xtrans_tables};
use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::HALO_RCD;
use literaw_core::nodes::demosaic::tile::{Roi, TilePlan};
use literaw_gpu::nodes::demosaic::{Hq, Markesteijn, Normalize, Rcd};

const BAYER: (u32, u32) = (6000, 4000);
const XTRANS_SIZE: (u32, u32) = (6240, 4160);
const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
const M3: AlgoParams = AlgoParams { n_dirs: 8, ..ALGO };

/// Ngân sách SPEC-P03 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/upload_24mp", [5.0, 8.0, 25.0]),
    ("gpu/n01_24mp", [0.5, 1.5, 6.0]),
    ("gpu/rcd_24mp", [8.0, 20.0, 80.0]),
    ("gpu/hq_24mp", [25.0, 60.0, 250.0]),
    ("gpu/m1_26mp", [25.0, 60.0, 250.0]),
    ("gpu/m3_26mp", [90.0, 250.0, 1200.0]),
];

fn synth_mosaic(w: u32, h: u32) -> Vec<u16> {
    let mut s = 0x9e37_79b9_u32;
    (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            1024 + (s >> 18) as u16 % 15000
        })
        .collect()
}

fn raw<'a>(mosaic: &'a [u16], (w, h): (u32, u32), cfa: &'a Cfa, black: &'a [f32]) -> RawMosaic<'a> {
    RawMosaic {
        mosaic,
        width: w,
        height: h,
        cfa,
        black_per_cfa: black,
        white: WHITE,
        wb_ref: WB,
    }
}

fn tier() -> usize {
    match std::env::var("LITERAW_BENCH_TIER").as_deref() {
        Ok("A") => 0,
        Ok("C") => 2,
        _ => 1,
    }
}

fn budget(name: &str) -> f64 {
    BUDGETS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(f64::NAN, |(_, b)| b[tier()])
}

fn p95(mut s: Vec<f64>) -> f64 {
    s.sort_by(f64::total_cmp);
    s.get(((s.len() as f64) * 0.95).ceil().max(1.0) as usize - 1)
        .copied()
        .unwrap_or(f64::NAN)
}

/// Đo một lần chạy: `run` encode + submit, rồi chờ GPU xong. Trả ms.
fn timed(device: &wgpu::Device, run: impl FnOnce()) -> f64 {
    let start = Instant::now();
    run();
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    start.elapsed().as_secs_f64() * 1e3
}

struct Row {
    name: &'static str,
    p95_ms: f64,
    budget_ms: f64,
}

fn bench_all(c: &mut Criterion, rows: &mut Vec<Row>) {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP demosaic GPU bench: không có adapter wgpu");
        return;
    };
    let (bw, bh) = BAYER;
    let (xw, xh) = XTRANS_SIZE;
    let bmosaic = synth_mosaic(bw, bh);
    let xmosaic = synth_mosaic(xw, xh);
    let xcfa = XTRANS;
    let Cfa::XTrans(xpat) = xcfa else {
        panic!("cần X-Trans");
    };
    let black_b = &BLACK[..4];
    let rb = raw(&bmosaic, BAYER, &RGGB, black_b);
    let rx = raw(&xmosaic, XTRANS_SIZE, &xcfa, &BLACK);

    let (n01, rcd, hq, mk) = (
        Normalize::new(&device),
        Rcd::new(&device),
        Hq::new(&device),
        Markesteijn::new(&device),
    );
    let tables = xtrans_tables(&xpat, 1).expect("tables m1");
    let (py, px) = tables.halfsize_phase;
    let tables1 = mk
        .upload_tables(
            &device,
            [tables.n_dirs, py.into(), px.into(), 0],
            &tables.taps,
        )
        .expect("upload m1");
    let tables3 = xtrans_tables(&xpat, 3).expect("tables m3");
    let (py3, px3) = tables3.halfsize_phase;
    let tables3 = mk
        .upload_tables(
            &device,
            [tables3.n_dirs, py3.into(), px3.into(), 0],
            &tables3.taps,
        )
        .expect("upload m3");

    let full = |(w, h): (u32, u32)| Roi { x: 0, y: 0, w, h };
    let tile_b = |halo: u32| TilePlan::new(bw, bh, full(BAYER), 0, halo, &RGGB).tiles[0];
    let tile_x = |halo: u32| TilePlan::new(xw, xh, full(XTRANS_SIZE), 0, halo, &xcfa).tiles[0];
    let (pb_rcd, pb_hq) = (
        params(&rb, &tile_b(HALO_RCD)),
        params(&rb, &tile_b(HALO_HQ)),
    );
    let px_m1 = params(&rx, &tile_x(HALO_M1));
    let px_m3 = params(&rx, &tile_x(HALO_M3));
    let pb_n01 = params(&rb, &tile_b(0));

    let mut group = c.benchmark_group("gpu_demosaic");
    group.sample_size(30);

    let mut run = |name: &'static str, f: &mut dyn FnMut() -> f64| {
        let mut s = Vec::new();
        group.bench_function(name, |b| {
            b.iter_custom(|iters| {
                let mut total = 0.0;
                for _ in 0..iters {
                    let ms = black_box(f());
                    s.push(ms);
                    total += ms;
                }
                std::time::Duration::from_secs_f64(total / 1e3)
            });
        });
        rows.push(Row {
            name,
            p95_ms: p95(std::mem::take(&mut s)),
            budget_ms: budget(name),
        });
    };

    run("gpu/upload_24mp", &mut || {
        timed(&device, || {
            let _ = n01
                .upload(&device, &queue, &bmosaic, (bw, bh))
                .expect("upload");
        })
    });

    let mosaic_b = n01
        .upload(&device, &queue, &bmosaic, (bw, bh))
        .expect("upload");
    let mosaic_x = n01
        .upload(&device, &queue, &xmosaic, (xw, xh))
        .expect("upload x");

    run("gpu/n01_24mp", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = n01
                .encode(&device, &mut enc, &mosaic_b, &pb_n01)
                .expect("n01");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/rcd_24mp", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let norm = n01
                .encode(&device, &mut enc, &mosaic_b, &pb_rcd)
                .expect("n01");
            let _ = rcd
                .encode(&device, &mut enc, &norm, &pb_rcd, &ALGO)
                .expect("rcd");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/hq_24mp", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let norm = n01
                .encode(&device, &mut enc, &mosaic_b, &pb_hq)
                .expect("n01");
            let _ = hq
                .encode(&device, &mut enc, &norm, &pb_hq, &ALGO)
                .expect("hq");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/m1_26mp", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let norm = n01
                .encode(&device, &mut enc, &mosaic_x, &px_m1)
                .expect("n01");
            let _ = mk
                .encode_m1(&device, &mut enc, &norm, &px_m1, &ALGO, &tables1)
                .expect("m1");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/m3_26mp", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let norm = n01
                .encode(&device, &mut enc, &mosaic_x, &px_m3)
                .expect("n01");
            let _ = mk
                .encode_m3(&device, &mut enc, &norm, &px_m3, &M3, &tables3)
                .expect("m3");
            queue.submit([enc.finish()]);
        })
    });
    group.finish();
}

fn write_results(rows: &[Row], skipped: bool) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("demosaic-gpu.json")) else {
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
    let tier = ["A", "B", "C"][tier()];
    let _ = writeln!(
        f,
        "{{\"spec\":\"SPEC-P03\",\"tier\":\"{tier}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    );
}

fn demosaic_gpu(c: &mut Criterion) {
    let mut rows = Vec::new();
    bench_all(c, &mut rows);
    write_results(&rows, rows.is_empty());
}

criterion_group!(benches, demosaic_gpu);
criterion_main!(benches);
