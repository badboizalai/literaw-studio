//! SPEC-P10 TC-PERF-GEO-001 (REQ-P10-19, AC-P10-12): N17 GPU warp (L2 bilinear + TCA, export
//! 24 MP Lanczos-3 + TCA) và N02 vignette @L0 24 MP. Ngân sách SPEC-P10 §5 theo Tier A/B/C.
//! Không có adapter wgpu → bỏ qua và in `SKIP`.
//! shortcut: N02 đo bằng `apply_vignette_cfa` (CPU) vì chưa có node N02 GPU trong `literaw-gpu`;
//! đổi sang shader `geom/vignette.wgsl` khi có node.
//! shortcut: ảnh tổng hợp (gradient, không phải RAW thật); `params` sao chép từ
//! `tests/geometry_warp.rs` vì chưa có builder chung.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::many_single_char_names
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::gpu;
use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{
    CropRect, GeomConsts, GeomMap, Orientation, VignetteParamsGpu, WarpParamsGpu,
};
use literaw_core::nodes::geometry::WarpFilter;
use literaw_core::nodes::lens_vignette::apply_vignette_cfa;
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel, VignetteModel};
use literaw_gpu::nodes::geometry::Warp;
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);
const FULL_CROP: CropRect = CropRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
    angle_deg: 0.0,
};
const PTLENS: DistortionModel = DistortionModel::Ptlens {
    a: 0.01,
    b: -0.03,
    c: 0.005,
};
const TCA_POLY: TcaModel = TcaModel::Poly3 {
    r: [0.0002, -0.0001, 1.0006],
    b: [-0.0002, 0.0001, 0.9993],
};

fn lens(size: (u32, u32)) -> LensResolved {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&PTLENS, 1.0, w, h, r_n),
        distortion: PTLENS,
        tca: TCA_POLY,
        vignette: Some(VignetteModel {
            k: [-0.5, 0.1, -0.02],
        }),
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 1.0,
    }
}

/// Bản đồ hình học: lens + phối cảnh + crop, xuất ở `scale` (1.0 cho L2, 1.0 cho export L0).
fn geom_map(size: (u32, u32), scale: f64) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    let mut m = GeomMap {
        src_size: size,
        out_size: size,
        out_scale: 1.0,
        lens: Some(lens(size)),
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: FULL_CROP,
    };
    let p = literaw_core::params::Perspective {
        v: 15,
        h: -10,
        rotate: 0.0,
        scale: 100,
    };
    Homography {
        h: m.h,
        h_inv: m.h_inv,
    } = perspective_homography(&p, size, None, true);
    m.crop = CropRect {
        x: 0.1,
        y: 0.1,
        w: 0.8,
        h: 0.8,
        angle_deg: 4.0,
    };
    let px = |n: u32| (f64::from(n) * 0.8 * scale) as u32;
    (m.out_size, m.out_scale) = ((px(size.0), px(size.1)), scale);
    m
}

