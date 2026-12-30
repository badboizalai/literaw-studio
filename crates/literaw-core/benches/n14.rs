//! SPEC-M01 §5 CPU reference and pointwise WGSL timings. The adapter is reported by
//! the GPU harness. Desktop presentation requires the native app flow.
#![allow(clippy::cast_precision_loss, clippy::expect_used)] // benchmark fixtures

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;
use std::sync::OnceLock;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use literaw_color::oklab::OklabWork;
use literaw_core::graph::{CacheBudget, MemoryNodeCache, Quality};
use literaw_core::mask::analytic::eval_analytic;
use literaw_core::mask::cache::MaskCache;
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::feather::{FeatherPlan, blur};
use literaw_core::mask::stroke::{CpuStrokes, StrokeRasterizer, dabs};
use literaw_core::mask::stroke_codec::{QPoint, encode_quantized, encode_raster};
use literaw_core::nodes::local::{LocalPlan, LocalSources};
use literaw_core::nodes::presence::HazeStats;
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::mask::{LocalAdjust, Mask, PressureMap, Shape, Stroke, UvO};
use literaw_gpu::nodes::local::LocalPass;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wgpu::util::DeviceExt;

const O: [u32; 2] = [6000, 4000];
const PREVIEW: RenderRegion = RenderRegion {
    level: 2,
    x: 0,
    y: 0,
    w: 1500,
    h: 1000,
};

struct Frame([u32; 2]);

impl CoordMap for Frame {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO {
        let scale = 2.0_f32.powi(level.into());
        std::array::from_fn(|axis| px[axis] * scale / self.0[axis] as f32)
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        O
    }
}

fn fixture([w, h]: [u32; 2]) -> Vec<[f32; 3]> {
    (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                let l = 0.12 + ((x / 7 + y / 11) % 41) as f32 / 100.0;
                [l, l * 0.91, l * 1.04]
            })
        })
        .collect()
}

fn masks() -> Vec<Mask> {
    (0..8)
        .map(|i| {
            serde_json::from_value(json!({
                "id": format!("m{i}"), "type": "linear", "p0": [0.1, 0.2],
                "p1": [0.5 + f64::from(i) * 0.05, 0.7], "adjust": {"exposure": -0.2}
            }))
            .expect("mask fixture")
        })
        .collect()
}

fn stroke(x: u16, y: u16, span: u16) -> Stroke {
    Stroke {
        r: 0.005,
        feather: 0.5,
        flow: 0.3,
        density: 0.8,
        erase: false,
        auto_mask: false,
        pressure: PressureMap::None,
        pts: encode_quantized(
            &[
                QPoint { x, y, p: 255 },
                QPoint {
                    x: x + span,
                    y,
                    p: 255,
                },
            ],
            false,
        )
        .expect("stroke fixture"),
    }
}

fn brush_frame(c: &mut Criterion, rgb: &[[f32; 3]], cancel: &CancellationToken) {
    let plan = LocalPlan::new(
        &masks()[..1],
        O[0],
        O[0],
        PREVIEW.level,
        Quality::Interactive,
    )
    .expect("brush plan");
    let prior = [stroke(20_000, 29_000, 2000)];
    let next = [prior[0].clone(), stroke(23_000, 29_000, 2000)];
    let changed = dabs(&next[1], O).expect("dabs");
    assert!((1..=64).contains(&changed.len()));
    let prepare = || {
        let cache = MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 32 << 20,
        });
        MaskCache::new(&cache, "n14-brush", [0; 32])
            .brush(&prior, None, PREVIEW, &Frame(O), None, None)
            .expect("warm raster");
        cache
    };
    let cache = prepare();
    let atlas = MaskCache::new(&cache, "n14-brush", [0; 32]);
    let before = atlas
        .brush(&prior, None, PREVIEW, &Frame(O), None, None)
        .expect("prior raster");
    let after = atlas
        .brush(&next, None, PREVIEW, &Frame(O), None, Some(&prior))
        .expect("updated raster");
    assert!(
        after
            .iter()
            .zip(before.iter())
            .any(|(after, before)| after > before)
    );

    // TC-PERF-MASK-001: dirty raster update and N14 portion of a brush frame.
    c.bench_function("n14_cpu/brush_dirty_raster_and_render_l2", |b| {
        b.iter_batched_ref(
            prepare,
            |cache| {
                let alpha = MaskCache::new(cache, "n14-brush", [0; 32])
                    .brush(&next, None, PREVIEW, &Frame(O), None, Some(&prior))
                    .expect("incremental brush");
                let plane: Vec<_> = alpha.iter().map(|&a| f32::from(a) / 65535.0).collect();
                black_box(
                    plan.render_cpu(
                        rgb,
                        [PREVIEW.w, PREVIEW.h],
                        &[&plane],
                        LocalSources::default(),
                        cancel,
                    )
                    .expect("brush frame"),
                )
            },
            BatchSize::PerIteration,
        );
    });
}

