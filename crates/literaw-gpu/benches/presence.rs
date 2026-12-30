//! TC-PERF-TONE-001: GPU N10 (texture + clarity + dehaze) @L2 (1500×1000) và @L0 (6000×4000).
//! Gồm cả dựng lưới hệ số lẫn `presence_apply`. Ngân sách SPEC-P05 §5 theo Tier A / B / C; tier chọn
//! bằng `LITERAW_BENCH_TIER` (mặc định B). Kết quả: `target/bench/presence-gpu.json`.
//! Cần adapter wgpu hỗ trợ timestamp query.
//! `cargo bench -p literaw-gpu --bench presence`

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;
#[path = "../tests/presence_util/mod.rs"]
mod presence_util;

use std::io::Write;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::block_on;
use literaw_core::nodes::presence::{
    HazeStats, PRESENCE_CONSTS_V1 as K, PresenceParamsGpu, PresenceResolved,
};
use literaw_core::params::Presence;
use literaw_gpu::nodes::presence::PresenceGpu;
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);
const SAMPLES: usize = 30;
const RESULT_BYTES: u64 = 2 * size_of::<u64>() as u64;

/// Ngân sách SPEC-P05 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/n10_l2", [3.0, 8.0, 25.0]),
    ("gpu/n10_l0", [25.0, 60.0, 250.0]),
];

/// Ảnh RGBA16F tổng hợp; thời gian N10 không phụ thuộc nội dung.
fn frame_f16(device: &wgpu::Device, queue: &wgpu::Queue, (w, h): (u32, u32)) -> wgpu::Texture {
    // binary16: 0,25 · 0,5 · 0,75 · 1,0 · 2,0
    const LEVELS: [u16; 5] = [0x3400, 0x3800, 0x3A00, 0x3C00, 0x4000];
    let px: Vec<[u16; 4]> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let at = |k: u32| LEVELS[((x / 7 + y / 11 + k) % 5) as usize];
            [at(0), at(x % 3), at(y % 2), 0x3C00]
        })
        .collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("presence bench src"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    )
}

fn params(long_edge_px: f32) -> PresenceParamsGpu {
    let presence = Presence {
        texture: 50,
        clarity: 50,
        dehaze: 50,
        skin_protect: true,
    };
    let haze = HazeStats {
        norm_s: 2.0,
        atmos: [0.8, 0.85, 0.9],
    };
    presence_util::params(
        &PresenceResolved::from_params(&presence, &K),
        &haze,
        long_edge_px,
    )
}

fn tier() -> usize {
    match std::env::var("LITERAW_BENCH_TIER").as_deref() {
        Ok("A") => 0,
        Ok("C") => 2,
        _ => 1,
    }
}

struct GpuTimer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl GpuTimer {
    fn new(device: &wgpu::Device) -> Self {
        use wgpu::BufferUsages as U;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("presence bench timestamps"),
                size: RESULT_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("presence bench timestamps"),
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
    ) -> Duration {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        // Hai pass rỗng chốt thời gian GPU ở hai đầu chuỗi N10.
        let timestamp = |enc: &mut wgpu::CommandEncoder, begin, end| {
            drop(enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("presence bench timestamp"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &self.queries,
                    beginning_of_pass_write_index: begin,
                    end_of_pass_write_index: end,
                }),
            }));
        };
        timestamp(&mut enc, Some(0), None);
        encode(&mut enc);
        timestamp(&mut enc, None, Some(1));
        enc.resolve_query_set(&self.queries, 0..2, &self.resolve, 0);
        enc.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, RESULT_BYTES);
        queue.submit([enc.finish()]);
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map timestamps"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let data = slice.get_mapped_range().expect("read timestamps");
        let [start, end] = bytemuck::pod_read_unaligned::<[u64; 2]>(&data);
        drop(data);
        self.readback.unmap();
        let ns = end.wrapping_sub(start) as f64 * f64::from(queue.get_timestamp_period());
        Duration::from_secs_f64(ns * 1e-9)
    }
}

struct Row {
    name: &'static str,
    p95_ms: f64,
    budget_ms: f64,
    samples: usize,
}

