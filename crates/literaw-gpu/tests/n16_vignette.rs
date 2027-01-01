//! SPEC-L03 — exposure vignette shader against the CPU reference.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

#[allow(clippy::expect_used, clippy::unwrap_used)]
mod demosaic_util;

use std::sync::Arc;
use std::time::Duration;

use literaw_color::curvespace::perceptual_luma_inv;
use literaw_color::drt::{DRT_V1, gpu_params};
use literaw_core::graph::Roi;
use literaw_core::nodes::effects::cpu_ref::{EffectsFrame, apply};
use literaw_core::params::{EffVignette, Effects};
use wgpu::util::DeviceExt;

const SHADER: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/transfer.wgsl"),
    include_str!("../shaders/color/curve.wgsl"),
    include_str!("../shaders/effects/vignette.wgsl"),
    r"
struct Sample {
    pixel_highlights: vec4<f32>,
    view_px_size: vec4<f32>,
    scale_limits: vec4<f32>,
    shape: vec4<f32>,
}
@group(0) @binding(0) var<uniform> drt: DrtParams;
@group(0) @binding(1) var<storage, read_write> samples: array<Sample>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&samples) {
        return;
    }
    let sample = samples[id.x];
    samples[id.x].pixel_highlights = vec4<f32>(
        effects_vignette(
            sample.pixel_highlights.xyz, sample.view_px_size.xy, sample.view_px_size.zw,
            sample.scale_limits.xy, sample.shape, sample.pixel_highlights.w,
            drt, sample.scale_limits.zw,
        ),
        sample.pixel_highlights.w,
    );
}
",
);

const VIEW_SIZE: (u32, u32) = (320, 180);
const COORDS: [[f64; 2]; 8] = [
    [160.0, 90.0],
    [0.0, 0.0],
    [320.0, 180.0],
    [260.0, 90.0],
    [160.0, 160.0],
    [286.0, 158.0],
    [305.0, 169.0],
    [340.0, -12.0],
];

type Sample = [[f32; 4]; 4];

// TC-GOLD-FX-001
#[test]
fn vignette_shader_validates() {
    let module = naga::front::wgsl::parse_str(SHADER).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
}

fn dispatch(device: &wgpu::Device, queue: &wgpu::Queue, samples: &[Sample]) -> Vec<Sample> {
    use wgpu::BufferUsages as Usage;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("N16 vignette parity"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        module: &module,
        entry_point: Some("main"),
        label: None,
        layout: None,
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let drt = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&gpu_params(&DRT_V1)),
        usage: Usage::UNIFORM,
    });
    let data = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(samples),
        usage: Usage::STORAGE | Usage::COPY_SRC,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: data.size(),
        usage: Usage::MAP_READ | Usage::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: drt.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: data.as_entire_binding(),
            },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(u32::try_from(samples.len()).unwrap().div_ceil(64), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&data, 0, &readback, 0, data.size());
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    bytemuck::cast_slice(&readback.slice(..).get_mapped_range().unwrap()).to_vec()
}

fn add_case(samples: &mut Vec<Sample>, expected: &mut Vec<f32>, rgb: [f32; 3], p: EffVignette) {
    let unit = |value: i16| f32::from(value) / 100.0;
    let rho = unit(p.roundness);
    let view_width = VIEW_SIZE.0 as f32;
    let view_height = VIEW_SIZE.1 as f32;
    let scale_y = 1.0 + rho.max(0.0) * (view_height / view_width - 1.0);
    let hdr = perceptual_luma_inv(&DRT_V1, 1.0);
    for [x, y] in COORDS {
        samples.push([
            [rgb[0], rgb[1], rgb[2], unit(p.highlights)],
            [x as f32, y as f32, view_width, view_height],
            [1.0, scale_y, DRT_V1.y_max as f32, hdr],
            [
                2.0 - 6.0 * rho.min(0.0),
                0.35 + 0.9 * unit(p.midpoint),
                0.05 + 1.15 * unit(p.feather),
                unit(p.amount),
            ],
        ]);
    }

    let width = u32::try_from(COORDS.len()).unwrap();
    let input: Arc<[f32]> = rgb.repeat(COORDS.len()).into();
    let frame = EffectsFrame {
        roi: Roi {
            x: 0,
            y: 0,
            w: width,
            h: 1,
        },
        level: 0,
        source_size: (width, 1),
        view_size: VIEW_SIZE,
        resize_scale: 1.0,
        source_fast_hash: "",
        source_to_view: &|[x, _]| COORDS.get(x as usize).copied(),
    };
    let effects = Effects {
        vignette: p,
        ..Effects::default()
    };
    expected.extend_from_slice(&apply(&input, &effects, &frame, None).unwrap().pixels);
}

// TC-GOLD-FX-001
#[test]
fn vignette_matches_cpu_for_roundness_and_hdr() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP vignette parity: no wgpu adapter");
        return;
    };

    let mut samples = Vec::new();
    let mut expected = Vec::new();
    for (amount, highlights) in [(-60, 0), (-60, 50), (-60, 100), (60, 100), (0, 100)] {
        for roundness in [-100, 0, 100] {
            for brightness in [0.3, 0.8, 1.0] {
                let y = perceptual_luma_inv(&DRT_V1, brightness);
                add_case(
                    &mut samples,
                    &mut expected,
                    [1.2 * y, y, 0.8 * y],
                    EffVignette {
                        amount,
                        highlights,
                        roundness,
                        midpoint: 20,
                        feather: 65,
                    },
                );
            }
        }
    }

    let actual = dispatch(&device, &queue, &samples);
    let mut max_error = 0.0_f32;
    for (index, (sample, want)) in actual.iter().zip(expected.as_chunks::<3>().0).enumerate() {
        for (&value, &reference) in sample[0][..3].iter().zip(want) {
            let error = (value - reference).abs() / reference.abs().max(1.0);
            assert!(
                error <= 5e-6,
                "sample {index}: GPU {value}, CPU {reference}, error {error}"
            );
            max_error = max_error.max(error);
        }
    }
    eprintln!("TC-GOLD-FX-001: WGSL/CPU max scaled RGB error {max_error:.2e}");
}