fn gpu_device() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = demosaic_util::block_on(wgpu::util::initialize_adapter_from_env_or_default(
            &instance, None,
        ))
        .ok()?;
        eprintln!("N14 benchmark adapter: {:?}", adapter.get_info());
        demosaic_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()
    })
    .as_ref()
}

fn gpu_pointwise(
    c: &mut Criterion,
    name: &str,
    plan: &LocalPlan,
    [width, height]: [u32; 2],
    rgb: &[[f32; 3]],
    alpha: &[&[f32]],
) {
    let Some((device, queue)) = gpu_device() else {
        assert_ne!(std::env::var("LITERAW_REQUIRE_GPU").as_deref(), Ok("1"));
        return;
    };
    let rgba: Vec<_> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("n14 bench source"),
            size: wgpu::Extent3d {
                width,
                height,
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
    );
    let layers = plan
        .gpu_layers(alpha)
        .expect("GPU alpha")
        .expect("pointwise plan");
    let pass = LocalPass::new(device);
    // Host-to-device alpha upload, N14 dispatch and queue completion.
    c.bench_function(name, |b| {
        b.iter(|| {
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let out = pass
                .encode(device, &mut encoder, &texture, &layers)
                .expect("dispatch");
            let submission_index = queue.submit([encoder.finish()]);
            device
                .poll(wgpu::PollType::Wait {
                    submission_index,
                    timeout: Some(Duration::from_secs(30)),
                })
                .expect("complete N14 dispatch");
            black_box(out)
        });
    });
}

fn n14(c: &mut Criterion) {
    let cancel = CancellationToken::new();
    let rgb = fixture([PREVIEW.w, PREVIEW.h]);
    brush_frame(c, &rgb, &cancel);

    let work = OklabWork::new().expect("Oklab");
    let map = Frame(O);
    let masks = masks();
    let alpha = |shape: &Shape, region| {
        eval_analytic(shape, region, &map, &[], &work).expect("analytic mask")
    };
    let planes: Vec<_> = masks.iter().map(|m| alpha(&m.base, PREVIEW)).collect();
    let plane_refs: Vec<_> = planes.iter().map(Vec::as_slice).collect();
    let simple = LocalPlan::new(&masks, O[0], O[0], PREVIEW.level, Quality::Interactive)
        .expect("simple plan");

    // TC-PERF-MASK-002: moved handle through alpha evaluation and N14.
    let moved = Shape::Linear {
        p0: [0.11, 0.2],
        p1: [0.51, 0.7],
    };
    c.bench_function("n14_cpu/drag_handle_8_masks_l2", |b| {
        b.iter(|| {
            let changed = alpha(black_box(&moved), PREVIEW);
            let refs: Vec<_> = std::iter::once(changed.as_slice())
                .chain(plane_refs[1..].iter().copied())
                .collect();
            black_box(
                simple
                    .render_cpu(
                        &rgb,
                        [PREVIEW.w, PREVIEW.h],
                        &refs,
                        LocalSources::default(),
                        &cancel,
                    )
                    .expect("handle frame"),
            )
        });
    });

    // TC-PERF-MASK-003: compare four heavy stages (interactive) with eight (settled).
    let heavy: Vec<_> = masks
        .iter()
        .cloned()
        .map(|mut m| {
            m.adjust = LocalAdjust {
                clarity: 20,
                dehaze: 15,
                ..m.adjust
            };
            m
        })
        .collect();
    let veil = vec![0.25; rgb.len()];
    let sources = LocalSources {
        haze: Some((
            HazeStats {
                atmos: [0.85, 0.90, 1.0],
                norm_s: 1.0,
            },
            &veil,
        )),
        noise: None,
    };
    for (name, masks, quality) in [
        ("simple_8_l2", masks.as_slice(), Quality::Interactive),
        ("heavy_4_of_8_l2", heavy.as_slice(), Quality::Interactive),
        ("heavy_8_l2", heavy.as_slice(), Quality::Settled),
    ] {
        let plan = LocalPlan::new(masks, O[0], O[0], PREVIEW.level, quality).expect("N14 plan");
        c.bench_function(&format!("n14_cpu/{name}"), |b| {
            b.iter(|| {
                black_box(
                    plan.render_cpu(&rgb, [PREVIEW.w, PREVIEW.h], &plane_refs, sources, &cancel)
                        .expect("N14 frame"),
                )
            });
        });
    }

    gpu_pointwise(
        c,
        "n14_wgsl/simple_8_l2",
        &simple,
        [PREVIEW.w, PREVIEW.h],
        &rgb,
        &plane_refs,
    );
    export_and_feather(c, &masks, &alpha, &cancel);
    merge(c);
}

