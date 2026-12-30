//! SPEC-P05 T-P05-32: N10 on a headless wgpu device against the CPU reference.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::default_trait_access, // the token type lives in a crate this one does not depend on
    clippy::expect_used,
    clippy::unwrap_used
)]

mod demosaic_util;
mod presence_util;
#[allow(dead_code)]
#[path = "../../literaw-testkit/src/tone_metrics.rs"]
mod tone_metrics;

use std::f64::consts::TAU;
use std::sync::Arc;

use demosaic_util::{gpu, read_f16};
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::graph::cache::{CacheEntry, CachePayload, Quality, Roi};
use literaw_core::graph::exec_cpu::{NodeExec, NodeInput};
use literaw_core::graph::registry::NodeId;
use literaw_core::nodes::color_base::F16_MAX;
use literaw_core::nodes::presence::dehaze::prepare_dehaze;
#[cfg(feature = "patent-review-filters")]
use literaw_core::nodes::presence::dehaze::{patch_radius_px, refine_radius_px};
use literaw_core::nodes::presence::{
    HazeStats, PRESENCE_CONSTS_V1 as K, PresenceNode, PresenceResolved,
};
use literaw_core::nodes::tone::{GREY, log_lum};
use literaw_core::params::{DevelopParams, Presence};
use literaw_gpu::nodes::presence::{CoefGrid, HALO_PX, PresenceError, PresenceGpu};
use presence_util::params;
use wgpu::util::DeviceExt;

type Gpu = (wgpu::Device, wgpu::Queue);

const LONG_EDGE_L0: u32 = 6000;
const W: u32 = 480;
const H: u32 = 320;

fn long_edge(level: u8) -> f32 {
    (LONG_EDGE_L0 >> level) as f32
}

const fn settings(texture: i16, clarity: i16, dehaze: i16) -> Presence {
    Presence {
        texture,
        clarity,
        dehaze,
        skin_protect: true,
    }
}

const fn cases() -> [Presence; 13] {
    [
        settings(50, 0, 0),
        settings(100, 0, 0),
        settings(-50, 0, 0),
        settings(-100, 0, 0),
        settings(0, 50, 0),
        settings(0, 100, 0),
        settings(0, -50, 0),
        settings(0, -100, 0),
        settings(0, 0, 50),
        settings(0, 0, 100),
        settings(0, 0, -50),
        settings(60, 70, 80),
        settings(-60, -70, -80),
    ]
}

/// Hazy scene: colour patches (one is skin), fine texture, a strong edge, and a luminance ramp.
fn scene() -> Vec<[f32; 3]> {
    scene_at(W, H)
}

fn scene_at(width: u32, height: u32) -> Vec<[f32; 3]> {
    let work = OklabWork::new().unwrap();
    let skin = work
        .work_from_lch([0.57, 0.08, 58.0_f64.to_radians()])
        .map(|v| v as f32);
    let palette = [skin, [0.6, 0.02, 0.2], [0.1, 0.4, 0.05], [0.05, 0.2, 0.6]];
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let u = f64::from(x) / f64::from(width);
            let v = f64::from(y) / f64::from(height);
            let color = palette[((x / 60 + y / 80 * 3) % 4) as usize];
            let detail = 0.12 * (TAU * f64::from(x) / 6.0).sin() * (TAU * f64::from(y) / 9.0).cos();
            let edge = if x > width / 2 { 2.0 } else { -2.0 };
            let ev = (detail + edge + 3.0 * (u - 0.5)) as f32;
            let t = (0.3 + 0.7 * v) as f32;
            color.map(|c| c * ev.exp2() * t + 0.8 * (1.0 - t))
        })
        .collect()
}

fn with_stress(mut rgb: Vec<[f32; 3]>) -> Vec<[f32; 3]> {
    rgb[..5].copy_from_slice(&[
        [-0.001, 0.0, 0.0],
        [65_536.0; 3],
        [f32::NAN, 0.1, f32::INFINITY],
        [0.0; 3],
        [f32::NEG_INFINITY, -4.0, 0.5],
    ]);
    rgb
}

