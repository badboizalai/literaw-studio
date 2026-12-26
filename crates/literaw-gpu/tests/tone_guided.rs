//! SPEC-P05 T-P05-12: guided tone on a headless wgpu device.
//! T-P05-28: run with `--features patent-review-filters,literaw-core/patent-review-filters`.
#![cfg(feature = "patent-review-filters")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod demosaic_util;
#[allow(dead_code)]
#[path = "../../literaw-testkit/src/tone_metrics.rs"]
mod tone_metrics;

use demosaic_util::{block_on, read_f16};
use golden_gen::syn_edge::{EdgeKind, syn_edge};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{Mt0, image_stats};
use literaw_core::graph::cache::Roi;
use literaw_core::nodes::color_base::{ColorBaseSource, F16_MAX, color_base_px};
use literaw_core::nodes::tone::guided::{
    apply_guided_tile, build_tone_coef_grid, guided_radius_px,
};
use literaw_core::nodes::tone::{
    GREY, TONE_CONSTS_V1 as K, ToneParamsGpu, ToneResolved, Y_REC2020,
};
use literaw_core::params::{DevelopParams, Exposure, Tone, Wb, WbMode};
use literaw_gpu::nodes::{color_base::ColorBase, tone::GuidedTone};
use std::sync::OnceLock;
use wgpu::util::DeviceExt;

type Gpu = (wgpu::Device, wgpu::Queue);

fn devices() -> &'static [Gpu] {
    static DEVICES: OnceLock<Vec<Gpu>> = OnceLock::new();
    DEVICES.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) =
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            eprintln!("SKIP guided tone GPU tests: no wgpu adapter");
            return Vec::new();
        };
        eprintln!("guided tone adapter: {:?}", adapter.get_info());
        let filter = wgpu::Features::FLOAT32_FILTERABLE;
        [wgpu::Features::empty(), filter]
            .into_iter()
            .filter(|&features| adapter.features().contains(features))
            .map(|required_features| {
                block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    required_features,
                    ..Default::default()
                }))
                .unwrap()
            })
            .collect()
    })
}

fn params(tone: &ToneResolved) -> ToneParamsGpu {
    ToneParamsGpu {
        amps: [tone.a_h, tone.a_s, tone.a_w, tone.a_b],
        w_hs: [K.w_h.0, K.w_h.1, K.w_s.0, K.w_s.1],
        w_wb: [K.w_w.0, K.w_w.1, K.w_b.0, K.w_b.1],
        contrast: [tone.kappa, K.phi.0, K.phi.1, K.gain_clamp_log2],
        luma: [Y_REC2020[0], Y_REC2020[1], Y_REC2020[2], GREY],
        grid: [0.0; 4],
        roi: [0; 4],
    }
}

