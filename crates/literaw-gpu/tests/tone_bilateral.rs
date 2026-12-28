//! SPEC-P05 T-P05-30: default bilateral-grid tone on a headless wgpu device, against the CPU node.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::default_trait_access,
    clippy::expect_used,
    clippy::many_single_char_names,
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
use literaw_core::graph::{CacheEntry, CachePayload, NodeExec, NodeId, NodeInput, Quality, Roi};
use literaw_core::nodes::color_base::{ColorBaseSource, F16_MAX, color_base_px};
use literaw_core::nodes::tone::{
    GREY, TONE_CONSTS_V1 as K, ToneNode, ToneParamsGpu, ToneResolved, Y_REC2020,
};
use literaw_core::params::{DevelopParams, Exposure, Tone, Wb, WbMode};
use literaw_gpu::nodes::color_base::ColorBase;
use literaw_gpu::nodes::tone_bilateral::{BilateralTone, BilateralToneError};
use std::sync::{Arc, OnceLock};
use wgpu::util::DeviceExt;

type Gpu = (wgpu::Device, wgpu::Queue);

struct Devices {
    /// Without and, if the adapter has it, with `FLOAT32_FILTERABLE`.
    parity: Vec<Gpu>,
    /// Used by the budget tests only, so other tests do not disturb the allocation counter.
    budget: Gpu,
    adapter: wgpu::AdapterInfo,
}

fn devices() -> Option<&'static Devices> {
    static DEVICES: OnceLock<Option<Devices>> = OnceLock::new();
    DEVICES
        .get_or_init(|| {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let Ok(adapter) =
                block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            else {
                eprintln!("SKIP bilateral tone GPU tests: no wgpu adapter");
                return None;
            };
            eprintln!("bilateral tone adapter: {:?}", adapter.get_info());
            let filter = adapter.features() & wgpu::Features::FLOAT32_FILTERABLE;
            let device = |required_features| {
                block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                    required_features,
                    ..Default::default()
                }))
                .unwrap()
            };
            let mut parity = vec![device(wgpu::Features::empty())];
            if !filter.is_empty() {
                parity.push(device(filter));
            }
            Some(Devices {
                parity,
                budget: device(filter),
                adapter: adapter.get_info(),
            })
        })
        .as_ref()
}

