//! Spike S-M01-2 (T-M01-05): raster 2 000 nét ở L2 của ảnh 24MP — CPU + upload so với chia ô dab +
//! compute shader. Mỗi đường đo hai việc: vẽ lại toàn khung, và thêm 64 dab (chỉ vẽ lại vùng bẩn).
//! Shader ở đây là bản nháp để đo; bản thật thuộc T-M01-08.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // bench only

use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::{CpuStrokes, Dab, StrokeRasterizer, dabs, dirty_rect};
use literaw_core::mask::stroke_codec::{QPoint, encode_quantized};
use literaw_core::params::mask::{PressureMap, Stroke, UvO};
use rayon::prelude::*;
use wgpu::util::DeviceExt;

const O: [u32; 2] = [6000, 4000];
const STROKES: usize = 2000;
/// L2 toàn khung.
const FULL: RenderRegion = RenderRegion {
    level: 2,
    x: 0,
    y: 0,
    w: 1500,
    h: 1000,
};
/// Cạnh ô dab của đường GPU (plan §2.3).
const BIN: u32 = 64;

/// S ≡ O: đo raster, không đo `GeomMap`.
struct Identity;

impl CoordMap for Identity {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO {
        let k = f32::from(1u16 << level);
        [px[0] * k / O[0] as f32, px[1] * k / O[1] as f32]
    }
    fn o_pixel_size(&self) -> [u32; 2] {
        O
    }
}

/// xorshift32, hạt cố định.
struct Rng(u32);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }
}

/// Nét 20 điểm, dài ~800 px L0, bán kính 20–80 px L0; cứ 5 nét có 1 nét xóa.
fn strokes() -> Vec<Stroke> {
    let mut rng = Rng(0x9E37_79B9);
    (0..STROKES)
        .map(|i| {
            let (mut x, mut y) = (rng.unit() * 6000.0, rng.unit() * 4000.0);
            let mut dir = rng.unit() * std::f32::consts::TAU;
            let pts: Vec<QPoint> = (0..20)
                .map(|_| {
                    dir += rng.unit() - 0.5;
                    x = (x + 40.0 * dir.cos()).clamp(0.0, 6000.0);
                    y = (y + 40.0 * dir.sin()).clamp(0.0, 4000.0);
                    QPoint {
                        x: (x / 6000.0 * 65535.0) as u16,
                        y: (y / 4000.0 * 65535.0) as u16,
                        p: 255,
                    }
                })
                .collect();
            Stroke {
                r: (20.0 + 60.0 * rng.unit()) / 6000.0,
                feather: 0.5,
                flow: 0.3,
                density: 0.8,
                erase: i % 5 == 4,
                auto_mask: false,
                pressure: PressureMap::None,
                pts: encode_quantized(&pts, false).expect("encode"),
            }
        })
        .collect()
}

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

const WGSL: &str = r"
struct Dab { c: vec2f, r: f32, flow: f32 }
struct Stroke { feather: f32, density: f32, erase: u32, pad: u32 }
struct View { origin: vec2u, size: vec2u, bins: u32, px: f32 }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> dabs: array<Dab>;
@group(0) @binding(2) var<storage, read> owner: array<u32>;
@group(0) @binding(3) var<storage, read> strokes: array<Stroke>;
@group(0) @binding(4) var<storage, read> starts: array<u32>;
@group(0) @binding(5) var<storage, read> index: array<u32>;
@group(0) @binding(6) var<storage, read_write> out: array<f32>;

fn merge(a: f32, s: f32, st: Stroke) -> f32 {
    let v = min(s, st.density);
    return select(a + v * (1.0 - a), a * (1.0 - v), st.erase == 1u);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    if (any(id.xy >= view.size)) { return; }
    let px = view.origin + id.xy;
    let p = (vec2f(px) + 0.5) * view.px;
    let bin = px.y / 64u * view.bins + px.x / 64u;
    var a = 0.0;
    var s = 0.0;
    var cur = 0xffffffffu;
    for (var k = starts[bin]; k < starts[bin + 1u]; k++) {
        let d = dabs[index[k]];
        let o = owner[index[k]];
        if (o != cur) {
            if (cur != 0xffffffffu) { a = merge(a, s, strokes[cur]); }
            s = 0.0;
            cur = o;
        }
        let rho = distance(p, d.c) / d.r;
        if (rho <= 1.0) {
            let f = strokes[o].feather;
            let edge = 0.5 * (1.0 + cos(3.14159265 * (rho - 1.0 + f) / f));
            s += d.flow * select(edge, 1.0, rho <= 1.0 - f) * (1.0 - s);
        }
    }
    if (cur != 0xffffffffu) { a = merge(a, s, strokes[cur]); }
    out[id.y * view.size.x + id.x] = a;
}
";

