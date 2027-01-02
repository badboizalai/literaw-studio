//! TC-PERF-FX-001. Set LITERAW_BENCH_N16=1 and run cargo bench -p literaw-gpu --bench n16.
//! Measures the production N16 encoder alone, with cold L3 fields and a warm pipeline.
//! Fit-screen is L2 of a 6000 × 4000 source. VRAM includes the N16 output and scratch.

#![allow(clippy::cast_precision_loss, clippy::expect_used)]

#[allow(clippy::cast_possible_truncation)]
#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;
// Compile the production encoder into the benchmark to keep its API private.
#[allow(dead_code)]
#[path = "../src/nodes/effects.rs"]
mod effects;

use std::sync::Arc;
use std::time::Duration;

use effects::{EffectsGpu, EffectsStage};
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::{
    AdapterClass, CacheBudget, DevelopConfig, DevelopExecutor, MemoryNodeCache, PreviewRequest,
    Quality, RenderCtx, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_gpu::adapters::{BLOCKED_SOFTWARE, Tier, list_adapters};
use literaw_gpu::selftest::{SelftestConfig, acquire_adapter};
use tokio_util::sync::CancellationToken;
use wgpu::util::DeviceExt;

const FULL: (u32, u32) = (6000, 4000);
const SAMPLES: usize = 30;
const CASES: [(&str, u8, u32, f64); 5] = [
    ("grain", 2, 8, 2.0),
    ("vignette", 2, 4, 1.0),
    ("halation", 0, 2, 4.0),
    ("bloom", 0, 1, 12.0),
    ("combined", 0, 15, 20.0),
];

fn frame((w, h): (u32, u32)) -> LinearImage {
    LinearImage {
        w,
        h,
        data: (0..w * h)
            .map(|i| {
                let l = if (i / w / 32 + i % w / 48) % 8 == 0 {
                    3.0
                } else {
                    0.18
                };
                [l, l * 0.9, l * 0.8, 1.0]
            })
            .collect(),
    }
}

/// The GPU path only takes camera sources.
fn camera() -> SourceColor {
    let matrix = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    SourceColor::Raw(Arc::new(ColorBaseSource {
        model: CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(matrix))
            .expect("camera model"),
        wb_as_shot: Some([1.9, 1.0, 1.6]),
        base_ev: BaseEv::default(),
    }))
}

fn stages(pyramid: &PreviewPyramid) -> Vec<literaw_gpu::nodes::effects::EffectsStage> {
    let exec = DevelopExecutor::new(
        DevelopConfig {
            color: camera(),
            long_edge_l0: FULL.0,
            noise_model: None,
            cfa: None,
            lut_loader: None,
        },
        Arc::new(MemoryNodeCache::new(CacheBudget {
            cpu_bytes: 64 << 20,
            gpu_bytes: 0,
        })),
    )
    .expect("Develop executor")
    .with_fx_light(true);
    let map = GeomMap {
        src_size: FULL,
        out_size: FULL,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h: Homography::IDENTITY.h,
        h_inv: Homography::IDENTITY.h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    };
    let ctx = RenderCtx {
        source_fast_hash: "b3:0123456789abcdef0123456789abcdef".into(),
        decoder_version: "synthetic".into(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let cancel = CancellationToken::new();
    CASES
        .iter()
        .map(|&(_, level, mask, _)| {
            let mut params = DevelopParams::defaults_for(SourceKind::Raw);
            params.sharpen.amount = 0;
            params.denoise.chroma = 0;
            params.effects.grain.amount = if mask & 8 != 0 { 60 } else { 0 };
            params.effects.grain.size = 40;
            params.effects.vignette.amount = if mask & 4 != 0 { -60 } else { 0 };
            params.effects.halation.amount = if mask & 2 != 0 { 70 } else { 0 };
            params.effects.glow.amount = if mask & 1 != 0 { 60 } else { 0 };
            params.effects.glow.radius = 30;
            params.effects.glow.threshold = 70;
            let frame = exec
                .gpu_frame_with_pyramid(
                    pyramid,
                    &PreviewRequest {
                        params: &params,
                        map: &map,
                        ctx: &ctx,
                        session: "n16-bench",
                        level,
                        quality: Quality::Export,
                        pyramid_gen: 0,
                        output: None,
                        cancel: &cancel,
                    },
                )
                .expect("prepare N16")
                .expect("GPU frame");
            let stage = frame.effects.expect("active N16 stage");
            assert_eq!(stage.uniform.enable_mask, mask);
            stage
        })
        .collect()
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, image: &LinearImage) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("N16 benchmark input"),
            size: wgpu::Extent3d {
                width: image.w,
                height: image.h,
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
        bytemuck::cast_slice(&image.data),
    )
}

struct Timer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl Timer {
    fn new(device: &wgpu::Device) -> Self {
        use wgpu::BufferUsages as U;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("N16 benchmark timestamps"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("N16 benchmark timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(U::QUERY_RESOLVE | U::COPY_SRC),
            readback: buffer(U::MAP_READ | U::COPY_DST),
        }
    }

    fn measure(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encode: impl FnOnce(&mut wgpu::CommandEncoder),
    ) -> f64 {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let stamp = |enc: &mut wgpu::CommandEncoder, begin, end| {
            drop(enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("N16 timestamp"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &self.queries,
                    beginning_of_pass_write_index: begin,
                    end_of_pass_write_index: end,
                }),
            }));
        };
        stamp(&mut enc, Some(0), None);
        encode(&mut enc);
        stamp(&mut enc, None, Some(1));
        enc.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, 16);
        queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll timestamps");
        rx.recv_timeout(Duration::from_secs(10))
            .expect("timestamp callback")
            .expect("map timestamps");
        let data = slice.get_mapped_range().expect("read timestamps");
        let [start, end] = bytemuck::pod_read_unaligned::<[u64; 2]>(&data);
        drop(data);
        self.readback.unmap();
        assert!(end > start, "N16 timestamp must advance");
        (end - start) as f64 * f64::from(queue.get_timestamp_period()) / 1e6
    }
}

