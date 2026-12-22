//! SPEC-P08 T-P08-05: `skin::protect_weight` (DEC-037), CPU và `color/skin.wgsl`.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::float_cmp,
    clippy::many_single_char_names
)]

use literaw_color::cat::bradford_xy;
use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::{DRT_V1, gpu_params};
use literaw_color::measure::Mt0;
use literaw_color::primaries::{D50_XY, D65_XY, REC2020, mat_inv, mat_mul, mat_vec};
use literaw_color::skin::protect_weight;
use std::future::Future;
use std::task::{Context, Poll, Waker};
use wgpu::util::DeviceExt;

/// Working RGB có Lab D50 `(·, C*, h°)` sau chuẩn hóa Y = 0,18 và độ sáng cảm nhận `lp`.
fn rgb(h: f64, c: f64, lp: f32) -> [f32; 3] {
    let m = mat_mul(
        &bradford_xy(D65_XY, D50_XY).unwrap(),
        &REC2020.rgb_to_xyz().unwrap(),
    );
    let inv = mat_inv(&m).unwrap();
    let white = D50_XY.to_xyz().unwrap();
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let luma = |v: [f64; 3]| 0.2627 * v[0] + 0.6780 * v[1] + 0.0593 * v[2];
    let at = |l: f64| {
        let fy = (l + 16.0) / 116.0;
        let f = [fy + a / 500.0, fy, fy - b / 200.0];
        let xyz = [0, 1, 2].map(|i| {
            let t = f[i].powi(3);
            white[i]
                * if t > 216.0 / 24389.0 {
                    t
                } else {
                    (116.0 * f[i] - 16.0) * 27.0 / 24389.0
                }
        });
        mat_vec(&inv, xyz)
    };
    // L* sao cho luma Rec.2020 = 0,18.
    let (mut lo, mut hi) = (0.0, 100.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if luma(at(mid)) < 0.18 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let k = f64::from(perceptual_luma_inv(&DRT_V1, lp)) / 0.18;
    at(lo).map(|v| (v * k) as f32)
}

fn ss(e0: f32, e1: f32, t: f32) -> f32 {
    let x = ((t - e0) / (e1 - e0)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn w_l(x: [f32; 3]) -> f32 {
    let lp = perceptual_luma(&DRT_V1, x);
    ss(0.05, 0.12, lp) * (1.0 - ss(0.97, 1.0, lp))
}

fn w(x: [f32; 3]) -> f32 {
    protect_weight(x, None)
}

// TC-UNIT-PRF-006: đỉnh, ngoài dải, cổng C*, cổng L_p, mask, đen, không hữu hạn
#[test]
fn peak_outside_and_gates() {
    let peak = rgb(48.0, 20.0, 0.5);
    // Kiểm tra lại hàm dựng: Lab của x̂ đúng (48°, C* 20).
    let y = 0.2627 * peak[0] + 0.6780 * peak[1] + 0.0593 * peak[2];
    let lab = Mt0::new().unwrap().lab(peak, 0.18 / y);
    assert!((lab[1].hypot(lab[2]) - 20.0).abs() < 1e-3, "{lab:?}");
    assert!((lab[2].atan2(lab[1]).to_degrees() - 48.0).abs() < 1e-3);
    assert!((w(peak) - 1.0).abs() < 1e-5, "{}", w(peak));

    for i in 0..720 {
        let h = f64::from(i) * 0.5;
        if !(20.0..=75.0).contains(&h) {
            assert_eq!(w(rgb(h, 20.0, 0.5)), 0.0, "h={h}");
        }
    }
    for c in [0.0, 2.0, 3.99, 60.01, 70.0] {
        assert_eq!(w(rgb(48.0, c, 0.5)), 0.0, "C*={c}");
    }
    assert_eq!(w(rgb(48.0, 20.0, 0.04)), 0.0);
    assert_eq!(protect_weight(peak, Some(0.0)), 0.0);
    assert!((protect_weight(peak, Some(0.25)) - 0.25).abs() < 1e-5);
    assert_eq!(protect_weight(peak, Some(f32::NAN)), 0.0);
    assert!((protect_weight(peak, Some(2.0)) - 1.0).abs() < 1e-5);
    for x in [
        [0.0; 3],
        [1e-7; 3],
        [-1.0; 3],
        [f32::NAN; 3],
        [f32::INFINITY, f32::NEG_INFINITY, f32::NAN],
    ] {
        assert_eq!(w(x), 0.0, "{x:?}");
    }
}

// TC-UNIT-PRF-006: liên tục theo h (bước 0,5°), C* và L_p
#[test]
fn continuity() {
    let mut worst_h = 0.0f32;
    for c in [6.0, 20.0, 30.0, 50.0] {
        for i in 0..720 {
            let at = |i: i32| w(rgb(f64::from(i) * 0.5, c, 0.5));
            worst_h = worst_h.max((at(i) - at(i + 1)).abs());
        }
    }
    eprintln!("max |Δw| per 0.5° = {worst_h}");
    // CHG-0031 (chờ duyệt): AC-P08-06 ghi < 0,02 nhưng raised-cosine của REQ-P08-09 dốc tới
    // π/108 ≈ 0,0291 mỗi 0,5°.
    assert!(worst_h < 0.030, "{worst_h}");

    for i in 0..680 {
        let at = |i: i32| w(rgb(48.0, 2.0 + f64::from(i) * 0.1, 0.5));
        assert!((at(i) - at(i + 1)).abs() < 0.05, "C* step {i}");
    }
    for i in 0..1000 {
        let at = |i: i32| w(rgb(48.0, 20.0, i as f32 / 1000.0));
        assert!((at(i) - at(i + 1)).abs() < 0.06, "L_p step {i}");
    }
}

// TC-UNIT-PRF-006: phơi sáng ×16 chỉ đổi w qua w_L
#[test]
fn exposure_only_moves_luma_gate() {
    for h in [25.0, 48.0, 70.0] {
        for c in [6.0, 20.0, 50.0] {
            let x = rgb(h, c, 0.3);
            let x16 = x.map(|v| v * 16.0);
            assert!((w(x) / w_l(x) - w(x16) / w_l(x16)).abs() < 1e-5, "{h} {c}");
        }
    }
}

const WGSL: &str = concat!(
    include_str!("../../literaw-gpu/shaders/color/common.wgsl"),
    include_str!("../../literaw-gpu/shaders/color/skin.wgsl"),
    "
@group(0) @binding(0) var<uniform> drt: DrtParams;
@group(0) @binding(1) var<storage, read> src: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  let i = id.x;
  if (i < arrayLength(&src)) {
    dst[i] = protect_weight(src[i].rgb, src[i].a, drt);
  }
}
",
);

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

// TC-UNIT-PRF-006: shader parse + validate (chạy cả khi không có adapter)
#[test]
fn wgsl_validates() {
    let module = naga::front::wgsl::parse_str(WGSL).expect("WGSL parse");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("WGSL validate");
}

/// `input`: (r, g, b, mask). `None` khi máy không có adapter.
fn run_gpu(input: &[[f32; 4]]) -> Option<Vec<f32>> {
    use wgpu::BufferUsages as U;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("skin"),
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
    let buffer = |contents: &[u8], usage| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    };
    let params = buffer(bytemuck::cast_slice(&gpu_params(&DRT_V1)), U::UNIFORM);
    let inbuf = buffer(bytemuck::cast_slice(input), U::STORAGE);
    let bytes = (input.len() * 4) as u64;
    let empty = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    let outbuf = empty(U::STORAGE | U::COPY_SRC);
    let readback = empty(U::MAP_READ | U::COPY_DST);
    let entries: Vec<_> = [&params, &inbuf, &outbuf]
        .iter()
        .zip(0..)
        .map(|(b, binding)| wgpu::BindGroupEntry {
            binding,
            resource: b.as_entire_binding(),
        })
        .collect();
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups((input.len() as u32).div_ceil(64), 1, 1);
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
    let view = readback.slice(..).get_mapped_range().expect("mapped");
    Some(bytemuck::cast_slice(&view).to_vec())
}

// TC-UNIT-PRF-006: CPU vs WGSL ≤ 1e-5
#[test]
fn gpu_matches_cpu() {
    let mut input = Vec::new();
    for i in 0..360 {
        for c in [2.0, 4.5, 6.0, 8.0, 20.0, 45.0, 52.0, 59.0, 70.0] {
            for lp in [0.03, 0.08, 0.5, 0.985] {
                let [r, g, b] = rgb(f64::from(i), c, lp);
                input.push([r, g, b, 1.0]);
            }
        }
    }
    // Lưới thô gồm kênh âm, HDR, đen và không hữu hạn; mask ≠ 1.
    let v = [
        -0.1,
        0.0,
        0.01,
        0.18,
        0.4,
        1.0,
        16.0,
        f32::NAN,
        f32::INFINITY,
    ];
    for r in v {
        for g in v {
            for b in v {
                input.push([r, g, b, 0.5]);
            }
        }
    }
    let Some(got) = run_gpu(&input) else {
        eprintln!("SKIP gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    assert_eq!(got.len(), input.len());
    let worst = input
        .iter()
        .zip(&got)
        .fold((0.0f32, [0.0f32; 4]), |m, (p, &g)| {
            let d = (g - protect_weight([p[0], p[1], p[2]], Some(p[3]))).abs();
            if d > m.0 || d.is_nan() { (d, *p) } else { m }
        });
    eprintln!("skin parity max|Δ| {:e} at {:?}", worst.0, worst.1);
    assert!(worst.0 <= 1e-5, "max|Δ| {:e} at {:?}", worst.0, worst.1);
}