fn upload((device, queue): &Gpu, w: u32, h: u32, rgb: &[[f32; 3]]) -> wgpu::Texture {
    let rgba: Vec<_> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("presence fixture"),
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
        bytemuck::cast_slice(&rgba),
    )
}

/// `S`, `A` from the CPU reference, as the caller of N10 supplies them (plan §12).
fn haze_stats(rgb: &[[f32; 3]], w: u32, level: u8) -> HazeStats {
    let (w, h) = (w as usize, rgb.len() / w as usize);
    let edge = f64::from(long_edge(level));
    prepare_dehaze(rgb.as_flattened(), w, h, edge, level, &K).stats
}

/// The full-image grids that `presence` needs: `[dehaze, clarity]`.
fn grids(
    device: &wgpu::Device,
    enc: &mut wgpu::CommandEncoder,
    node: &PresenceGpu,
    src: &wgpu::Texture,
    p: &literaw_core::nodes::presence::PresenceParamsGpu,
    level: u8,
) -> [Option<CoefGrid>; 2] {
    let edge = f64::from(long_edge(level));
    let haze = (p.k[2] > 0.0).then(|| {
        #[cfg(feature = "patent-review-filters")]
        let result = node.encode_haze_grid(
            device,
            enc,
            src,
            p,
            patch_radius_px(edge, &K) as u32,
            refine_radius_px(edge, &K),
            K.haze_eps,
        );
        #[cfg(not(feature = "patent-review-filters"))]
        let result = node.encode_veil_grid(device, enc, src, p, edge, level);
        result.unwrap()
    });
    let clarity = (p.k[1] != 0.0).then(|| {
        let radius = f64::from(K.clar_r_rel) * edge;
        node.encode_clarity_grid(device, enc, src, p, haze.as_ref(), radius, K.clar_eps)
            .unwrap()
    });
    [haze, clarity]
}

fn render(
    gpu @ (device, queue): &Gpu,
    node: &PresenceGpu,
    w: u32,
    rgb: &[[f32; 3]],
    presence: &Presence,
    level: u8,
) -> Vec<f32> {
    let src = upload(gpu, w, rgb.len() as u32 / w, rgb);
    let resolved = PresenceResolved::from_params(presence, &K);
    let p = params(&resolved, &haze_stats(rgb, w, level), long_edge(level));
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let [haze, clarity] = grids(device, &mut enc, node, &src, &p, level);
    let out = node
        .encode_tile(device, &mut enc, &src, &p, haze.as_ref(), clarity.as_ref())
        .unwrap();
    queue.submit([enc.finish()]);
    read_f16(device, queue, &out)
}

fn reference(rgb: &[[f32; 3]], w: u32, presence: &Presence, level: u8) -> Vec<f32> {
    let src: Arc<[f32]> = Arc::from(rgb.as_flattened());
    let entry = Arc::new(CacheEntry::new(
        CachePayload::Cpu(Arc::clone(&src)),
        size_of_val(src.as_ref()) as u64,
        NodeId("N09"),
        level,
        String::new(),
    ));
    let develop = DevelopParams {
        presence: presence.clone(),
        ..DevelopParams::default()
    };
    let frame = PresenceNode::new(LONG_EDGE_L0)
        .run_cpu(
            &develop,
            NodeInput {
                inputs: &[entry],
                roi: Roi {
                    x: 0,
                    y: 0,
                    w,
                    h: rgb.len() as u32 / w,
                },
                level,
                quality: Quality::Settled,
                cancel: &Default::default(),
            },
        )
        .unwrap_or_else(|err| panic!("N10 CPU: {err}"));
    let CachePayload::Cpu(out) = frame.payload else {
        panic!("expected CPU output");
    };
    out.to_vec()
}

