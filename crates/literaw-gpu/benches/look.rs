//! TC-PERF-PRF-001: GPU N13 (LUT 33³ và 65³) ở L2 (1500×1000) và L0 (6000×4000, 24MP),
//! cùng upload LUT 65³ lên GPU.
//! Ngân sách SPEC-P08 §5 theo Tier A / B / C; tier chọn bằng `LITERAW_BENCH_TIER` (mặc định B).
//! Đo GPU pass bằng timestamp query (`TIMESTAMP_QUERY`, fallback wall-clock nếu adapter thiếu),
//! tái dùng texture đích `Rgba16Float` qua `MegaPass::encode_into` (khớp pipeline thật).
//! Kết quả: `target/bench/look-gpu.json`. Không có adapter wgpu → bỏ qua và ghi `skipped`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]

#[path = "../tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::hint::black_box;
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use criterion::{Criterion, criterion_group, criterion_main};
use demosaic_util::block_on;
use literaw_color::lut::{CubeFile, Lut3d};
use literaw_gpu::lut_cache::GpuLut;
use literaw_gpu::megapass::{Look, MegaPass};
use wgpu::util::DeviceExt;

const L2: (u32, u32) = (1500, 1000);
const L0: (u32, u32) = (6000, 4000);
const SAMPLES: usize = 30;
const RESULT_BYTES: u64 = 2 * size_of::<u64>() as u64;

/// Ngân sách SPEC-P08 §5 (ms) theo Tier A / B / C.
const BUDGETS: &[(&str, [f64; 3])] = &[
    ("gpu/n13_33_l2", [0.4, 1.0, 4.0]),
    ("gpu/n13_33_l0", [4.0, 10.0, 40.0]),
    ("gpu/n13_65_l2", [0.4, 1.0, 4.0]),
    ("gpu/n13_65_l0", [4.0, 10.0, 40.0]),
    ("gpu/upload_lut_65", [20.0, 20.0, 20.0]),
];

fn synth_lut(n: u8) -> CubeFile {
    let at = |i: u8| f32::from(i) / f32::from(n - 1);
    let mut data = Vec::with_capacity(usize::from(n).pow(3));
    for b in 0..n {
        let bv = at(b);
        for g in 0..n {
            let gv = at(g);
            for r in 0..n {
                let rv = at(r);
                let l = 0.25 * rv + 0.65 * gv + 0.1 * bv;
                data.push([
                    rv + 0.15 * l * (1.0 - rv),
                    gv * (0.92 + 0.08 * l),
                    bv + 0.2 * (1.0 - l) * (1.0 - bv) - 0.15 * l * bv,
                ]);
            }
        }
    }
    CubeFile {
        title: None,
        shaper: None,
        lut3d: Some(Lut3d {
            size: u32::from(n),
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }),
    }
}

/// Chuyển giá trị chuẩn hóa `[0, 1]` sang IEEE-754 binary16.
fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    match ((bits >> 23) & 0xff).checked_sub(112) {
        Some(exp) if exp > 0 => ((exp as u16) << 10) | (((bits >> 13) & 0x3ff) as u16),
        _ => 0,
    }
}

/// Ảnh làm việc `Rgba16Float` (định dạng thật của chuỗi GPU) với phân bố màu phủ cả vùng da.
fn frame_f16(device: &wgpu::Device, queue: &wgpu::Queue, (w, h): (u32, u32)) -> wgpu::Texture {
    let mut s = 0x9e37_79b9_u32;
    let px: Vec<[u16; 4]> = (0..w * h)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = (s >> 8) as f32 / 16_777_216.0;
            [
                f32_to_f16(v),
                f32_to_f16(0.5 * v + 0.25),
                f32_to_f16(1.0 - v),
                0x3C00,
            ]
        })
        .collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("look bench src"),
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
                label: Some("look bench timestamps"),
                size: RESULT_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("look bench timestamps"),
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
        let timestamp = |enc: &mut wgpu::CommandEncoder, begin, end| {
            drop(enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("look bench timestamp"),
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
        end.wrapping_sub(start) as f64 * f64::from(queue.get_timestamp_period()) * 1e-6
    }
}

fn tier() -> usize {
    match std::env::var("LITERAW_BENCH_TIER").as_deref() {
        Ok("A") => 0,
        Ok("C") => 2,
        _ => 1,
    }
}

fn budget(name: &str) -> f64 {
    BUDGETS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(f64::NAN, |(_, b)| b[tier()])
}

/// Đo wall-clock cho thao tác có phần CPU (upload hoặc fallback khi thiếu `TIMESTAMP_QUERY`).
fn timed_wall(device: &wgpu::Device, run: impl FnOnce()) -> f64 {
    let start = Instant::now();
    run();
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    start.elapsed().as_secs_f64() * 1e3
}

struct Row {
    name: &'static str,
    p95_ms: f64,
    budget_ms: f64,
    samples: usize,
}

fn request_bench_device() -> Option<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo, bool)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let info = adapter.get_info();
    eprintln!("adapter: {info:?}");
    let has_ts = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let required_features = if has_ts {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .ok()?;
    Some((device, queue, info, has_ts))
}

