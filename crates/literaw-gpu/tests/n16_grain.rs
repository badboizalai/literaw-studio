//! T-L03-04: grain shader conformance against the N16 CPU reference.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::unwrap_used
)]

#[path = "../../literaw-testkit/tests/effects_golden.rs"]
mod acceptance;
use acceptance::demosaic_util;

use std::sync::Arc;
use std::time::Duration;

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::{DRT_V1, gpu_params};
use literaw_core::graph::Roi;
use literaw_core::nodes::effects::cpu_ref::{EffectsFrame, GrainField, apply, pcg3d};
use literaw_core::params::{Effects, Grain};
use literaw_core::pyramid::LinearImage;
use wgpu::util::DeviceExt;

const SOURCE_HASH: &str = "b3:0123456789abcdef0123456789abcdef";
const SHADER: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/transfer.wgsl"),
    include_str!("../shaders/effects/grain.wgsl"),
    r"
struct Input { rgb: vec4<f32>, v: vec2<f32>, seed: u32, pad: u32 }
struct Output { rgb: vec4<f32>, hash: vec4<u32> }
@group(0) @binding(0) var<uniform> params: GrainParams;
@group(0) @binding(1) var<uniform> drt: DrtParams;
@group(0) @binding(2) var<storage, read> pixels: array<Input>;
@group(0) @binding(3) var<storage, read_write> output: array<Output>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i >= arrayLength(&pixels)) { return; }
    let p = pixels[i];
    let xy = bitcast<vec2<u32>>(vec2<i32>(floor(p.v)));
    output[i].hash = vec4<u32>(grain_pcg3d(vec3<u32>(xy, p.seed)), 0u);
    output[i].rgb = vec4<f32>(grain_apply(p.rgb.xyz, p.v, params, drt), 1.0);
}
",
);

// TC-UNIT-FX-005
#[test]
fn grain_shader_validates_with_naga() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
}

struct GrainGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    drt: wgpu::Buffer,
}

impl GrainGpu {
    fn new() -> Option<Self> {
        let (device, queue) = demosaic_util::gpu()?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("N16 grain parity"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let drt = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&gpu_params(&DRT_V1)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        Some(Self {
            device,
            queue,
            pipeline,
            drt,
        })
    }

    fn render(&self, grain: &GrainField, pixels: &[[u32; 8]]) -> Vec<[u32; 8]> {
        use wgpu::BufferUsages as U;
        let [w0, w1, w2] = grain.octave_weights.map(f32::to_bits);
        let [inner, edge] = grain.sample_weights.map(f32::to_bits);
        let uniform = [
            grain.seed,
            grain.sample_count,
            grain.frequency.to_bits(),
            grain.amplitude.to_bits(),
            w0,
            w1,
            w2,
            grain.sample_step.to_bits(),
            inner,
            edge,
            0,
            0,
        ];
        let upload = |contents: &[u8], usage| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage,
                })
        };
        let params = upload(bytemuck::cast_slice(&uniform), U::UNIFORM);
        let pixels_buffer = upload(bytemuck::cast_slice(pixels), U::STORAGE);
        let size = std::mem::size_of_val(pixels) as u64;
        let buffer = |usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let output = buffer(U::STORAGE | U::COPY_SRC);
        let readback = buffer(U::MAP_READ | U::COPY_DST);
        let entries = [&params, &self.drt, &pixels_buffer, &output]
            .into_iter()
            .enumerate()
            .map(|(binding, buffer)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource: buffer.as_entire_binding(),
            })
            .collect::<Vec<_>>();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((pixels.len() as u32).div_ceil(64), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        bytemuck::cast_slice(&slice.get_mapped_range().unwrap()).to_vec()
    }
}

fn pixel(rgb: [f32; 3], v: [f32; 2], seed: u32) -> [u32; 8] {
    let rgb = rgb.map(f32::to_bits);
    let v = v.map(f32::to_bits);
    [rgb[0], rgb[1], rgb[2], 0, v[0], v[1], seed, 0]
}

