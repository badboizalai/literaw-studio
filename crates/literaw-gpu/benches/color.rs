//! TC-PERF-COLOR-001: GPU N05+N06 (không DCP, có DCP) và N18 ở L2 (1 500×1 000) và L0 (6000×4000).
//! Ngân sách SPEC-P04 §5 theo Tier A / B / C; tier chọn bằng `LITERAW_BENCH_TIER` (mặc định B).
//! Kết quả: `target/bench/color-gpu.json`. Không có adapter wgpu → bỏ qua và ghi `skipped`.
//! shortcut: nguồn là Rgba32Float (như test N06), không rgba16float của N04 → băng thông cao hơn
//! thực tế; nâng khi có upload f16 cho bench.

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
use literaw_color::dcp::{Dcp, DcpTables, HsmTable};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::icc::TargetKind;
use literaw_core::nodes::color_base::{ColorBaseParamsGpu, ColorBaseSource};
use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
use literaw_core::params::DevelopParams;
use literaw_gpu::nodes::color_base::ColorBase;
use literaw_gpu::nodes::output::Output;
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);

/// Ngân sách SPEC-P04 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/n05n06_l2", [0.2, 0.4, 1.5]),
    ("gpu/n05n06_l0", [1.5, 4.0, 15.0]),
    ("gpu/n06_dcp_l2", [0.4, 1.0, 3.0]),
    ("gpu/n06_dcp_l0", [4.0, 10.0, 40.0]),
    ("gpu/n18_l2", [0.5, 1.5, 5.0]),
    ("gpu/n18_l0", [3.0, 8.0, 30.0]),
];

fn frame(device: &wgpu::Device, queue: &wgpu::Queue, (w, h): (u32, u32)) -> wgpu::Texture {
    let mut s = 0x9e37_79b9_u32;
    let px: Vec<[f32; 4]> = (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = (s >> 8) as f32 / 16_777_216.0;
            [v, 0.5 * v + 0.25, 1.0 - v, 0.0]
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

fn cam_params() -> ColorBaseParamsGpu {
    let cm = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let src = ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm))
            .expect("camera"),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
    };
    src.resolve(&DevelopParams::default()).expect("as shot")
}

/// Bảng HSM 90×30×1 (2 illuminant) + LookTable 36×8×16, như bộ dựng trong test N06.
fn table(dims: [u16; 3], srgb_gamma_v: bool, phase: f32) -> HsmTable {
    let [hue_divs, sat_divs, val_divs] = dims;
    let mut data = Vec::new();
    for v in 0..val_divs {
        for h in 0..hue_divs {
            let a = f32::from(h) / f32::from(hue_divs) * std::f32::consts::TAU + phase;
            for s in 0..sat_divs {
                let k = f32::from(s) / f32::from(sat_divs - 1);
                let dv = 0.1 * k * (a.cos() + f32::from(v) / f32::from(val_divs));
                data.push([12.0 * k * a.sin(), 1.0 + 0.2 * k * a.cos(), 1.0 + dv]);
            }
        }
    }
    HsmTable {
        hue_divs,
        sat_divs,
        val_divs,
        srgb_gamma_v,
        data,
    }
}

fn dcp_tables() -> DcpTables {
    let dcp = Dcp {
        unique_camera_model: String::new(),
        profile_name: String::new(),
        copyright: None,
        mats: DngMatrices {
            illum_cct: [Some(2856.0), Some(6504.0)],
            ..DngMatrices::default()
        },
        hsm: [
            Some(table([90, 30, 1], false, 0.0)),
            Some(table([90, 30, 1], false, 0.7)),
        ],
        look: Some(table([36, 8, 16], true, 1.2)),
        embed_policy: 0,
        baseline_exposure_offset: 0.0,
        file_hash: [0; 32],
    };
    DcpTables::new(&dcp).expect("matrices").expect("tables")
}

fn with_dcp(base: &ColorBaseParamsGpu, t: &DcpTables) -> ColorBaseParamsGpu {
    ColorBaseParamsGpu {
        work_to_prophoto: t.work_to_prophoto,
        prophoto_to_work: t.prophoto_to_work,
        hsm_dims: t.hsm_dims,
        look_dims: t.look_dims,
        hsm_blend: t.hsm_blend(4000.0),
        intensity: 100.0,
        flags: base.flags | t.flags,
        ..*base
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
        eprintln!("SKIP color GPU bench: không có adapter wgpu");
        return;
    };
    let cb = ColorBase::new(&device);
    let out = Output::new(&device, &queue);
    let p = cam_params();
    let dcp = dcp_tables();
    let pd = with_dcp(&p, &dcp);
    let out_p = OutputTransform::new(
        OutputTarget {
            kind: TargetKind::Srgb,
            icc_hash: None,
            bits: BitDepth::U8,
            dither: true,
        },
        None,
    )
    .expect("transform")
    .params([0, 0]);
    let src2 = frame(&device, &queue, L2);
    let src0 = frame(&device, &queue, L0);
    let mut group = c.benchmark_group("gpu_color");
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

    run("gpu/n05n06_l2", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = cb.encode(&device, &mut enc, &src2, &p, None).expect("n06");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n05n06_l0", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = cb.encode(&device, &mut enc, &src0, &p, None).expect("n06");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n06_dcp_l2", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = cb
                .encode(&device, &mut enc, &src2, &pd, Some(&dcp))
                .expect("n06 dcp");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n06_dcp_l0", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = cb
                .encode(&device, &mut enc, &src0, &pd, Some(&dcp))
                .expect("n06 dcp");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n18_l2", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = out
                .encode(&device, &mut enc, &src2, None, &out_p)
                .expect("n18");
            queue.submit([enc.finish()]);
        })
    });
    run("gpu/n18_l0", &mut || {
        timed(&device, || {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let _ = out
                .encode(&device, &mut enc, &src0, None, &out_p)
                .expect("n18");
            queue.submit([enc.finish()]);
        })
    });
    group.finish();
}

fn write_results(rows: &[Row], skipped: bool) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("color-gpu.json")) else {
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
        "{{\"spec\":\"SPEC-P04\",\"tier\":\"{tier}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    );
}

fn color_gpu(c: &mut Criterion) {
    let mut rows = Vec::new();
    bench_all(c, &mut rows);
    write_results(&rows, rows.is_empty());
}

criterion_group!(benches, color_gpu);
criterion_main!(benches);