/// Mean SSIM on L*/100: 8×8 windows, step 4, as in the detail parity tests.
fn ssim(a: &[[f64; 3]], b: &[[f64; 3]], w: usize) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let h = a.len() / w;
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in (0..=h - 8).step_by(4) {
        for x0 in (0..=w - 8).step_by(4) {
            let px = |img: &[[f64; 3]], i: usize| img[(y0 + i / 8) * w + x0 + i % 8][0] / 100.0;
            let mean = |img| (0..64).map(|i| px(img, i)).sum::<f64>() / 64.0;
            let (ma, mb) = (mean(a), mean(b));
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for i in 0..64 {
                let (da, db) = (px(a, i) - ma, px(b, i) - mb);
                va += da * da / 63.0;
                vb += db * db / 63.0;
                cov += da * db / 63.0;
            }
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

// TC-INT-PIPE-005 and TC-INT-TONE-004: SSIM ≥ 0.995 and the unscaled MT-1 limits.
// L0 builds the veil at a coarser level and the clarity grid over the full frame.
#[test]
fn matches_cpu_reference_l0() {
    assert_parity(0);
}

// The same at L2, where σ₁ is clamped to 0.5 px.
#[test]
fn matches_cpu_reference_l2() {
    assert_parity(2);
}

fn assert_parity(level: u8) {
    let Some(gpu) = gpu() else {
        eprintln!("SKIP N10 GPU: no wgpu adapter");
        return;
    };
    let node = PresenceGpu::new(&gpu.0);
    let mt = Mt0::new().unwrap();
    let lab = |rgb: &[f32], stride: usize| -> Vec<[f64; 3]> {
        rgb.chunks_exact(stride)
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect()
    };
    let rgb = scene();
    for presence in cases() {
        let got = lab(&render(&gpu, &node, W, &rgb, &presence, level), 4);
        let want = lab(&reference(&rgb, W, &presence, level), 3);
        let stats = image_stats(&got, &want, None);
        let similarity = ssim(&got, &want, W as usize);
        let sliders = (presence.texture, presence.clarity, presence.dehaze);
        eprintln!("N10 L{level} {sliders:?}: SSIM {similarity:.6}, {stats:?}");
        assert!(similarity >= 0.995, "L{level} {sliders:?}: {similarity}");
        assert!(
            stats.mean <= 0.1 && stats.p95 <= 0.5 && stats.max <= 1.0,
            "L{level} {sliders:?}: {stats:?}"
        );
    }
}

// TC-INT-PIPE-019: finite output on stress input. REQ-P05-21: neutral returns the input texture.
#[test]
fn stress_is_finite_and_neutral_is_identity() {
    let Some(gpu @ (device, _)) = &gpu() else {
        return;
    };
    let node = PresenceGpu::new(device);
    let rgb = with_stress(scene());
    for presence in cases() {
        // read_f16 maps non-finite half values above the finite half range.
        let out = render(gpu, &node, W, &rgb, &presence, 2);
        assert!(out.iter().all(|v| v.abs() <= F16_MAX), "{presence:?}");
    }

    let src = upload(gpu, W, H, &rgb);
    let neutral = PresenceResolved::from_params(&Presence::default(), &K);
    let p = params(&neutral, &haze_stats(&rgb, W, 2), long_edge(2));
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let out = node.encode_tile(device, &mut enc, &src, &p, None, None);
    assert_eq!(out.unwrap(), src);
}

// REQ-P05-14, TC-INT-PIPE-009: the core of a tile with a 32 px halo equals the full frame.
#[test]
fn tile_matches_full_frame() {
    const TILE: u32 = 512;
    let Some(gpu @ (device, queue)) = &gpu() else {
        return;
    };
    let node = PresenceGpu::new(device);
    let (w, h) = (1089, 577);
    let rgb = scene_at(w, h);
    // The right-hand halo reaches the image boundary, and the veil has partial cells.
    let (left, top) = (w - TILE - 24, 32);
    let (x0, y0) = (left - HALO_PX, top - HALO_PX);
    let (tile_w, tile_h) = (w - x0, TILE + 2 * HALO_PX);
    let tile: Vec<_> = (y0..y0 + tile_h)
        .flat_map(|y| {
            let start = (y * w + x0) as usize;
            rgb[start..start + tile_w as usize].iter().copied()
        })
        .collect();
    let (src, src_tile) = (upload(gpu, w, h, &rgb), upload(gpu, tile_w, tile_h, &tile));
    for presence in [settings(100, 0, 0), settings(60, 70, 80)] {
        let resolved = PresenceResolved::from_params(&presence, &K);
        let p = params(&resolved, &haze_stats(&rgb, W, 0), long_edge(0));
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [haze, clarity] = grids(device, &mut enc, &node, &src, &p, 0);
        let mut encode = |src: &wgpu::Texture, roi| {
            let p = literaw_core::nodes::presence::PresenceParamsGpu { roi, ..p };
            node.encode_tile(device, &mut enc, src, &p, haze.as_ref(), clarity.as_ref())
                .unwrap()
        };
        let full = encode(&src, [0, 0, w, h]);
        let part = encode(&src_tile, [x0, y0, w, h]);
        queue.submit([enc.finish()]);
        let (full, part) = (
            read_f16(device, queue, &full),
            read_f16(device, queue, &part),
        );
        for y in 0..TILE {
            let row = |stride: u32, x: u32, y: u32| {
                let start = ((y * stride + x) * 4) as usize;
                start..start + (TILE * 4) as usize
            };
            assert_eq!(
                part[row(tile_w, HALO_PX, HALO_PX + y)],
                full[row(w, left, top + y)],
                "{presence:?} row {y}"
            );
        }
    }
}

/// Three frequencies in the `DoG` passband, as in the CPU test of TC-GOLD-TONE-004.
fn band_noise(base: [f32; 3]) -> Vec<[f32; 3]> {
    (0..64_u32)
        .flat_map(|y| (0..512_u32).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (x, phase) = (f64::from(x), 0.37 * f64::from(y));
            let ev = 0.015
                * ((TAU * x / 5.0 + phase).sin()
                    + (TAU * x / 6.0 - phase).cos()
                    + (TAU * x / 7.0 + 2.0 * phase).sin());
            base.map(|v| v * (ev as f32).exp2())
        })
        .collect()
}

fn energy(rgb: &[f32], stride: usize) -> f64 {
    let ell: Vec<_> = rgb
        .chunks_exact(stride)
        .map(|p| log_lum([p[0], p[1], p[2]]))
        .collect();
    let mask: Vec<_> = (0..64)
        .flat_map(|y| (0..512).map(move |x| (12..500).contains(&x) && (6..58).contains(&y)))
        .collect();
    tone_metrics::texture_energy(&ell, 512, 64, 0.5, 2.0, &mask)
}

// TC-GOLD-TONE-004 (GPU): −100 smooths; skin protection halves positive gains only.
#[test]
fn texture_energy_and_skin_protection() {
    let Some(gpu) = gpu() else {
        return;
    };
    let node = PresenceGpu::new(&gpu.0);
    let grey = band_noise([GREY; 3]);
    let smooth = render(&gpu, &node, 512, &grey, &settings(-100, 0, 0), 2);
    let ratio = energy(&smooth, 4) / energy(grey.as_flattened(), 3);
    eprintln!("GPU texture −100 remaining band energy: {ratio:.4}");
    assert!(ratio <= 0.20);

    let skin = OklabWork::new()
        .unwrap()
        .work_from_lch([0.57, 0.08, 58.0_f64.to_radians()])
        .map(|v| v as f32);
    let src = band_noise(skin);
    let base = energy(src.as_flattened(), 3);
    for (texture, clarity) in [(100, 0), (0, 100)] {
        let run = |sign: i16, skin_protect| {
            let presence = Presence {
                skin_protect,
                ..settings(sign * texture, sign * clarity, 0)
            };
            render(&gpu, &node, 512, &src, &presence, 2)
        };
        let off = energy(&run(1, false), 4) - base;
        let on = energy(&run(1, true), 4) - base;
        eprintln!(
            "GPU texture {texture}, clarity {clarity}: skin energy ratio {:.4}",
            on / off
        );
        assert!(off > 0.0 && on > 0.0 && on / off <= 0.55);
        assert_eq!(run(-1, false), run(-1, true));
    }
}

#[test]
fn rejects_invalid_requests() {
    let Some(gpu @ (device, _)) = &gpu() else {
        return;
    };
    let node = PresenceGpu::new(device);
    let src = upload(gpu, 8, 8, &[[GREY; 3]; 64]);
    let stats = HazeStats {
        norm_s: 1.0,
        atmos: [1.0; 3],
    };
    let make = |presence| params(&PresenceResolved::from_params(&presence, &K), &stats, 8.0);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for presence in [settings(0, 10, 0), settings(0, 0, 10)] {
        assert!(matches!(
            node.encode_tile(device, &mut enc, &src, &make(presence), None, None),
            Err(PresenceError::MissingGrid)
        ));
    }
    let mut bad_sigma = make(settings(10, 0, 0));
    bad_sigma.tex[0] = 0.0;
    let mut bad_norm = make(settings(0, 0, -10));
    bad_norm.haze[0] = 0.0;
    for p in [bad_sigma, bad_norm] {
        assert!(matches!(
            node.encode_tile(device, &mut enc, &src, &p, None, None),
            Err(PresenceError::Parameters)
        ));
    }
    assert!(matches!(
        node.encode_tile(device, &mut enc, &src, &0_u32, None, None),
        Err(PresenceError::Uniform)
    ));
}

// TC-UNIT-TONE-005: validate the composed shaders for both grid variants.
#[test]
fn shaders_validate_in_naga() {
    let apply = concat!(
        include_str!("../shaders/color/common.wgsl"),
        include_str!("../shaders/color/oklab.wgsl"),
        include_str!("../shaders/presence/common.wgsl"),
        include_str!("../shaders/presence/light.wgsl"),
        include_str!("../shaders/presence/presence_apply.wgsl"),
    );
    let default = [apply, include_str!("../shaders/presence/grid_slice.wgsl")].concat();
    let guided = [apply, include_str!("../shaders/presence/guided_slice.wgsl")].concat();
    for src in [
        include_str!("../shaders/common/min_h.wgsl"),
        include_str!("../shaders/common/min_v.wgsl"),
        include_str!("../shaders/presence/gauss_h.wgsl"),
        include_str!("../shaders/presence/gauss_v.wgsl"),
        include_str!("../shaders/presence/moments.wgsl"),
        include_str!("../shaders/presence/haze_coef.wgsl"),
        concat!(
            include_str!("../shaders/presence/common.wgsl"),
            include_str!("../shaders/presence/light.wgsl"),
            include_str!("../shaders/presence/haze.wgsl"),
        ),
        concat!(
            include_str!("../shaders/presence/common.wgsl"),
            include_str!("../shaders/presence/light.wgsl"),
            include_str!("../shaders/presence/veil_grid.wgsl"),
        ),
        concat!(
            include_str!("../shaders/presence/common.wgsl"),
            include_str!("../shaders/presence/clarity_splat.wgsl"),
            include_str!("../shaders/tone/bilateral_splat.wgsl"),
        ),
        include_str!("../shaders/tone/bilateral_blur.wgsl"),
        &default,
        &guided,
    ] {
        let shader = naga::front::wgsl::parse_str(src).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&shader)
        .unwrap();
    }
}
