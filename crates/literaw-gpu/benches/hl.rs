//! TC-PERF-TONE-001: GPU giai đoạn H `opposed` ở L0 (6000×4000, 24 MP) và half-size (3000×2000).
//! Ngân sách SPEC-P05 §5 theo Tier A / B / C; tier chọn bằng `LITERAW_BENCH_TIER` (mặc định B).
//! Kết quả: `target/bench/hl-gpu.json`. Cần adapter wgpu hỗ trợ timestamp query.

#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

#[path = "../tests/demosaic_util/mod.rs"]
#[allow(clippy::cast_possible_truncation)]
mod demosaic_util;

use std::io::Write;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::block_on;
use literaw_core::nodes::demosaic::CLIP_FRAC;
use literaw_core::nodes::exposure::{HL_CONSTS_V1, HlParamsGpu};
use literaw_gpu::nodes::highlight::Highlight;
use wgpu::util::DeviceExt;

const L0: (u32, u32) = (6000, 4000);
const HALF: (u32, u32) = (3000, 2000);
const SAMPLES: usize = 30;
const RESULT_BYTES: u64 = 2 * size_of::<u64>() as u64;
const WB_REF: [f32; 3] = [1.9, 1.0, 1.6];

/// Ngân sách SPEC-P05 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/hl_opposed_l0", [4.0, 10.0, 40.0]),
    ("gpu/hl_opposed_half", [1.0, 3.0, 10.0]),
];

// Các giá trị binary16 chính xác cho ảnh tổng hợp có cả vùng vòng biên lẫn vùng clip 1/2/3 kênh.
const F16_0_0: u16 = 0x0000;
const F16_0_25: u16 = 0x3400;
const F16_0_5: u16 = 0x3800;
const F16_0_75: u16 = 0x3A00;
const F16_1_0: u16 = 0x3C00;
const F16_2_0: u16 = 0x4000;
const F16_3_0: u16 = 0x4200;
const F16_7_0: u16 = 0x4700;

fn frame_f16(device: &wgpu::Device, queue: &wgpu::Queue, (w, h): (u32, u32)) -> wgpu::Texture {
    let mut px = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let band = (y * 8) / h;
        for x in 0..w {
            let cell = ((x >> 4) + band) & 7;
            let sample = match cell {
                0 => [F16_2_0, F16_0_75, F16_1_0, F16_1_0], // 1 kênh clip (R)
                1 => [F16_2_0, F16_1_0, F16_1_0, F16_3_0],  // 2 kênh clip (R+G)
                2 => [F16_2_0, F16_1_0, F16_2_0, F16_7_0],  // 3 kênh clip
                3 | 4 => [F16_0_75, F16_0_5, F16_0_75, F16_0_0], // vòng biên chưa clip
                _ => [F16_0_25, F16_0_25, F16_0_25, F16_0_0], // vùng tối/trung tính
            };
            px.push(sample);
        }
    }
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("hl bench src"),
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

fn params() -> HlParamsGpu {
    let levels = WB_REF.map(|wb| CLIP_FRAC * wb);
    let l_min = levels[0].min(levels[1]).min(levels[2]);
    HlParamsGpu {
        clip_level: [levels[0], levels[1], levels[2], l_min],
        ring: [
            HL_CONSTS_V1.ring_lo,
            HL_CONSTS_V1.ring_hi,
            HL_CONSTS_V1.blend_lo,
            HL_CONSTS_V1.max_gain,
        ],
        field_size: [0, 0, 4, 2],
        roi_origin: [0; 4],
    }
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
                label: Some("hl bench timestamps"),
                size: RESULT_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("hl bench timestamps"),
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
        // Hai pass rỗng chốt thời gian GPU ở hai đầu chuỗi H.
        let timestamp = |enc: &mut wgpu::CommandEncoder, begin, end| {
            drop(enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hl bench timestamp"),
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
        eprintln!("SKIP hl GPU bench: không có adapter wgpu");
        return (Vec::new(), None);
    };
    let info = adapter.get_info();
    eprintln!("adapter: {info:?}");
    let features = wgpu::Features::TIMESTAMP_QUERY;
    if !adapter.features().contains(features) {
        eprintln!("SKIP hl GPU bench: adapter thiếu TIMESTAMP_QUERY");
        return (Vec::new(), Some(info));
    }
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: features,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("request timestamp device");
    let timer = GpuTimer::new(&device);
    let node = Highlight::new(&device);
    let p = params();

    let mut group = c.benchmark_group("gpu_hl");
    group.sample_size(SAMPLES);
    let mut rows = Vec::new();
    for ((name, budgets), size) in BUDGETS.iter().zip([L0, HALF]) {
        let src = frame_f16(&device, &queue, size);
        let mut samples = [0.0; SAMPLES];
        let mut count = 0;
        group.bench_function(*name, |b| {
            b.iter_custom(|iters| {
                let mut total = Duration::ZERO;
                for _ in 0..iters {
                    let elapsed = timer.measure(&device, &queue, |enc| {
                        let field = node
                            .encode_field(&device, enc, &src, &p)
                            .expect("encode_field");
                        let _ = node
                            .encode_tile(&device, enc, &src, &p, Some(&field))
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
    let mut f = std::fs::File::create(dir.join("hl-gpu.json")).expect("create benchmark report");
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
fn hl_gpu(c: &mut Criterion) {
    let (rows, adapter) = bench_all(c);
    write_results(&rows, adapter.as_ref());
}

criterion_group!(benches, hl_gpu);
criterion_main!(benches);
