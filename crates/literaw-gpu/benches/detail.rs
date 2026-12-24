//! TC-PERF-DET-001: N04N (à trous) @L0 24MP và @L2, N10D @L0/@L1, ước lượng nhiễu CPU (crop 50 %, bước 2).
//! Ngân sách SPEC-P09 §5 theo Tier A / B / C; tier chọn bằng `LITERAW_BENCH_TIER` (mặc định B).
//! Kết quả: `target/bench/detail-gpu.json`. Không có adapter wgpu → bỏ qua và ghi `skipped`.
//! shortcut: thời gian GPU gồm upload + readback (API `run` đồng bộ); kiểm hồi quy 10 % so với
//! baseline là việc của CI, chưa có trong bench này.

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
use demosaic_util::gpu;
use literaw_core::nodes::denoise::noise_model::estimate_noise;
use literaw_core::nodes::denoise::{
    DENOISE_IMPL, DenoiseConsts, DenoiseParamsGpu, DenoiseResolved, NoiseModel,
};
use literaw_core::nodes::sharpen::{SharpenParamsGpu, SharpenResolved};
use literaw_core::params::Denoise;
use literaw_gpu::nodes::detail::{AtrousDenoise, Sharpen, SharpenView};

const L0: (u32, u32) = (6000, 4000);
const L1: (u32, u32) = (3000, 2000);
const L2: (u32, u32) = (1500, 1000);

/// Ngân sách SPEC-P09 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/n04n_l0", [12.0, 30.0, 90.0]),
    ("gpu/n04n_l2", [1.0, 3.0, 9.0]),
    ("gpu/n10d_l0", [4.0, 10.0, 30.0]),
    ("gpu/n10d_l1", [1.0, 3.0, 8.0]),
    ("cpu/noise_estimate_l0", [40.0, 40.0, 40.0]),
];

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

/// Ảnh giả tất định (LCG) cho đo thời gian; giá trị dữ liệu không ảnh hưởng thời gian.
fn image(w: u32, h: u32) -> Vec<[f32; 3]> {
    let mut s = 0x9e37_79b9_u32;
    let mut next = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (s >> 8) as f32 / 16_777_216.0
    };
    (0..w * h).map(|_| [next(), next(), next()]).collect()
}

fn noise_model() -> NoiseModel {
    NoiseModel {
        a: [0.002, 0.001, 0.003],
        b: [1e-4, 1e-4, 2e-4],
        wb: [2.0, 1.0, 1.6],
        valid_bins: [32, 32, 32],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    }
}

/// Uniform theo contract cho một pass (cùng cách với test của `detail.rs`).
fn uniform(r: &DenoiseResolved, scale: u32, dilation: u32) -> DenoiseParamsGpu {
    let l = r.level as usize;
    let shift = |t: [f32; 4]| std::array::from_fn(|j| t.get(j + l).copied().unwrap_or(0.0));
    let pad = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
    DenoiseParamsGpu {
        a: pad(r.model.a),
        b: pad(r.model.b),
        wb: pad(r.model.wb),
        g_luma: shift(DenoiseConsts::G_LUMA),
        h_chroma: shift(DenoiseConsts::H_CHROMA),
        k_y: r.k_y,
        k_c: r.k_c,
        retain: r.retain,
        level_noise: DenoiseConsts::LEVEL_NOISE_FACTOR
            .powi(i32::try_from(r.level).unwrap_or(i32::MAX)),
        scale,
        dilation,
        _pad: [0; 2],
    }
}

fn sharpen_uniform(s: &SharpenResolved) -> SharpenParamsGpu {
    SharpenParamsGpu {
        sigma: s.sigma,
        k: s.k,
        tau: s.tau,
        mask_t: s.mask_t,
        mask_mu: s.mask_mu,
        radius_px: (3.0 * s.sigma).ceil() as u32,
        enabled: 1,
        _pad: 0,
    }
}

struct Row {
    name: &'static str,
    p95_ms: f64,
    budget_ms: f64,
}

