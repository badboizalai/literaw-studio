//! SPEC-P05 T-P05-19: `color/vibsat.wgsl` (fn `vibsat_apply`) khớp CPU `literaw_core::ops::vibsat::apply`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use literaw_color::oklab::OklabWork;
use literaw_core::ops::skin::SKIN_BAND_V1;
use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::future::Future;
use std::task::{Context, Poll, Waker};
use wgpu::util::DeviceExt;

/// Kernel test bọc fn: một uniform (VibSatParams + SkinBand), input (L, C, h rad), output C'.
const KERNEL: &str = r"
struct Uni {
  vsp : VibSatParams,
  sb  : SkinBand,
}
@group(0) @binding(0) var<uniform> u: Uni;
@group(0) @binding(1) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> outp: array<vec4<f32>>;

@compute @workgroup_size(64)
fn vibsat_main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= arrayLength(&inp)) {
    return;
  }
  outp[i] = vec4<f32>(vibsat_apply(inp[i].xyz, u.sb, u.vsp), 0.0, 0.0, 0.0);
}
";

const VIBSAT_WGSL: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/vibsat.wgsl"),
);

fn module_src() -> String {
    format!("{VIBSAT_WGSL}\n{KERNEL}")
}

// TC-GOLD-TONE-005
#[test]
fn vibsat_wgsl_validates_with_entry_point() {
    let src = module_src();
    let module = naga::front::wgsl::parse_str(&src).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
    assert!(module.entry_points.iter().any(|e| e.name == "vibsat_main"));
}

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn gpu() -> Option<(wgpu::Device, wgpu::Queue, wgpu::DeviceType)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let kind = adapter.get_info().device_type;
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some((device, queue, kind))
}

/// Uniform 80 byte: vs, protect (VibSatParams); h, c, l (SkinBand). Góc hue đổi sang rad.
fn uniform(vib: i16, sat: i16) -> [[f32; 4]; 5] {
    let d2r = std::f32::consts::PI / 180.0;
    let sb = SKIN_BAND_V1;
    [
        [
            f32::from(vib) / 100.0,
            f32::from(sat) / 100.0,
            VIBSAT_CONSTS_V1.c_ref,
            VIBSAT_CONSTS_V1.vib_pow,
        ],
        [VIBSAT_CONSTS_V1.vib_skin_protect, 0.0, 0.0, 0.0],
        [sb.h_center_deg * d2r, sb.h_core * d2r, sb.h_edge * d2r, 0.0],
        [sb.c_lo.0, sb.c_lo.1, sb.c_hi.0, sb.c_hi.1],
        [sb.l_lo.0, sb.l_lo.1, sb.l_hi.0, sb.l_hi.1],
    ]
}

/// Chạy kernel trên danh sách (L, C, h rad); trả về C' cho từng điểm.
fn run_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    vib: i16,
    sat: i16,
    lch: &[[f32; 3]],
) -> Vec<f32> {
    use wgpu::BufferUsages as U;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("vibsat"),
        source: wgpu::ShaderSource::Wgsl(module_src().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("vibsat_main"),
        layout: None,
        module: &module,
        entry_point: Some("vibsat_main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let layout = pipeline.get_bind_group_layout(0);
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&uniform(vib, sat)),
        usage: U::UNIFORM,
    });
    let px: Vec<[f32; 4]> = lch.iter().map(|c| [c[0], c[1], c[2], 0.0]).collect();
    let inbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&px),
        usage: U::STORAGE,
    });
    let bytes = (px.len() * 16) as u64;
    let outbuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: U::STORAGE | U::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: bytes,
        usage: U::MAP_READ | U::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: inbuf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: outbuf.as_entire_binding(),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups((px.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&outbuf, 0, &readback, 0, bytes);
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    rx.recv().expect("map callback").expect("map");
    let out = {
        let view = readback.slice(..).get_mapped_range().expect("mapped");
        let data: &[[f32; 4]] = bytemuck::cast_slice(&view);
        data.iter().map(|v| v[0]).collect()
    };
    readback.unmap();
    out
}

/// Lưới rgb tuyến tính dương (gồm vùng da) ⇒ (L, C, h) theo Oklab CPU.
fn sample_lch(work: &OklabWork) -> (Vec<[f32; 3]>, Vec<[f64; 3]>) {
    let mut rgb = Vec::new();
    let steps = [0.02_f64, 0.1, 0.2, 0.35, 0.5, 0.7, 0.9];
    for &r in &steps {
        for &g in &steps {
            for &b in &steps {
                rgb.push([r, g, b]);
            }
        }
    }
    let lch: Vec<[f32; 3]> = rgb
        .iter()
        .map(|&c| work.lch_from_work(c).map(|x| x as f32))
        .collect();
    (lch, rgb)
}

// TC-GOLD-TONE-005 (GPU): fn GPU vs CPU max |ΔC| ≤ 1e-5 trên lưới rgb × tổ hợp vib/sat.
#[test]
fn vibsat_gpu_matches_cpu() {
    let Some((device, queue, _)) = gpu() else {
        eprintln!("SKIP vibsat_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let work = OklabWork::new().expect("oklab");
    let (lch, rgb) = sample_lch(&work);
    for (vib, sat) in [
        (50_i16, 0_i16),
        (0, 50),
        (0, -100),
        (-100, 0),
        (100, 30),
        (-40, -20),
    ] {
        let got = run_gpu(&device, &queue, vib, sat, &lch);
        let mut max_dc = 0.0_f32;
        for (i, px) in rgb.iter().enumerate() {
            let out = apply(
                &work,
                px.map(|x| x as f32),
                vib,
                sat,
                &VIBSAT_CONSTS_V1,
                &SKIN_BAND_V1,
            );
            let [_, c_cpu, _] = work.lch_from_work(out.map(f64::from));
            max_dc = max_dc.max((got[i] - c_cpu as f32).abs());
        }
        assert!(max_dc <= 1e-5, "vib={vib} sat={sat}: max |ΔC| = {max_dc}");
    }
}