/// `GeomMap` → uniform, như `tests/geometry_warp.rs::params` (h_inv đổi sang gốc tâm O).
fn params(m: &GeomMap, filter: WarpFilter) -> WarpParamsGpu {
    let (sw, sh) = (f64::from(m.src_size.0), f64::from(m.src_size.1));
    let (cx, cy) = (sw / 2.0, sh / 2.0);
    let mut h = m.h_inv;
    for r in &mut h {
        r[2] += r[0] * cx + r[1] * cy;
    }
    let last = h[2];
    for (r, c) in h.iter_mut().zip([cx, cy]) {
        for (a, b) in r.iter_mut().zip(last) {
            *a -= c * b;
        }
    }
    let f = |v: [f64; 4]| v.map(|x| x as f32);
    let o = m.orient.m.map(|r| r.map(f32::from));
    let c = &m.crop;
    let (sin, cos) = c.angle_deg.to_radians().sin_cos();
    let mut p: WarpParamsGpu = bytemuck::Zeroable::zeroed();
    p.crop_center = [
        ((c.x + c.w / 2.0) * sw) as f32,
        ((c.y + c.h / 2.0) * sh) as f32,
    ];
    p.crop_half = [(c.w * sw / 2.0) as f32, (c.h * sh / 2.0) as f32];
    p.out_size = [m.out_size.0 as f32, m.out_size.1 as f32];
    (p.cos_t, p.sin_t) = (cos as f32, sin as f32);
    p.h_inv = std::array::from_fn(|j| f([h[0][j], h[1][j], h[2][j], 0.0]));
    p.orient_inv = [o[0][0], o[1][0], o[0][1], o[1][1]];
    p.o_center = [cx as f32, cy as f32];
    p.c_center = [(sw / 2.0) as f32, (sh / 2.0) as f32];
    (p.r_norm, p.s_auto) = (1.0, 1.0);
    if let Some(l) = &m.lens {
        (p.r_norm, p.s_auto) = (l.r_norm_px as f32, l.s_auto as f32);
        p.dist_s = l.s_dist as f32;
        (p.dist_model, p.dist_coef) = match l.distortion {
            DistortionModel::None => (0, [0.0; 4]),
            DistortionModel::Ptlens { a, b, c } => (1, f([a, b, c, 0.0])),
            DistortionModel::Poly3 { k1 } => (2, f([k1, 0.0, 0.0, 0.0])),
            DistortionModel::Poly5 { k1, k2 } => (3, f([k1, k2, 0.0, 0.0])),
        };
        (p.tca_model, p.tca_r, p.tca_b) = match l.tca {
            TcaModel::None => (0, [0.0; 4], [0.0; 4]),
            TcaModel::Linear { k_r, k_b } => (1, f([k_r, 0.0, 0.0, 0.0]), f([k_b, 0.0, 0.0, 0.0])),
            TcaModel::Poly3 { r, b } => (2, f([r[0], r[1], r[2], 0.0]), f([b[0], b[1], b[2], 0.0])),
        };
    }
    p.filter_mode = u32::from(filter == WarpFilter::Lanczos3);
    p.support = GeomConsts::LANCZOS_MAX_RADIUS_PX;
    p.src_w_h = m.src_size.0 | (m.src_size.1 << 16);
    p
}

fn bench_warp(c: &mut Criterion) {
    let Some((device, queue)) = gpu() else {
        eprintln!("SKIP geometry GPU bench: không có adapter wgpu");
        return;
    };
    let warp = Warp::new(&device);
    for (name, size, filter) in [
        ("gpu/warp_l2_bilinear_tca", L2, WarpFilter::Bilinear),
        (
            "gpu/warp_export_24mp_lanczos3_tca",
            L0,
            WarpFilter::Lanczos3,
        ),
    ] {
        let m = geom_map(size, 1.0);
        let p = params(&m, filter);
        let (ow, oh) = m.out_size;
        let src = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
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
            bytemuck::cast_slice(&vec![[0.5_f32, 0.4, 0.3, 1.0]; (size.0 * size.1) as usize]),
        );
        c.bench_function(name, |b| {
            b.iter(|| {
                let mut enc =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let out = warp
                    .encode(
                        &device,
                        &mut enc,
                        &src,
                        black_box(&p),
                        [0, 0],
                        [0, 0, ow, oh],
                    )
                    .expect("warp encode");
                black_box(&out.texture);
                queue.submit(Some(enc.finish()));
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("poll");
            });
        });
    }
}

/// N02 vignette trên CFA @L0 24 MP (CPU, xem shortcut đầu tệp).
fn bench_vignette(c: &mut Criterion) {
    let (w, h) = (L0.0 as usize, L0.1 as usize);
    let mut cfa = vec![0.5_f32; w * h];
    let p = VignetteParamsGpu {
        center: [(w / 2) as f32, (h / 2) as f32],
        r_norm: lens(L0).r_norm_vig_px as f32,
        v: 1.0,
        k: [-0.5, 0.1, -0.02, 0.0],
        enabled: 1,
        _pad: [0; 3],
    };
    c.bench_function("cpu/n02_vignette_l0_24mp", |b| {
        b.iter(|| apply_vignette_cfa(black_box(&mut cfa), w, h, black_box(&p)));
    });
}

criterion_group!(benches, bench_warp, bench_vignette);
criterion_main!(benches);
