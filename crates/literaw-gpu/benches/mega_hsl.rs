//! SPEC-P07 TC-PERF-HSL-001 (REQ-P07-18, AC-P07-14): N11 (HSL 8 dải) + N12 (color grading) trong
//! Mega-Pass ≤ 0,6 ms @L2 Tier B (≤ 2 ms @L0 24MP; Tier A ≤ 0,2 / 1,5 ms). Đo `encode` + submit + chờ GPU,
//! bật/tắt N11+N12 để lấy chênh lệch. Không có adapter wgpu → bỏ qua. Số liệu trên llvmpipe không đại diện
//! cho phần cứng Tier B.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::gpu;
use literaw_color::drt::{DRT_V1, inverse};
use literaw_core::nodes::grading::masks::GRADING_CONSTS;
use literaw_core::nodes::grading::{GradingParamsGpu, GradingResolved};
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS};
use literaw_core::nodes::hsl::{HslParamsGpu, HslResolved};
use literaw_core::params::{Grading, Hsl, HslBand, Wheel};
use literaw_gpu::megapass::{GRADING_PARAMS_SIZE, HSL_PARAMS_SIZE, MegaPass};
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);
const F32: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const STORE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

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
            format: F32,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    )
}

/// Đóng gói uniform N11 theo `hsl_uniforms.wgsl` (cùng cách `tests/hsl_parity.rs`).
fn hsl_uniform(p: &HslResolved) -> HslParamsGpu {
    let b = BandCenters::compute();
    let split = |v: [f64; 8]| -> [[f32; 4]; 2] {
        std::array::from_fn(|i| std::array::from_fn(|j| v[i * 4 + j] as f32))
    };
    let hue = std::array::from_fn(|k| {
        let gap = if p.h[k] >= 0.0 {
            b.gap_pos[k]
        } else {
            b.gap_neg[k]
        };
        p.h[k] / 100.0 * HSL_CONSTS.hue_frac * gap
    });
    HslParamsGpu {
        centers: split(b.c),
        gap_pos: split(b.gap_pos),
        gap_neg: split(b.gap_neg),
        hue: split(hue),
        sat: split(p.s.map(|v| v / 100.0)),
        lum: split(p.l.map(|v| HSL_CONSTS.lum_ev * v / 100.0)),
        consts: [
            HSL_CONSTS.gate_lo as f32,
            HSL_CONSTS.gate_hi as f32,
            f32::from(u8::from(p.has_bands())),
            f32::from(u8::from(p.vibrance != 0.0 || p.saturation != 0.0)),
        ],
        vibsat: [
            (p.vibrance / 100.0) as f32,
            (p.saturation / 100.0) as f32,
            0.0,
            0.0,
        ],
    }
}

/// Đóng gói uniform N12 theo `grading_parity.rs::gp`.
fn grading_uniform(g: &Grading) -> GradingParamsGpu {
    let r = GradingResolved::from_params(g);
    let k = GRADING_CONSTS;
    let tint = r.tint.map(|t| t.map(|v| (k.kappa * v) as f32));
    let pivot = 0.5 - 0.25 * f64::from(g.balance) / 100.0;
    let y_max = DRT_V1.y_max as f32;
    GradingParamsGpu {
        tint_sm: [tint[0][0], tint[0][1], tint[1][0], tint[1][1]],
        tint_hg: [tint[2][0], tint[2][1], tint[3][0], tint[3][1]],
        lum: r.lum.map(|v| (k.lum_ev * v) as f32),
        masks: [
            (0.6 * pivot) as f32,
            (pivot + 0.4 * (1.0 - pivot)) as f32,
            (k.tau_min + k.tau_span * f64::from(g.blending) / 100.0) as f32,
            f32::from(u8::from(!r.is_identity())),
        ],
        lp: [y_max, inverse([y_max; 3], &DRT_V1)[0], 0.0, 0.0],
        pad: [0.0; 4],
    }
}

fn bench_mega_hsl(c: &mut Criterion) {
    let Some((device, queue)) = gpu() else {
        eprintln!("mega_hsl: không có adapter wgpu, bỏ qua");
        return;
    };
    let hsl = Hsl {
        red: HslBand { h: 10, s: 20, l: 0 },
        blue: HslBand {
            h: -15,
            s: 30,
            l: 10,
        },
        ..Hsl::default()
    };
    let hsl_bytes: Box<[u8; HSL_PARAMS_SIZE]> = Box::new(bytemuck::cast(hsl_uniform(
        &HslResolved::from_params(&hsl, 10, 15),
    )));
    let grading = Grading {
        shadows: Wheel {
            h: 220,
            s: 25,
            l: -10,
        },
        highlights: Wheel { h: 40, s: 15, l: 5 },
        blending: 50,
        balance: 0,
        ..Grading::default()
    };
    let grade_bytes: Box<[u8; GRADING_PARAMS_SIZE]> =
        Box::new(bytemuck::cast(grading_uniform(&grading)));
    let mut mega = MegaPass::new(&device, &queue, STORE);

    let mut group = c.benchmark_group("mega_hsl");
    for (name, size) in [("l2", L2), ("l0", L0)] {
        let src = frame(&device, &queue, size);
        for (label, on) in [("off", false), ("on", true)] {
            mega.set_grading(on.then_some(&*grade_bytes));
            let hsl_arg = on.then_some(&*hsl_bytes);
            group.bench_function(format!("{name}_{label}"), |b| {
                b.iter(|| {
                    let mut enc =
                        device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                    let out = mega.encode(&device, &mut enc, &src, None, hsl_arg, None);
                    queue.submit([enc.finish()]);
                    device
                        .poll(wgpu::PollType::wait_indefinitely())
                        .expect("poll");
                    black_box(out)
                });
            });
        }
    }
    mega.set_grading(None);
    group.finish();
}

criterion_group!(benches, bench_mega_hsl);
criterion_main!(benches);
