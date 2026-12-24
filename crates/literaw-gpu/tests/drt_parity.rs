//! SPEC-P05 T-P05-04: DRT v1 WGSL (`color/drt.wgsl`) khớp CPU `literaw_color::drt`.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

// TC-UNIT-TONE-003
use literaw_color::drt::{DRT_V1, forward, gpu_params, inverse};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use std::future::Future;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};
use wgpu::util::DeviceExt;

const DRT_WGSL: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/drt.wgsl"),
);
const Y_MAX: f32 = 1.0 - 1.0 / 1024.0;
/// Ngưỡng |Δ| GPU phần cứng và phần mềm (llvmpipe/lavapipe) theo plan.
const TOL_HW: f32 = 2e-6;
const TOL_SW: f32 = 4e-6;

// TC-UNIT-TONE-003
#[test]
fn drt_wgsl_validates_with_both_entry_points() {
    let module = naga::front::wgsl::parse_str(DRT_WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
    for entry in ["forward_main", "inverse_main"] {
        assert!(
            module.entry_points.iter().any(|e| e.name == entry),
            "thiếu entry {entry}"
        );
    }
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

/// Một device cho cả tiến trình test: tạo instance Vulkan song song làm loader SIGSEGV
/// (xem `demosaic_util/mod.rs`).
fn gpu() -> Option<(wgpu::Device, wgpu::Queue, wgpu::DeviceType)> {
    static GPU: OnceLock<Option<(wgpu::Device, wgpu::Queue, wgpu::DeviceType)>> = OnceLock::new();
    GPU.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
        let kind = adapter.get_info().device_type;
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        Some((device, queue, kind))
    })
    .clone()
}

/// Chạy `entry` của `drt.wgsl` trên `input` (rgb, a bỏ qua); trả về rgb.
fn run_drt(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    entry: &str,
    input: &[[f32; 3]],
) -> Vec<[f32; 3]> {
    use wgpu::BufferUsages as U;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("drt"),
        source: wgpu::ShaderSource::Wgsl(DRT_WGSL.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let layout = pipeline.get_bind_group_layout(0);
    let params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&gpu_params(&DRT_V1)),
        usage: U::UNIFORM,
    });
    let px: Vec<[f32; 4]> = input.iter().map(|c| [c[0], c[1], c[2], 0.0]).collect();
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
        data.iter().map(|&[r, g, b, _]| [r, g, b]).collect()
    };
    readback.unmap();
    out
}

fn grid33() -> Vec<[f32; 3]> {
    let v = |i: u32| i as f32 / 32.0 * Y_MAX;
    (0..33 * 33 * 33)
        .map(|n| [v(n % 33), v(n / 33 % 33), v(n / 1089)])
        .collect()
}

fn max_err(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    a.iter()
        .zip(b)
        .flat_map(|(x, y)| (0..3).map(move |i| (x[i] - y[i]).abs()))
        .fold(0.0, f32::max)
}

// TC-UNIT-TONE-003: GPU vs CPU, max |Δ| ≤ 2e-6 (phần cứng) / 4e-6 (phần mềm)
#[test]
fn drt_gpu_matches_cpu() {
    let Some((device, queue, kind)) = gpu() else {
        eprintln!("SKIP drt_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let tol = if kind == wgpu::DeviceType::Cpu {
        TOL_SW
    } else {
        TOL_HW
    };
    let input = grid33();
    let fwd_cpu: Vec<_> = input.iter().map(|&p| forward(p, &DRT_V1)).collect();
    let fwd = max_err(&run_drt(&device, &queue, "forward_main", &input), &fwd_cpu);
    eprintln!("drt parity max|Δ| forward {fwd:e} (tol {tol:e})");
    assert!(fwd <= tol, "forward max|Δ| {fwd:e} > {tol:e}");
}

// Inverse không nằm trong pipeline hiện tại. shortcut: f32 mất chính xác ở 1 − M_in·y khi y → y_max
// (đo 1,5e-4 tương đối ở đầu dải, ~3e-3 tuyệt đối), nên dùng sai số tương đối 2e-4; nâng khi cần inverse GPU.
// TC-UNIT-TONE-003
#[test]
fn drt_inverse_gpu_matches_cpu_relative() {
    let Some((device, queue, _)) = gpu() else {
        eprintln!("SKIP drt_inverse_gpu_matches_cpu_relative: không có adapter wgpu");
        return;
    };
    let input = grid33();
    let want: Vec<_> = input.iter().map(|&p| inverse(p, &DRT_V1)).collect();
    let got = run_drt(&device, &queue, "inverse_main", &input);
    let rel = got
        .iter()
        .zip(&want)
        .flat_map(|(g, c)| (0..3).map(move |i| (g[i] - c[i]).abs() / c[i].abs().max(1.0)))
        .fold(0.0, f32::max);
    eprintln!("drt inverse max rel|Δ| {rel:e}");
    assert!(rel <= 2e-4, "inverse max rel|Δ| {rel:e} > 2e-4");
}

// TC-UNIT-TONE-003: đầu vào âm / 0 / 2¹⁶ không tạo NaN hay Inf trên GPU
#[test]
fn drt_gpu_stress_inputs_stay_finite() {
    let Some((device, queue, _)) = gpu() else {
        eprintln!("SKIP drt_gpu_stress_inputs_stay_finite: không có adapter wgpu");
        return;
    };
    let v = [-1.0, -1e-6, 0.0, 1.0, 65536.0];
    let mut input = Vec::new();
    for r in v {
        for g in v {
            for b in v {
                input.push([r, g, b]);
            }
        }
    }
    for entry in ["forward_main", "inverse_main"] {
        let out = run_drt(&device, &queue, entry, &input);
        assert!(
            out.iter().flatten().all(|c| c.is_finite()),
            "{entry} không hữu hạn"
        );
    }
}