fn export_and_feather(
    c: &mut Criterion,
    masks: &[Mask],
    alpha: &impl Fn(&Shape, RenderRegion) -> Vec<f32>,
    cancel: &CancellationToken,
) {
    // TC-PERF-MASK-004: large-sigma blur on the chosen full-frame feather level.
    let feather = FeatherPlan::new(100, O[0], PREVIEW.level);
    let size = O.map(|n| n.div_ceil(1 << feather.level) as usize);
    let hard = Plane::from_fn(size[0], size[1], |x, _| {
        f32::from(u8::from(x < size[0] / 2))
    });
    c.bench_function("n14_cpu/feather_large_sigma", |b| {
        b.iter(|| black_box(blur(&hard, feather.sigma_px)));
    });

    // TC-PERF-MASK-005: incremental N14 cost per export tile with eight light masks.
    let tile = RenderRegion {
        level: 0,
        x: 1024,
        y: 1024,
        w: 1024,
        h: 1024,
    };
    let tile_rgb = fixture([tile.w, tile.h]);
    let tile_planes: Vec<_> = masks.iter().map(|m| alpha(&m.base, tile)).collect();
    let refs: Vec<_> = tile_planes.iter().map(Vec::as_slice).collect();
    let export = LocalPlan::new(masks, O[0], O[0], 0, Quality::Export).expect("export plan");
    c.bench_function("n14_cpu/export_tile_1024_8_masks", |b| {
        b.iter(|| {
            black_box(
                export
                    .render_cpu(
                        &tile_rgb,
                        [tile.w, tile.h],
                        &refs,
                        LocalSources::default(),
                        cancel,
                    )
                    .expect("export tile"),
            )
        });
    });

    gpu_pointwise(
        c,
        "n14_wgsl/export_tile_1024_8_masks",
        &export,
        [tile.w, tile.h],
        &tile_rgb,
        &refs,
    );
}

fn merge(c: &mut Criterion) {
    // TC-PERF-MASK-006: O-grid raster, R8 quantization and the production raster codec.
    let strokes: Vec<_> = (0..2000u16)
        .map(|i| stroke(512 + (i % 50) * 1250, 512 + (i / 50) * 1600, 1500))
        .collect();
    let grid = Frame([2048, 1366]);
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: grid.0[0],
        h: grid.0[1],
    };
    c.bench_function("n14_cpu/merge_2000_strokes_to_2048", |b| {
        b.iter(|| {
            let alpha = CpuStrokes { base: None }
                .rasterize(&strokes, region, &grid, None)
                .expect("rasterize strokes");
            let r8: Vec<_> = alpha
                .iter()
                .map(|&a| u8::try_from((u32::from(a) + 128) / 257).expect("R8 quantization"))
                .collect();
            black_box(encode_raster(region.w, region.h, &r8).expect("encode merged raster"))
        });
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(10).warm_up_time(Duration::from_secs(1)).measurement_time(Duration::from_secs(3));
    targets = n14
}
criterion_main!(benches);