fn upload((device, queue): &Gpu, w: u32, h: u32, rgb: &[[f32; 3]]) -> wgpu::Texture {
    let rgba: Vec<_> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("guided tone fixture"),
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

fn render(
    (device, queue): &Gpu,
    node: &GuidedTone,
    src: &wgpu::Texture,
    radius: f32,
    p: &ToneParamsGpu,
) -> Vec<f32> {
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let grid = node
        .encode_grid(device, &mut enc, src, p, radius, K.guided_eps)
        .unwrap();
    let out = node
        .encode_tile(device, &mut enc, src, p, Some(&grid))
        .unwrap();
    queue.submit([enc.finish()]);
    read_f16(device, queue, &out)
}

fn reference(rgb: &[[f32; 3]], w: u32, h: u32, radius: f32, tone: &ToneResolved) -> Vec<f32> {
    let rgb = rgb.as_flattened();
    let grid = build_tone_coef_grid(rgb, w as usize, h as usize, radius, &K);
    apply_guided_tile(rgb, Roi { x: 0, y: 0, w, h }, &grid, tone, 0.0, &K, None).unwrap()
}

fn assert_parity(got: &[f32], want: &[f32], max: f64) {
    // read_f16 maps non-finite half bit patterns above the finite half range.
    assert!(got.iter().all(|&v| v.abs() <= F16_MAX));
    assert_eq!(got.len() / 4, want.len() / 3);
    let mt = Mt0::new().unwrap();
    let lab = |rgb: &[f32], stride| -> Vec<_> {
        rgb.chunks_exact(stride)
            .map(|p| mt.mt1([p[0], p[1], p[2]]))
            .collect()
    };
    let stats = image_stats(&lab(got, 4), &lab(want, 3), None);
    eprintln!("guided MT-1: {stats:?}");
    assert!(
        stats.mean <= 0.1 && stats.p95 <= 0.5 && stats.max <= max,
        "{stats:?}"
    );
}

fn chart(w: u32, h: u32) -> Vec<[f32; 3]> {
    (0..w * h)
        .map(|i| {
            let y = i / w;
            let v = (i % w) as f32 / (w - 1) as f32;
            let scale = (v * 10.0 - 7.0).exp2();
            [
                scale * (0.25 + 0.75 * v),
                scale * (0.5 + (y % 7) as f32 / 14.0),
                scale,
            ]
        })
        .collect()
}

const MIX: Tone = Tone {
    highlights: -40,
    shadows: 30,
    whites: -10,
    blacks: 10,
    contrast: -15,
    method: literaw_core::params::ToneMethod::Guided,
};

// TC-INT-PIPE-003: camera WB, exposure, contrast, highlights and shadows.
#[test]
fn wb_exposure_guided_tone_meets_strict_mt1_limit() {
    let Some(gpu @ (device, queue)) = devices().first() else {
        return;
    };
    let (w, h) = (1101, 35);
    let camera = ColorBaseSource {
        model: CameraColorModel::new(
            MatrixSource::LibRawCamXyz,
            DngMatrices::from_libraw([
                [0.6722, -0.0635, -0.0963],
                [-0.4287, 1.2460, 0.2028],
                [-0.0908, 0.2162, 0.5668],
            ]),
        )
        .unwrap(),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: literaw_core::nodes::exposure::BaseEv::default(),
    };
    let p = camera
        .resolve(&DevelopParams {
            wb: Wb {
                mode: WbMode::Custom,
                temp_k: 5200,
                tint: 5,
            },
            exposure: Exposure {
                ev: 0.4,
                ..Exposure::default()
            },
            ..DevelopParams::default()
        })
        .unwrap();
    let rgb = chart(w, h);
    let src = upload(gpu, w, h, &rgb);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let working = ColorBase::new(device)
        .encode(device, &mut enc, &src, &p, None)
        .unwrap();
    queue.submit([enc.finish()]);
    let tone = ToneResolved::from_params(&MIX, &K);
    let radius = guided_radius_px(w, 0, &K);
    let cpu_rgb: Vec<_> = rgb.iter().map(|&c| color_base_px(c, &p)).collect();
    let want = reference(&cpu_rgb, w, h, radius, &tone);
    let got = render(
        gpu,
        &GuidedTone::new(device),
        &working,
        radius,
        &params(&tone),
    );
    assert_parity(&got, &want, 0.5);
}

// TC-INT-TONE-004: both bilinear paths, with the strict (unscaled) MT-1 limits.
// TC-INT-PIPE-009: a tile with nonzero, odd origin reuses the full-image grid.
// TC-INT-PIPE-019: finite stress output; neutral tone reuses the input texture.
#[test]
fn guided_parity_with_and_without_float32_filtering() {
    let (w, h) = (1101, 35);
    let mut rgb = chart(w, h);
    rgb[..4].copy_from_slice(&[
        [-0.001, 0.0, 0.0],
        [65536.0; 3],
        [f32::NAN, 0.1, f32::INFINITY],
        [0.0; 3],
    ]);
    let tone = ToneResolved::from_params(&MIX, &K);
    let p = params(&tone);
    let radius = guided_radius_px(w, 0, &K);
    let want = reference(&rgb, w, h, radius, &tone);
    for gpu @ (device, queue) in devices() {
        let node = GuidedTone::new(device);
        let src = upload(gpu, w, h, &rgb);
        let got = render(gpu, &node, &src, radius, &p);
        eprintln!(
            "FLOAT32_FILTERABLE={}",
            device
                .features()
                .contains(wgpu::Features::FLOAT32_FILTERABLE)
        );
        assert_parity(&got, &want, 1.0);

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let identity = params(&ToneResolved::from_params(&Tone::default(), &K));
        assert_eq!(
            node.encode_tile(device, &mut enc, &src, &identity, None)
                .unwrap(),
            src
        );
        let grid = node
            .encode_grid(device, &mut enc, &src, &p, radius, K.guided_eps)
            .unwrap();
        let (left, top, tile_w, tile_h) = (257, 3, 33, 19);
        let tile: Vec<_> = (top..top + tile_h)
            .flat_map(|row| {
                let start = (row * w + left) as usize;
                rgb[start..start + tile_w as usize].iter().copied()
            })
            .collect();
        let src_tile = upload(gpu, tile_w, tile_h, &tile);
        let p = ToneParamsGpu {
            roi: [left, top, w, h],
            ..p
        };
        let dst_tile = node
            .encode_tile(device, &mut enc, &src_tile, &p, Some(&grid))
            .unwrap();
        queue.submit([enc.finish()]);
        let tile_out = read_f16(device, queue, &dst_tile);
        for (row, actual) in (top..top + tile_h).zip(tile_out.chunks_exact(tile_w as usize * 4)) {
            let start = (row * w + left) as usize * 4;
            assert_eq!(actual, &got[start..start + actual.len()]);
        }
    }
}

// TC-GOLD-TONE-003: R22 on all three SYN-EDGE shapes at their manifest dimensions.
#[test]
fn guided_syn_edge_meets_halo_limit_at_l0_and_l2() {
    let Some(gpu @ (device, _)) = devices().first() else {
        return;
    };
    let mt = Mt0::new().unwrap();
    let node = GuidedTone::new(device);
    let tone = ToneResolved::from_params(
        &Tone {
            highlights: -100,
            shadows: 100,
            ..Tone::default()
        },
        &K,
    );
    let mut worst = 0.0_f64;
    // All three channels stay identical. Cache MT-1 by the half-precision output value.
    let mut lightness = std::collections::HashMap::new();
    for level in [2, 0] {
        let (w, h) = (6000 >> level, 4000 >> level);
        for kind in [EdgeKind::Vertical, EdgeKind::Circle, EdgeKind::Diagonal30] {
            let edge = syn_edge(kind, w as usize, h as usize, 0.1, 1);
            let src = upload(gpu, w, h, &edge.rgb);
            let radius = guided_radius_px(6000, level, &K);
            let out = render(gpu, &node, &src, radius, &params(&tone));
            let profile: Vec<_> = out
                .chunks_exact(4)
                .map(|p| {
                    *lightness
                        .entry(p[0].to_bits())
                        .or_insert_with(|| mt.mt1([p[0], p[1], p[2]])[0] as f32)
                })
                .collect();
            let halo = tone_metrics::halo(&profile, edge.width, edge.height, |x, y| {
                edge.distance(x, y)
            });
            eprintln!("guided GPU {kind:?} L{level}: {halo:.6} ΔL*");
            worst = worst.max(halo);
        }
    }
    assert!(worst <= 3.0, "TC-GOLD-TONE-003: max halo {worst:.6} ΔL*");
}

#[test]
fn guided_shaders_validate_in_naga() {
    for src in [
        concat!(
            include_str!("../shaders/tone/common.wgsl"),
            include_str!("../shaders/tone/luma.wgsl")
        ),
        include_str!("../shaders/common/box_h.wgsl"),
        include_str!("../shaders/common/box_v.wgsl"),
        include_str!("../shaders/tone/guided_coef.wgsl"),
        concat!(
            include_str!("../shaders/tone/common.wgsl"),
            include_str!("../shaders/tone/tone_apply.wgsl")
        ),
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