fn bench_all(c: &mut Criterion) -> (Vec<Row>, Option<wgpu::AdapterInfo>) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("SKIP N10 GPU bench: không có adapter wgpu");
        return (Vec::new(), None);
    };
    let info = adapter.get_info();
    eprintln!("adapter: {info:?}");
    let features = wgpu::Features::TIMESTAMP_QUERY;
    if !adapter.features().contains(features) {
        eprintln!("SKIP N10 GPU bench: adapter thiếu TIMESTAMP_QUERY");
        return (Vec::new(), Some(info));
    }
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: features,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("request timestamp device");
    let timer = GpuTimer::new(&device);
    let node = PresenceGpu::new(&device);

    let mut group = c.benchmark_group("gpu_n10");
    group.sample_size(SAMPLES);
    let mut rows = Vec::new();
    for (((name, budgets), size), level) in BUDGETS.iter().zip([L2, L0]).zip([2, 0]) {
        #[cfg(feature = "patent-review-filters")]
        let _ = level;
        let src = frame_f16(&device, &queue, size);
        let edge = size.0 as f32;
        let p = params(edge);
        let clarity = f64::from(K.clar_r_rel) * f64::from(edge);
        let mut samples = [0.0; SAMPLES];
        let mut count = 0;
        group.bench_function(*name, |b| {
            b.iter_custom(|iters| {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    let elapsed = timer.measure(&device, &queue, |enc| {
                        #[cfg(feature = "patent-review-filters")]
                        let haze = node.encode_haze_grid(
                            &device,
                            enc,
                            &src,
                            &p,
                            (K.haze_patch_rel * edge).round() as u32,
                            K.haze_refine_r_rel * edge,
                            K.haze_eps,
                        );
                        #[cfg(not(feature = "patent-review-filters"))]
                        let haze =
                            node.encode_veil_grid(&device, enc, &src, &p, f64::from(edge), level);
                        let haze = haze.expect("haze grid");
                        let haze = Some(&haze);
                        let base = node
                            .encode_clarity_grid(&device, enc, &src, &p, haze, clarity, K.clar_eps)
                            .expect("clarity grid");
                        node.encode_tile(&device, enc, &src, &p, haze, Some(&base))
                            .expect("encode_tile");
                    });
                    samples[count % SAMPLES] = elapsed.as_secs_f64() * 1e3;
                    count += 1;
                    total += elapsed;
                }
                total
            });
        });
        // p95 của 30 lần đo riêng cuối cùng, sau khi Criterion đã warm-up.
        let samples = &mut samples[..count.min(SAMPLES)];
        samples.sort_by(f64::total_cmp);
        if !samples.is_empty() {
            rows.push(Row {
                name,
                p95_ms: samples[(samples.len() * 95).div_ceil(100) - 1],
                budget_ms: budgets[tier()],
                samples: samples.len(),
            });
        }
    }
    group.finish();
    (rows, Some(info))
}

fn write_results(rows: &[Row], adapter: Option<&wgpu::AdapterInfo>) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    std::fs::create_dir_all(dir).expect("create benchmark directory");
    let mut f =
        std::fs::File::create(dir.join("presence-gpu.json")).expect("create benchmark report");
    let backend = adapter.map_or_else(|| "none".into(), |info| format!("{:?}", info.backend));
    let device_type =
        adapter.map_or_else(|| "none".into(), |info| format!("{:?}", info.device_type));
    let tier_adapter = adapter.is_some_and(|info| {
        info.device_type != wgpu::DeviceType::Cpu || info.backend == wgpu::Backend::Dx12
    });
    let entries: Vec<String> = rows
        .iter()
        .map(|r| {
            let pass = if r.samples == SAMPLES && tier_adapter {
                if r.p95_ms <= r.budget_ms { "true" } else { "false" }
            } else {
                "null"
            };
            format!(
                "{{\"name\":\"{}\",\"p95_ms\":{:.3},\"budget_ms\":{:.1},\"samples\":{},\"pass\":{pass}}}",
                r.name, r.p95_ms, r.budget_ms, r.samples,
            )
        })
        .collect();
    let tier = ["A", "B", "C"][tier()];
    let skipped = rows.is_empty();
    writeln!(
        f,
        "{{\"spec\":\"SPEC-P05\",\"tier\":\"{tier}\",\"backend\":\"{backend}\",\"device_type\":\"{device_type}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    ).expect("write benchmark report");
}

// TC-PERF-TONE-001
fn n10_gpu(c: &mut Criterion) {
    let (rows, adapter) = bench_all(c);
    write_results(&rows, adapter.as_ref());
}

criterion_group!(benches, n10_gpu);
criterion_main!(benches);
