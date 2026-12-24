//! SPEC-P06 TC-PERF-CRV-002 (REQ-P06-15, AC-P06-12): N09 trong Mega-Pass ≤ 0,3 ms @L2 Tier B
//! (≤ 2 ms @L0 24MP). Đo `encode` + submit + chờ GPU, bật/tắt N09 (`curve`) để lấy chênh lệch.
//! Không có adapter wgpu → bỏ qua. Số liệu trên llvmpipe không đại diện cho phần cứng Tier B.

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
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved};
use literaw_core::params::Curve;
use literaw_gpu::megapass::{CURVE_LUT_LEN, MegaPass};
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

fn bench_mega_curve(c: &mut Criterion) {
    let Some((device, queue)) = gpu() else {
        eprintln!("mega_curve: không có adapter wgpu, bỏ qua");
        return;
    };
    let curve = Curve {
        rgb: vec![[0.0, 0.0], [0.25, 0.2], [0.75, 0.85], [1.0, 1.0]],
        lift_blacks: 20,
        ..Curve::default()
    };
    let lut: Box<[f32; CURVE_LUT_LEN]> = CurveResolved::from_params(&curve, &CURVE_CONSTS).bake();
    let mut mega = MegaPass::new(&device, &queue, STORE);

    let mut group = c.benchmark_group("mega_curve");
    for (name, size) in [("l2", L2), ("l0", L0)] {
        let src = frame(&device, &queue, size);
        for (label, lut) in [("off", None), ("on", Some(&*lut))] {
            group.bench_function(format!("{name}_{label}"), |b| {
                b.iter(|| {
                    let mut enc =
                        device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                    let out = mega.encode(&device, &mut enc, &src, lut, None, None);
                    queue.submit([enc.finish()]);
                    device
                        .poll(wgpu::PollType::wait_indefinitely())
                        .expect("poll");
                    black_box(out)
                });
            });
        }
    }
    group.finish();
}

criterion_group!(benches, bench_mega_curve);
criterion_main!(benches);