fn bench_all(c: &mut Criterion, rows: &mut Vec<Row>) {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP detail GPU bench: không có adapter wgpu");
        return;
    };
    let atrous = AtrousDenoise::new(&device, true);
    let sharpen = Sharpen::new(&device);
    let p = Denoise {
        luma: 70,
        luma_detail: 40,
        chroma: 60,
        ..Denoise::default()
    };
    let r0 = DenoiseResolved::from_params(&p, 0, noise_model());
    let r2 = DenoiseResolved::from_params(&p, 2, noise_model());
    let s0 = SharpenResolved::from_params(60, 1.0, 25, 0, 0).expect("enabled");
    let s1 = SharpenResolved::from_params(60, 1.0, 25, 0, 1).expect("enabled");
    let (src0, src1, src2) = (image(L0.0, L0.1), image(L1.0, L1.1), image(L2.0, L2.1));
    let mut img0 = src0.clone();
    let mut img1 = src1.clone();
    let mut img2 = src2.clone();
    let noise_crop = image(L1.0, L1.1);

    let mut group = c.benchmark_group("gpu_detail");
    group.sample_size(20);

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

    // shortcut: ảnh L0 nằm trọn trong 1 storage buffer (RGBA f32); adapter yếu (llvmpipe: 128 MB)
    // không đủ ⇒ bỏ dòng L0 thay vì panic; tile 2048² ở executor T-P09-08.
    let l0_fits =
        u64::from(L0.0) * u64::from(L0.1) * 16 <= device.limits().max_storage_buffer_binding_size;
    if !l0_fits {
        eprintln!("SKIP gpu/n04n_l0, gpu/n10d_l0: buffer L0 vượt max_storage_buffer_binding_size");
    }
    if l0_fits {
        run("gpu/n04n_l0", &mut || {
            img0.copy_from_slice(&src0);
            let t = Instant::now();
            atrous
                .run(&device, &queue, &mut img0, L0, 0, |s, d| uniform(&r0, s, d))
                .expect("n04n l0");
            t.elapsed().as_secs_f64() * 1e3
        });
    }
    run("gpu/n04n_l2", &mut || {
        img2.copy_from_slice(&src2);
        let t = Instant::now();
        atrous
            .run(&device, &queue, &mut img2, L2, 2, |s, d| uniform(&r2, s, d))
            .expect("n04n l2");
        t.elapsed().as_secs_f64() * 1e3
    });
    if l0_fits {
        run("gpu/n10d_l0", &mut || {
            img0.copy_from_slice(&src0);
            let t = Instant::now();
            sharpen
                .run(
                    &device,
                    &queue,
                    &mut img0,
                    L0,
                    &sharpen_uniform(&s0),
                    SharpenView::Sharpened,
                )
                .expect("n10d l0");
            t.elapsed().as_secs_f64() * 1e3
        });
    }
    run("gpu/n10d_l1", &mut || {
        img1.copy_from_slice(&src1);
        let t = Instant::now();
        sharpen
            .run(
                &device,
                &queue,
                &mut img1,
                L1,
                &sharpen_uniform(&s1),
                SharpenView::Sharpened,
            )
            .expect("n10d l1");
        t.elapsed().as_secs_f64() * 1e3
    });
    run("cpu/noise_estimate_l0", &mut || {
        let t = Instant::now();
        black_box(estimate_noise(
            &noise_crop,
            L1.0,
            L1.1,
            1.0,
            [2.0, 1.0, 1.6],
        ));
        t.elapsed().as_secs_f64() * 1e3
    });
    group.finish();
}

fn write_results(rows: &[Row], skipped: bool) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("detail-gpu.json")) else {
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
        "{{\"spec\":\"SPEC-P09\",\"tier\":\"{tier}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    );
}

fn detail_gpu(c: &mut Criterion) {
    let mut rows = Vec::new();
    bench_all(c, &mut rows);
    write_results(&rows, rows.is_empty());
}

criterion_group!(benches, detail_gpu);
criterion_main!(benches);