fn params(tone: &Tone) -> ToneParamsGpu {
    let tone = ToneResolved::from_params(tone, &K);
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
            label: Some("bilateral tone fixture"),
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

fn encode(
    (device, queue): &Gpu,
    node: &BilateralTone,
    src: &wgpu::Texture,
    p: &ToneParamsGpu,
) -> wgpu::Texture {
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let grid = node
        .encode_grid(device, &mut enc, src, p, K.guided_r_rel)
        .unwrap();
    let out = node
        .encode_tile(device, &mut enc, src, p, Some(&grid))
        .unwrap();
    queue.submit([enc.finish()]);
    out
}

fn render(gpu: &Gpu, node: &BilateralTone, src: &wgpu::Texture, p: &ToneParamsGpu) -> Vec<f32> {
    read_f16(&gpu.0, &gpu.1, &encode(gpu, node, src, p))
}

/// The real CPU N08 node on a full frame.
fn reference(rgb: &[[f32; 3]], w: u32, h: u32, tone: &Tone) -> Arc<[f32]> {
    let input = Arc::new(CacheEntry::new(
        CachePayload::Cpu(Arc::from(rgb.as_flattened())),
        0,
        NodeId("N07"),
        0,
        String::new(),
    ));
    let out = ToneNode::new()
        .run_cpu(
            &DevelopParams {
                tone: tone.clone(),
                ..DevelopParams::default()
            },
            NodeInput {
                inputs: &[input],
                roi: Roi { x: 0, y: 0, w, h },
                level: 0,
                quality: Quality::Settled,
                cancel: &Default::default(),
            },
        )
        .unwrap();
    let CachePayload::Cpu(rgb) = out.payload else {
        panic!("expected CPU RGB output");
    };
    rgb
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
    eprintln!("bilateral MT-1: {stats:?}");
    assert!(
        stats.mean <= 0.1 && stats.p95 <= 0.5 && stats.max <= max,
        "{stats:?}"
    );
}

/// Coloured luminance ramp with hard steps and fine texture, so grid cells hold mixed content.
fn chart(w: u32, h: u32) -> Vec<[f32; 3]> {
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let v = x as f32 / (w - 1) as f32;
            let block = if (x / 37 + y / 29) % 2 == 0 { 2.5 } else { 0.0 };
            let scale = (v * 10.0 - 7.0 + block + 0.3 * (x as f32 * 0.7).sin()).exp2();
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
    method: literaw_core::params::ToneMethod::Auto,
};

const EDGE: Tone = Tone {
    highlights: -100,
    shadows: 100,
    whites: 0,
    blacks: 0,
    contrast: 0,
    method: literaw_core::params::ToneMethod::Auto,
};

// TC-INT-PIPE-003: camera WB, exposure, contrast, highlights and shadows.
#[test]
fn wb_exposure_bilateral_tone_meets_strict_mt1_limit() {
    let Some(gpu @ (device, queue)) = devices().and_then(|d| d.parity.first()) else {
        return;
    };
    let (w, h) = (1101, 135);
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
    let cpu_rgb: Vec<_> = rgb.iter().map(|&c| color_base_px(c, &p)).collect();
    let want = reference(&cpu_rgb, w, h, &MIX);
    let got = render(gpu, &BilateralTone::new(device), &working, &params(&MIX));
    assert_parity(&got, &want, 0.5);
}

// TC-INT-TONE-004: both slice paths, with the strict (unscaled) MT-1 limits.
// TC-INT-PIPE-009: a tile with nonzero, odd origin reuses the full-image grid.
// TC-INT-PIPE-019: finite stress output; neutral tone reuses the input texture.
#[test]
fn bilateral_parity_with_and_without_float32_filtering() {
    let (w, h) = (1101, 135);
    let mut rgb = chart(w, h);
    rgb[..4].copy_from_slice(&[
        [-0.001, 0.0, 0.0],
        [65536.0; 3],
        [f32::NAN, 0.1, f32::INFINITY],
        [0.0; 3],
    ]);
    let pointwise = Tone {
        highlights: 0,
        shadows: 0,
        ..MIX
    };
    let want = [MIX, EDGE].map(|tone| (tone.clone(), reference(&rgb, w, h, &tone)));
    let want_pointwise = reference(&rgb, w, h, &pointwise);
    for gpu @ (device, queue) in devices().map_or(&[][..], |d| &d.parity) {
        let node = BilateralTone::new(device);
        let src = upload(gpu, w, h, &rgb);
        eprintln!(
            "FLOAT32_FILTERABLE={}",
            device
                .features()
                .contains(wgpu::Features::FLOAT32_FILTERABLE)
        );
        for (tone, want) in &want {
            assert_parity(&render(gpu, &node, &src, &params(tone)), want, 1.0);
        }

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let identity = params(&Tone::default());
        assert_eq!(
            node.encode_tile(device, &mut enc, &src, &identity, None)
                .unwrap(),
            src
        );
        assert!(matches!(
            node.encode_tile(device, &mut enc, &src, &params(&MIX), None),
            Err(BilateralToneError::MissingGrid)
        ));
        let no_grid = node
            .encode_tile(device, &mut enc, &src, &params(&pointwise), None)
            .unwrap();

        let grid = node
            .encode_grid(device, &mut enc, &src, &params(&MIX), K.guided_r_rel)
            .unwrap();
        let (left, top, tile_w, tile_h) = (257, 53, 133, 82);
        let tile: Vec<_> = (top..top + tile_h)
            .flat_map(|row| {
                let start = (row * w + left) as usize;
                rgb[start..start + tile_w as usize].iter().copied()
            })
            .collect();
        let src_tile = upload(gpu, tile_w, tile_h, &tile);
        let at = |x, y| ToneParamsGpu {
            roi: [x, y, w, h],
            ..params(&MIX)
        };
        assert!(matches!(
            node.encode_tile(device, &mut enc, &src_tile, &at(left, top + 1), Some(&grid)),
            Err(BilateralToneError::TileBounds)
        ));
        let dst_tile = node
            .encode_tile(device, &mut enc, &src_tile, &at(left, top), Some(&grid))
            .unwrap();
        queue.submit([enc.finish()]);
        assert_parity(&read_f16(device, queue, &no_grid), &want_pointwise, 1.0);
        let full = render(gpu, &node, &src, &params(&MIX));
        let tile_out = read_f16(device, queue, &dst_tile);
        for (row, actual) in (top..top + tile_h).zip(tile_out.chunks_exact(tile_w as usize * 4)) {
            let start = (row * w + left) as usize * 4;
            assert_eq!(actual, &full[start..start + actual.len()]);
        }
    }
}

// TC-GOLD-TONE-003: all three SYN-EDGE shapes at their manifest dimensions.
#[test]
fn bilateral_syn_edge_meets_halo_limit_at_l0_and_l2() {
    // The filtered path when there is one: it has the coarser interpolation weights.
    let Some(gpu @ (device, _)) = devices().and_then(|d| d.parity.last()) else {
        return;
    };
    let mt = Mt0::new().unwrap();
    let node = BilateralTone::new(device);
    let mut worst = 0.0_f64;
    // All three channels stay identical. Cache MT-1 by the half-precision output value.
    let mut lightness = std::collections::HashMap::new();
    for level in [2, 0] {
        let (w, h) = (6000 >> level, 4000 >> level);
        for kind in [EdgeKind::Vertical, EdgeKind::Circle, EdgeKind::Diagonal30] {
            let edge = syn_edge(kind, w as usize, h as usize, 0.1, 1);
            let src = upload(gpu, w, h, &edge.rgb);
            let out = render(gpu, &node, &src, &params(&EDGE));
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
            eprintln!("bilateral GPU {kind:?} L{level}: {halo:.6} ΔL*");
            worst = worst.max(halo);
        }
    }
    assert!(worst <= 3.0, "TC-GOLD-TONE-003: max halo {worst:.6} ΔL*");
}

// TC-PERF-TONE-001: everything N08 allocates at L2 of a 24 MP image, output included.
#[test]
fn l2_vram_stays_within_24_mb() {
    let Some(Devices { budget: gpu, .. }) = devices() else {
        return;
    };
    let (device, queue) = gpu;
    let allocated = || {
        device
            .generate_allocator_report()
            .map(|report| report.allocations.iter().map(|a| a.size).sum::<u64>())
    };
    let (w, h) = (1500, 1000);
    let node = BilateralTone::new(device);
    let src = upload(gpu, w, h, &chart(w, h));
    queue.submit([]);
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let Some(before) = allocated() else {
        eprintln!("SKIP N08 VRAM: this backend has no allocator report");
        return;
    };
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let p = params(&EDGE);
    let grid = node
        .encode_grid(device, &mut enc, &src, &p, K.guided_r_rel)
        .unwrap();
    let out = node
        .encode_tile(device, &mut enc, &src, &p, Some(&grid))
        .unwrap();
    // The encoder still holds the scratch grid here, so this is the peak.
    let used = allocated().unwrap() - before;
    queue.submit([enc.finish()]);
    drop(out);
    eprintln!("N08 @L2 allocations: {used} bytes");
    // At least the RGBA16F output must show up, or the counter is not measuring.
    assert!(used >= u64::from(w * h) * 8, "{used}");
    assert!(used <= 24_000_000, "{used} bytes");
}

// TC-PERF-TONE-001: wall time of grid + apply, an upper bound of the GPU time. Needs a real GPU
// of the tier in `LITERAW_BENCH_TIER` (A, B or C; default B):
// `cargo test --release -p literaw-gpu --test tone_bilateral -- --ignored --nocapture`
#[test]
#[ignore = "timing gate for a physical GPU in release mode"]
fn grid_and_apply_meet_time_budget() {
    let Some(Devices {
        budget: gpu,
        adapter,
        ..
    }) = devices()
    else {
        return;
    };
    let tier = match std::env::var("LITERAW_BENCH_TIER").as_deref() {
        Ok("A") => 0,
        Ok("C") => 2,
        _ => 1,
    };
    let node = BilateralTone::new(&gpu.0);
    for (level, budgets) in [(2, [1.5, 4.0, 12.0]), (0, [10.0, 30.0, 120.0])] {
        let (w, h) = (6000 >> level, 4000 >> level);
        let src = upload(gpu, w, h, &chart(w, h));
        let mut ms: Vec<f64> = (0..35)
            .map(|_| {
                let start = std::time::Instant::now();
                let _out = encode(gpu, &node, &src, &params(&EDGE));
                gpu.0.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                start.elapsed().as_secs_f64() * 1e3
            })
            .skip(5)
            .collect();
        ms.sort_by(f64::total_cmp);
        let (p95, budget) = (ms[28], budgets[tier]);
        eprintln!("N08 @L{level}: p95 {p95:.3} ms, budget {budget} ms");
        // A software adapter only checks that the harness runs.
        assert!(
            adapter.device_type == wgpu::DeviceType::Cpu || p95 <= budget,
            "@L{level}: {p95:.3} ms > {budget} ms"
        );
    }
}

#[test]
fn bilateral_shaders_validate_in_naga() {
    for src in [
        concat!(
            include_str!("../shaders/tone/common.wgsl"),
            include_str!("../shaders/tone/bilateral_splat.wgsl")
        ),
        include_str!("../shaders/tone/bilateral_blur.wgsl"),
        concat!(
            include_str!("../shaders/tone/common.wgsl"),
            include_str!("../shaders/tone/tone_bilateral_apply.wgsl")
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