struct Gpu {
    name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    out: wgpu::Buffer,
    r16: wgpu::Texture,
}

impl Gpu {
    fn new(power_preference: wgpu::PowerPreference) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            ..Default::default()
        }))
        .ok()?;
        let info = adapter.get_info();
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(FULL.w * FULL.h) * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let r16 = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(FULL),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Some(Self {
            name: format!("{} {:?}", info.name, info.backend),
            device,
            queue,
            pipeline,
            out,
            r16,
        })
    }

    fn wait(&self) {
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
    }

    fn upload(&self, a: &[u16], r: RenderRegion) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: r.x,
                    y: r.y,
                    z: 0,
                },
                ..self.r16.as_image_copy()
            },
            bytemuck::cast_slice(a),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(r.w * 2),
                rows_per_image: None,
            },
            extent(r),
        );
        self.queue.submit([]);
        self.wait();
    }

    fn raster(&self, scene: &Scene, r: RenderRegion) {
        let (starts, index) = scene.bins(r);
        let view = [
            r.x,
            r.y,
            r.w,
            r.h,
            FULL.w.div_ceil(BIN),
            (4.0f32 / O[0] as f32).to_bits(),
            0,
            0,
        ];
        let buffer = |contents: &[u8], usage| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let buffers = [
            buffer(bytemuck::bytes_of(&view), wgpu::BufferUsages::UNIFORM),
            buffer(bytemuck::cast_slice(&scene.gpu_dabs), storage),
            buffer(bytemuck::cast_slice(&scene.owner), storage),
            buffer(bytemuck::cast_slice(&scene.gpu_strokes), storage),
            buffer(bytemuck::cast_slice(&starts), storage),
            buffer(bytemuck::cast_slice(&index), storage),
        ];
        let entries: Vec<_> = (0..)
            .zip(buffers.iter().chain([&self.out]))
            .map(|(binding, b)| wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            })
            .collect();
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(r.w.div_ceil(8), r.h.div_ceil(8), 1);
        drop(pass);
        self.queue.submit([enc.finish()]);
        self.wait();
    }
}

fn extent(r: RenderRegion) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: r.w,
        height: r.h,
        depth_or_array_layers: 1,
    }
}

struct Scene {
    strokes: Vec<Stroke>,
    /// 64 dab cuối của nét cuối.
    fresh: Vec<Dab>,
    gpu_dabs: Vec<[f32; 4]>,
    owner: Vec<u32>,
    gpu_strokes: Vec<[u32; 4]>,
}

impl Scene {
    fn new() -> Self {
        let strokes = strokes();
        let (mut gpu_dabs, mut owner, mut fresh) = (vec![], vec![], vec![]);
        for (i, s) in (0..).zip(&strokes) {
            let d = dabs(s, O).expect("dabs");
            gpu_dabs.extend(d.iter().map(|d| [d.c[0], d.c[1], d.r, d.flow]));
            owner.extend(std::iter::repeat_n(i, d.len()));
            fresh = d[d.len().saturating_sub(64)..].to_vec();
        }
        let gpu_strokes = strokes
            .iter()
            .map(|s| {
                [
                    s.feather.to_bits(),
                    s.density.to_bits(),
                    u32::from(s.erase),
                    0,
                ]
            })
            .collect();
        Self {
            strokes,
            fresh,
            gpu_dabs,
            owner,
            gpu_strokes,
        }
    }