// TC-PERF-PRF-001
fn bench_all(c: &mut Criterion) -> (Vec<Row>, Option<wgpu::AdapterInfo>, bool) {
    let Some((device, queue, info, has_ts)) = request_bench_device() else {
        eprintln!("SKIP look GPU bench: không có adapter wgpu");
        return (Vec::new(), None, false);
    };
    let timer = has_ts.then(|| GpuTimer::new(&device));
    let mut mega = MegaPass::new(&device, &queue, wgpu::TextureFormat::Rgba16Float);
    let cube33 = synth_lut(33);
    let cube65 = synth_lut(65);
    let gpu33 = Arc::new(GpuLut::upload(&device, &queue, &cube33));
    let gpu65 = Arc::new(GpuLut::upload(&device, &queue, &cube65));
    let look33 = Look {
        first: Some((gpu33, 0)),
        second: None,
        amount: 1.0,
        skin_protect: 0.6,
        skin_scope: 0,
        mask: None,
    };
    let look65 = Look {
        first: Some((gpu65, 0)),
        second: None,
        amount: 1.0,
        skin_protect: 0.6,
        skin_scope: 0,
        mask: None,
    };
    let src2 = frame_f16(&device, &queue, L2);
    let dst2 = mega.create_output(&device, src2.size());
    let src0 = frame_f16(&device, &queue, L0);
    let dst0 = mega.create_output(&device, src0.size());

    let mut group = c.benchmark_group("gpu_look");
    group.sample_size(SAMPLES);
    let mut rows = Vec::new();

    let mut run = |name: &'static str, f: &mut dyn FnMut() -> f64| {
        let mut samples = [0.0; SAMPLES];
        let mut count = 0usize;
        group.bench_function(name, |b| {
            b.iter_custom(|iters| {
                let mut total = 0.0;
                for _ in 0..iters {
                    let ms = black_box(f());
                    samples[count % SAMPLES] = ms;
                    count += 1;
                    total += ms;
                }
                Duration::from_secs_f64(total / 1e3)
            });
        });
        let used = &mut samples[..count.min(SAMPLES)];
        used.sort_by(f64::total_cmp);
        if !used.is_empty() {
            rows.push(Row {
                name,
                p95_ms: used[(used.len() * 95).div_ceil(100) - 1],
                budget_ms: budget(name),
                samples: used.len(),
            });
        }
    };

    let mut run_pass =
        |name: &'static str, src: &wgpu::Texture, dst: &wgpu::Texture, look: &Look<'_>| {
            run(name, &mut || {
                if let Some(t) = &timer {
                    t.measure(&device, &queue, |enc| {
                        mega.encode_into(&device, enc, src, dst, None, None, Some(look));
                    })
                } else {
                    timed_wall(&device, || {
                        let mut enc = device
                            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                        mega.encode_into(&device, &mut enc, src, dst, None, None, Some(look));
                        queue.submit([enc.finish()]);
                    })
                }
            });
        };

    run_pass("gpu/n13_33_l2", &src2, &dst2, &look33);
    run_pass("gpu/n13_33_l0", &src0, &dst0, &look33);
    run_pass("gpu/n13_65_l2", &src2, &dst2, &look65);
    run_pass("gpu/n13_65_l0", &src0, &dst0, &look65);
    run("gpu/upload_lut_65", &mut || {
        timed_wall(&device, || {
            let _ = black_box(GpuLut::upload(&device, &queue, &cube65));
            queue.submit([]);
        })
    });
    group.finish();
    (rows, Some(info), has_ts)
}

fn write_results(rows: &[Row], adapter: Option<&wgpu::AdapterInfo>, has_ts: bool) {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/bench"));
    let _ = std::fs::create_dir_all(dir);
    let Ok(mut f) = std::fs::File::create(dir.join("look-gpu.json")) else {
        return;
    };
    let backend = adapter.map_or_else(|| "none".into(), |info| format!("{:?}", info.backend));
    let device_type =
        adapter.map_or_else(|| "none".into(), |info| format!("{:?}", info.device_type));
    let timing = if has_ts {
        "gpu_timestamp"
    } else {
        "wall_clock"
    };
    let entries: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{{\"name\":\"{}\",\"p95_ms\":{:.3},\"budget_ms\":{:.1},\"samples\":{},\"pass\":{}}}",
                r.name,
                r.p95_ms,
                r.budget_ms,
                r.samples,
                r.p95_ms <= r.budget_ms
            )
        })
        .collect();
    let tier = ["A", "B", "C"][tier()];
    let skipped = rows.is_empty();
    let _ = writeln!(
        f,
        "{{\"spec\":\"SPEC-P08\",\"tier\":\"{tier}\",\"backend\":\"{backend}\",\"device_type\":\"{device_type}\",\"timing\":\"{timing}\",\"skipped\":{skipped},\"results\":[{}]}}",
        entries.join(",")
    );
}

fn look_gpu(c: &mut Criterion) {
    let (rows, adapter, has_ts) = bench_all(c);
    write_results(&rows, adapter.as_ref(), has_ts);
}

criterion_group!(benches, look_gpu);
criterion_main!(benches);
