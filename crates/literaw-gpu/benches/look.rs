//! TC-PERF-PRF-001: GPU N13 (LUT 33³ và 65³) ở L2 (1500×1000) và L0 (6000×4000, 24MP),
//! cùng upload LUT 65³ lên GPU.
//! Ngân sách SPEC-P08 §5 theo Tier A / B / C; tier chọn bằng `LITERAW_BENCH_TIER` (mặc định B).
//! Kết quả: `target/bench/look-gpu.json`. Không có adapter wgpu → bỏ qua và ghi `skipped`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::gpu;
use literaw_color::lut::{CubeFile, Lut3d};
use literaw_gpu::lut_cache::GpuLut;
use literaw_gpu::megapass::{Look, MegaPass};
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);

/// Ngân sách SPEC-P08 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/n13_33_l2", [0.4, 1.0, 4.0]),
    ("gpu/n13_33_l0", [4.0, 10.0, 40.0]),
    ("gpu/n13_65_l2", [0.4, 1.0, 4.0]),
    ("gpu/n13_65_l0", [4.0, 10.0, 40.0]),
    ("gpu/upload_lut_65", [20.0, 20.0, 20.0]),
];

fn synth_lut(n: u8) -> CubeFile {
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
    CubeFile {
        title: None,
        shaper: None,
        lut3d: Some(Lut3d {
            size: u32::from(n),
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }),
    }
}

fn frame(device: &wgpu::Device, queue: &wgpu::Queue, (w, h): (u32, u32)) -> wgpu::Texture {
    let mut s = 0x9e37_79b9_u32;
    let px: Vec<[f32; 4]> = (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = (s >> 8) as f32 / 16_777_216.0;
            [v, 0.5 * v + 0.25, 1.0 - v, 1.0]
        })
        .collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    )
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

// TC-PERF-PRF-001
fn bench_all(c: &mut Criterion, rows: &mut Vec<Row>) {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP look GPU bench: không có adapter wgpu");
        return;
    };
    let mut mega = MegaPass::new(&device, &queue, wgpu::TextureFormat::Rgba16Float);
    let cube33 = synth_lut(33);
    let cube65 = synth_lut(65);
    let gpu33 = Arc::new(GpuLut::upload(&device, &queue, &cube33));
    let gpu65 = Arc::new(GpuLut::upload(&device, &queue, &cube65));
    let look33 = Look {
        first: Some((gpu33, 0)),
        second: None,
        amount: 1.0,
        skin_protect: 0.6,
        skin_scope: 0,
        mask: None,
    };
    let look65 = Look {
        first: Some((gpu65, 0)),
        second: None,
        amount: 1.0,
        skin_protect: 0.6,
        skin_scope: 0,
        mask: None,
    };
    let src2 = frame(&device, &queue, L2);
    let src0 = frame(&device, &queue, L0);

    let mut group = c.benchmark_group("gpu_look");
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

    run("gpu/n13_33_l2", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = mega.encode(&device, &mut enc, &src2, None, None, Some(&look33));
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n13_33_l0", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = mega.encode(&device, &mut enc, &src0, None, None, Some(&look33));
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n13_65_l2", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = mega.encode(&device, &mut enc, &src2, None, None, Some(&look65));
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n13_65_l0", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = mega.encode(&device, &mut enc, &src0, None, None, Some(&look65));
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/upload_lut_65", &mut || {
        timed(&device, || {
            let _ = black_box(GpuLut::upload(&device, &queue, &cube65));
            queue.submit([]);
        })
    });
    group.finish();
}

fn write_results(rows: &[Row], skipped: bool) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("look-gpu.json")) else {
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
        "{{\"spec\":\"SPEC-P08\",\"tier\":\"{tier}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    );
}

fn look_gpu(c: &mut Criterion) {
    let mut rows = Vec::new();
    bench_all(c, &mut rows);
    write_results(&rows, rows.is_empty());
}

criterion_group!(benches, look_gpu);
criterion_main!(benches);