// TC-PERF-FX-001
fn run(adapter: &wgpu::Adapter, tier: Tier, full: &LinearImage, pyramid: &PreviewPyramid) -> bool {
    let info = adapter.get_info();
    let required_features = wgpu::Features::TIMESTAMP_QUERY;
    if !adapter.features().contains(required_features) {
        eprintln!("TC-PERF-FX-001 skipped: {info:?} has no GPU timestamps");
        return true;
    }
    let (device, queue) =
        demosaic_util::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features,
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .expect("GPU benchmark device");
    let timestamps = Timer::new(&device);
    let allocated = || {
        device
            .generate_allocator_report()
            .map(|report| report.allocations.iter().map(|a| a.size).sum::<u64>())
    };
    let gate = cfg!(windows)
        && !cfg!(debug_assertions)
        && tier == Tier::B
        && info.device_type != wgpu::DeviceType::Cpu;
    let mut pass = true;
    for ((name, level, _, budget), stage) in CASES.into_iter().zip(stages(pyramid)) {
        let image = if level == 0 {
            full
        } else {
            pyramid.level(level).expect("benchmark pyramid level")
        };
        let source = upload(&device, &queue, image);
        queue.submit([]);
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("source upload");
        let mut gpu = EffectsGpu::new(&device);
        let before = allocated();
        let mut peak = None;
        // Uniform layouts are shared with the production encoder included above.
        let mut stage = EffectsStage {
            uniform: bytemuck::cast(stage.uniform),
            grid: stage.grid,
            light: stage.light.map(|light| effects::EffectsLightStage {
                key: light.key,
                l3_source: effects::EffectsL3Source {
                    width: light.l3_source.width,
                    height: light.l3_source.height,
                    rgba: light.l3_source.rgba,
                },
                glow_sigma_l3: light.glow_sigma_l3,
                glow_threshold_y: light.glow_threshold_y,
                glow_mode: light.glow_mode,
                halation_sigma_l3: light.halation_sigma_l3,
                halation_threshold_y: light.halation_threshold_y,
            }),
        };
        let mut sample = |i: usize| {
            timestamps.measure(&device, &queue, |enc| {
                if let Some(light) = &mut stage.light {
                    light.key[0] = u8::try_from(i).expect("sample key");
                }
                let _output = gpu.encode(&device, &queue, enc, &source, &stage);
                if let (Some(before), Some(during)) = (before, allocated()) {
                    let extra = during.saturating_sub(before);
                    peak = Some(peak.unwrap_or(0).max(extra));
                }
            })
        };
        for i in 0..3 {
            sample(i);
        }
        let mut times = (3..SAMPLES + 3).map(&mut sample).collect::<Vec<_>>();
        times.sort_by(f64::total_cmp);
        let p95 = times[(SAMPLES * 95).div_ceil(100) - 1];
        eprintln!(
            "TC-PERF-FX-001 {info:?} tier={tier:?} {name} L{level} n={SAMPLES} p95={p95:.3} ms target={budget} ms extra_bytes={peak:?} tier_gate={gate}"
        );
        pass &= !gate || (p95 <= budget && peak.is_some_and(|bytes| bytes <= 64_000_000));
    }
    pass
}

fn main() {
    if std::env::var("LITERAW_BENCH_N16").as_deref() != Ok("1") {
        eprintln!("TC-PERF-FX-001 skipped: set LITERAW_BENCH_N16=1 to measure");
        return;
    }
    let mut pyramid = PreviewPyramid::new(FULL.0, FULL.1);
    let full = frame(FULL);
    pyramid.build_from(0, &full).expect("24 MP pyramid");
    let mut passed = true;
    let mut ran = false;
    for entry in list_adapters().iter().filter(|entry| {
        matches!(
            entry.blocked_reason.as_deref(),
            None | Some(BLOCKED_SOFTWARE)
        )
    }) {
        let config = SelftestConfig {
            adapter: entry.id.clone(),
            backend: entry.backends[0],
            ..SelftestConfig::default()
        };
        let (adapter, _) = acquire_adapter(&config).expect("listed adapter");
        passed &= run(&adapter, entry.tier, &full, &pyramid);
        ran = true;
    }
    if !ran {
        eprintln!("TC-PERF-FX-001 skipped: no available adapter");
    }
    assert!(
        passed,
        "TC-PERF-FX-001 Tier B budget exceeded or VRAM unavailable"
    );
}