// TC-UNIT-FX-005
#[test]
fn grain_shader_matches_hash_and_pixels() {
    let Some(gpu) = GrainGpu::new() else {
        eprintln!("SKIP grain_shader_matches_hash_and_pixels: no wgpu adapter");
        return;
    };
    let view = (9504, 6336);
    let roi = Roi {
        x: 256,
        y: 768,
        w: 128,
        h: 64,
    };
    let to_view = |[x, y]: [f64; 2]| Some([x * 0.97 - 1000.0, y * 1.02 + 2300.0]);
    let colors = [
        [perceptual_luma_inv(&DRT_V1, 0.5); 3],
        [0.3, 0.18, 0.06],
        [0.0; 3],
        [0.000_016; 3],
        [9.0, 0.2, 2.0],
        [perceptual_luma_inv(&DRT_V1, 1.0) + 4.0; 3],
    ];
    let rgb: Arc<[f32]> = colors
        .into_iter()
        .cycle()
        .take((roi.w * roi.h) as usize)
        .flatten()
        .collect();
    let to_code = |x: f32| (x.clamp(0.0, 1.0) * 65_535.0).round() as i32;
    let to_display = |x: f32| to_code(perceptual_luma(&DRT_V1, [x; 3]));
    for (level, scale, seed) in [(0, 1.0, 0), (0, 0.5, 0xffff_fffe), (2, 1.0, 0)] {
        let effects = Effects {
            grain: Grain {
                amount: 50,
                size: 25,
                roughness: 50,
                seed,
            },
            ..Effects::default()
        };
        let frame = EffectsFrame {
            roi,
            level,
            source_size: view,
            view_size: view,
            resize_scale: scale,
            source_fast_hash: SOURCE_HASH,
            source_to_view: &to_view,
        };
        let grain = GrainField::resolve(&effects.grain, SOURCE_HASH, view, level, scale).unwrap();
        let cpu = apply(&rgb, &effects, &frame, None).unwrap();
        let pitch = f64::from(1_u32 << level);
        let input: Vec<_> = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(i, &rgb)| {
                let i = i as u32;
                let s = [
                    (f64::from(roi.x + i % roi.w) + 0.5) * pitch,
                    (f64::from(roi.y + i / roi.w) + 0.5) * pitch,
                ];
                pixel(
                    rgb,
                    to_view(s).unwrap().map(|x| x as f32),
                    i.wrapping_mul(0x9e37_79b9),
                )
            })
            .collect();
        let output = gpu.render(&grain, &input);
        for _ in 0..2 {
            assert_eq!(
                output,
                gpu.render(&grain, &input),
                "L{level}, scale {scale}"
            );
        }
        let mut max_lsb = 0;
        for ((src, got), want) in input.iter().zip(&output).zip(cpu.pixels.as_chunks::<3>().0) {
            let lattice = |bits| (f32::from_bits(bits).floor() as i32).cast_unsigned();
            assert_eq!(got[4..7], pcg3d([lattice(src[4]), lattice(src[5]), src[6]]));
            for (&bits, &want) in got[..3].iter().zip(want) {
                let got = f32::from_bits(bits);
                // Near Ψ = 1, one f32 step of Ψ (6e-8) moves Ψ⁻¹ by about 1e-4 relative, in the
                // CPU reference too. Above 1.0 allow two steps; both 16-bit codes stay ≤ 1 LSB.
                let limit = if want <= 1.0 { 2.0e-5 } else { 2.0e-4 * want };
                assert!(
                    got.is_finite() && (got - want).abs() <= limit,
                    "L{level}, scale {scale}: GPU {got}, CPU {want}"
                );
                max_lsb = max_lsb
                    .max(to_code(got).abs_diff(to_code(want)))
                    .max(to_display(got).abs_diff(to_display(want)));
            }
        }
        eprintln!("L{level}, scale {scale}: max RGB error {max_lsb} LSB");
        assert!(max_lsb <= 1);
    }
}

// TC-GOLD-FX-002
#[test]
fn grain_shader_and_n17_keep_l0_grain_statistics() {
    let Some(gpu) = GrainGpu::new() else {
        eprintln!("SKIP grain_shader_and_n17_keep_l0_grain_statistics: no wgpu adapter");
        return;
    };
    acceptance::check_grain_statistics(acceptance::SAMPLE, |area, level, scale| {
        let pitch = (1_u32 << level) as f32;
        let (w, h) = (area.w >> level, area.h >> level);
        let gray = perceptual_luma_inv(&DRT_V1, 0.5);
        let grain = GrainField::resolve(
            &Grain {
                amount: 60,
                size: 40,
                roughness: 60,
                seed: 0,
            },
            SOURCE_HASH,
            acceptance::VIEW,
            level,
            scale,
        )
        .unwrap();
        let input: Vec<_> = (0..w * h)
            .map(|i| {
                pixel(
                    [gray; 3],
                    [
                        area.x as f32 + (i % w) as f32 * pitch + 0.5 * pitch,
                        area.y as f32 + (i / w) as f32 * pitch + 0.5 * pitch,
                    ],
                    0,
                )
            })
            .collect();
        let data = gpu
            .render(&grain, &input)
            .into_iter()
            .map(|p| {
                [
                    f32::from_bits(p[0]),
                    f32::from_bits(p[1]),
                    f32::from_bits(p[2]),
                    1.0,
                ]
            })
            .collect();
        LinearImage { w, h, data }
    });
}