    /// Dab theo ô 64² (chỉ các ô giao `r`): `starts[ô]..starts[ô + 1]` trong danh sách chỉ số.
    fn bins(&self, r: RenderRegion) -> (Vec<u32>, Vec<u32>) {
        let (cols, rows) = (FULL.w.div_ceil(BIN), FULL.h.div_ceil(BIN));
        let mut bins = vec![vec![]; (cols * rows) as usize];
        let to_bin = O[0] as f32 / 4.0 / BIN as f32;
        let (x0, x1) = (r.x / BIN, (r.x + r.w - 1) / BIN);
        let (y0, y1) = (r.y / BIN, (r.y + r.h - 1) / BIN);
        for (k, d) in (0u32..).zip(&self.gpu_dabs) {
            let lo = |c: f32, min: u32| (((c - d[2]) * to_bin) as u32).max(min);
            let hi = |c: f32, max: u32| (((c + d[2]) * to_bin) as u32).min(max);
            for y in lo(d[1], y0)..=hi(d[1], y1) {
                for x in lo(d[0], x0)..=hi(d[0], x1) {
                    bins[(y * cols + x) as usize].push(k);
                }
            }
        }
        let mut starts = vec![0u32];
        starts.extend(bins.iter().scan(0, |n, b| {
            *n += b.len() as u32;
            Some(*n)
        }));
        let mut index = bins.concat();
        index.push(0); // storage buffer không được rỗng
        (starts, index)
    }
}

fn stroke(c: &mut Criterion) {
    let scene = Scene::new();
    let dirty = dirty_rect(&scene.fresh, FULL, &Identity).expect("dirty");
    eprintln!(
        "{STROKES} nét, {} dab; vùng bẩn 64 dab: {}×{} px L2",
        scene.gpu_dabs.len(),
        dirty.w,
        dirty.h
    );
    let cpu = |r| {
        CpuStrokes::default()
            .rasterize(&scene.strokes, r, &Identity, None)
            .expect("rasterize")
    };
    let mut g = c.benchmark_group("mask_stroke_l2");
    g.sample_size(10)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(2));
    // 8 luồng ≈ CPU máy Tier C; dòng còn lại dùng mọi luồng.
    let all = rayon::current_num_threads();
    for threads in [8, all] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool");
        // Sinh dab là phần chung của cả hai đường.
        g.bench_function(format!("cpu{threads}/dabs"), |b| {
            b.iter(|| {
                pool.install(|| {
                    let d = scene.strokes.par_iter().map(|s| dabs(s, O).expect("dabs"));
                    d.collect::<Vec<_>>()
                })
            });
        });
        g.bench_function(format!("cpu{threads}/full"), |b| {
            b.iter(|| pool.install(|| cpu(black_box(FULL))));
        });
        g.bench_function(format!("cpu{threads}/dab64"), |b| {
            b.iter(|| {
                pool.install(|| {
                    let r = dirty_rect(black_box(&scene.fresh), FULL, &Identity).expect("dirty");
                    cpu(r)
                })
            });
        });
    }
    g.bench_function("bin/full", |b| b.iter(|| scene.bins(black_box(FULL))));
    let (full, part) = (cpu(FULL), cpu(dirty));
    let mut seen = vec![];
    for power in [
        wgpu::PowerPreference::HighPerformance,
        wgpu::PowerPreference::LowPower,
    ] {
        let Some(gpu) = Gpu::new(power) else {
            eprintln!("skip: no wgpu adapter ({power:?})");
            continue;
        };
        if seen.contains(&gpu.name) {
            continue;
        }
        let name = &gpu.name;
        g.bench_function(format!("{name}/upload_full"), |b| {
            b.iter(|| gpu.upload(&full, FULL));
        });
        g.bench_function(format!("{name}/upload_dab64"), |b| {
            b.iter(|| gpu.upload(&part, dirty));
        });
        g.bench_function(format!("{name}/raster_full"), |b| {
            b.iter(|| gpu.raster(&scene, FULL));
        });
        g.bench_function(format!("{name}/raster_dab64"), |b| {
            b.iter(|| gpu.raster(&scene, dirty));
        });
        seen.push(gpu.name.clone());
    }
    g.finish();
}

criterion_group!(benches, stroke);
criterion_main!(benches);
