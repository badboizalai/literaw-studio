//! SPEC-P07 T-P07-05: `color_mega.wgsl` (N11: vibsat → HSL) khớp CPU, gộp khớp tách pass.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16, readback};
use literaw_color::measure::{DeStats, Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS};
use literaw_core::nodes::hsl::{HslParamsGpu, HslResolved, hsl_apply};
use literaw_core::ops::skin::SKIN_BAND_V1;
use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use wgpu::util::DeviceExt;

const MEGA_WGSL: &str = concat!(
    include_str!("../shaders/color/common.wgsl"),
    include_str!("../shaders/color/vibsat.wgsl"),
    include_str!("../shaders/color/oklab.wgsl"),
    include_str!("../shaders/color/hsl.wgsl"),
    include_str!("../shaders/color/color_mega.wgsl"),
);
/// Bề rộng không chia hết cho workgroup 16.
const W: u32 = 100;
const F16_MAX: f32 = 65504.0;

#[test]
fn color_mega_wgsl_validates() {
    let module = naga::front::wgsl::parse_str(MEGA_WGSL).expect("WGSL parse");
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .expect("WGSL validate");
    assert!(module.entry_points.iter().any(|e| e.name == "color_mega"));
}

fn split(v: [f64; 8]) -> [[f32; 4]; 2] {
    std::array::from_fn(|i| std::array::from_fn(|j| v[i * 4 + j] as f32))
}

/// Đóng gói uniform theo contract `hsl_uniforms.wgsl` (D_k theo plan §2.4).
fn uniform(p: &HslResolved) -> HslParamsGpu {
    let b = BandCenters::compute();
    let hue = std::array::from_fn(|k| {
        let gap = if p.h[k] >= 0.0 {
            b.gap_pos[k]
        } else {
            b.gap_neg[k]
        };
        p.h[k] / 100.0 * HSL_CONSTS.hue_frac * gap
    });
    HslParamsGpu {
        centers: split(b.c),
        gap_pos: split(b.gap_pos),
        gap_neg: split(b.gap_neg),
        hue: split(hue),
        sat: split(p.s.map(|v| v / 100.0)),
        lum: split(p.l.map(|v| HSL_CONSTS.lum_ev * v / 100.0)),
        consts: [
            HSL_CONSTS.gate_lo as f32,
            HSL_CONSTS.gate_hi as f32,
            f32::from(u8::from(p.has_bands())),
            f32::from(u8::from(has_vibsat(p))),
        ],
        vibsat: [
            (p.vibrance / 100.0) as f32,
            (p.saturation / 100.0) as f32,
            0.0,
            0.0,
        ],
    }
}

fn has_vibsat(p: &HslResolved) -> bool {
    p.vibrance != 0.0 || p.saturation != 0.0
}

/// (tên, tham số): từng nhánh riêng, cả hai nhánh, mọi slider ở cực trị.
fn cases() -> Vec<(&'static str, HslResolved)> {
    const ZERO: [f64; 8] = [0.0; 8];
    const UP: [f64; 8] = [100.0; 8];
    const DOWN: [f64; 8] = [-100.0; 8];
    const ALT: [f64; 8] = [100.0, -100.0, 100.0, -100.0, 100.0, -100.0, 100.0, -100.0];
    const ORANGE: [f64; 8] = [0.0, -20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    [
        ("vibrance +50", [ZERO; 3], 50.0, 0.0),
        ("vibrance -100, saturation +100", [ZERO; 3], -100.0, 100.0),
        ("saturation -100", [ZERO; 3], 0.0, -100.0),
        ("cam S -20", [ZERO, ORANGE, ZERO], 0.0, 0.0),
        ("8 dải +100", [UP; 3], 0.0, 0.0),
        ("8 dải -100", [DOWN; 3], 0.0, 0.0),
        ("8 dải H +100", [UP, ZERO, ZERO], 0.0, 0.0),
        ("xen kẽ ±100", [ALT; 3], 0.0, 0.0),
        ("AC-P07-01", [ZERO, ORANGE, ZERO], 50.0, 0.0),
        ("vibsat + xen kẽ ±100", [ALT; 3], 100.0, 30.0),
    ]
    .map(|(name, [h, s, l], vibrance, saturation)| {
        let p = HslResolved {
            h,
            s,
            l,
            vibrance,
            saturation,
        };
        (name, p)
    })
    .to_vec()
}

/// G1 tổng hợp: lưới 17³ ở 1× và 8× (HDR), hue wheel OkLCh quanh gate chroma, ramp xám.
fn chart(work: &OklabWork) -> Vec<[f32; 4]> {
    let mut px = Vec::new();
    for scale in [1.0, 8.0] {
        let axis: Vec<f32> = (0..17u8).map(|i| scale * f32::from(i) / 16.0).collect();
        for &r in &axis {
            for &g in &axis {
                px.extend(axis.iter().map(|&b| [r, g, b, 0.0]));
            }
        }
    }
    for l in [0.3, 0.5, 0.7, 0.9] {
        for c in [0.005, 0.015, 0.025, 0.05, 0.1, 0.2] {
            px.extend((0..360).map(|h| {
                let [r, g, b] = work.work_from_lch([l, c, f64::from(h).to_radians()]);
                [r as f32, g as f32, b as f32, 0.0]
            }));
        }
    }
    px.extend((0..=u16::MAX).step_by(64).map(|i| {
        let v = f32::from(i) / 65535.0;
        [v, v, v, 0.0]
    }));
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

/// Tham chiếu CPU: cùng các bước như `HslNode::run_cpu`, kẹp theo tầm binary16 của texture ra.
fn cpu_px(work: &OklabWork, centers: &BandCenters, p: &HslResolved, c: &[f32; 4]) -> [f32; 3] {
    let rgb = [c[0], c[1], c[2]].map(|v| if v.is_finite() { v } else { 0.0 });
    let (vib, sat) = (p.vibrance as i16, p.saturation as i16);
    let v = apply(work, rgb, vib, sat, &VIBSAT_CONSTS_V1, &SKIN_BAND_V1).map(f64::from);
    let out = if p.has_bands() {
        hsl_apply(work, centers, p, v)
    } else {
        v
    };
    out.map(|x| (x as f32).clamp(-F16_MAX, F16_MAX))
}

struct Mega {
    device: wgpu::Device,
    queue: wgpu::Queue,
    module: wgpu::ShaderModule,
    store: wgpu::TextureFormat,
}

impl Mega {
    /// `store`: `Rgba16Float` như pipeline; `Rgba32Float` để đo riêng sai số phép tính.
    fn new(store: wgpu::TextureFormat) -> Option<Self> {
        let (device, queue) = gpu()?;
        let mut src = MEGA_WGSL.to_owned();
        if store == wgpu::TextureFormat::Rgba32Float {
            src = src.replace("<rgba16float, write>", "<rgba32float, write>");
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("color_mega"),
            source: wgpu::ShaderSource::Wgsl(src.into()),
        });
        Some(Self {
            device,
            queue,
            module,
            store,
        })
    }

    /// Chạy lần lượt các pass `(HAS_VIBSAT, HAS_HSL)`; texture trung gian và texture ra là `store`.
    fn run(&self, px: &[[f32; 4]], p: &HslParamsGpu, passes: &[(bool, bool)]) -> Vec<f32> {
        let device = &self.device;
        let size = wgpu::Extent3d {
            width: W,
            height: px.len() as u32 / W,
            depth_or_array_layers: 1,
        };
        let desc = wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // f32 giữ nguyên bit đầu vào giữa CPU và GPU.
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let mut tex = device.create_texture_with_data(
            &self.queue,
            &desc,
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(px),
        );
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(p),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for &(vibsat, hsl) in passes {
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("color_mega"),
                layout: None,
                module: &self.module,
                entry_point: Some("color_mega"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[
                        ("HAS_VIBSAT", f64::from(u8::from(vibsat))),
                        ("HAS_HSL", f64::from(u8::from(hsl))),
                    ],
                    ..Default::default()
                },
                cache: None,
            });
            let out = device.create_texture(&wgpu::TextureDescriptor {
                format: self.store,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                ..desc
            });
            let [src_view, dst_view] =
                [&tex, &out].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
            let io = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&dst_view),
                    },
                ],
            });
            let params = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(1),
                entries: &[wgpu::BindGroupEntry {
                    binding: 4,
                    resource: uniform.as_entire_binding(),
                }],
            });
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &io, &[]);
            pass.set_bind_group(1, &params, &[]);
            pass.dispatch_workgroups(size.width.div_ceil(16), size.height.div_ceil(16), 1);
            drop(pass);
            tex = out;
        }
        self.queue.submit([enc.finish()]);
        if self.store == wgpu::TextureFormat::Rgba32Float {
            readback(device, &self.queue, &tex)
        } else {
            read_f16(device, &self.queue, &tex)
        }
    }
}

fn delta_e(mt: &Mt0, a: &[f32], b: &[f32], stride_b: usize, mask: Option<&[bool]>) -> DeStats {
    let lab = |v: &[f32], n| -> Vec<_> {
        v.chunks_exact(n)
            .map(|c| mt.mt1([c[0], c[1], c[2]]))
            .collect()
    };
    image_stats(&lab(a, 4), &lab(b, stride_b), mask)
}

// TC-INT-PIPE-004 (phần HSL), AC-P07-13: MT-1 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0
#[test]
fn n11_gpu_matches_cpu() {
    let Some(mega) = Mega::new(wgpu::TextureFormat::Rgba16Float) else {
        eprintln!("SKIP n11_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let (work, centers) = (OklabWork::new().expect("oklab"), BandCenters::compute());
    let mt = Mt0::new().expect("mt");
    let px = chart(&work);
    for (name, p) in cases() {
        let got = mega.run(&px, &uniform(&p), &[(has_vibsat(&p), p.has_bands())]);
        let cpu: Vec<f32> = px
            .iter()
            .flat_map(|c| cpu_px(&work, &centers, &p, c))
            .collect();
        let s = delta_e(&mt, &got, &cpu, 3, None);
        eprintln!("GPU vs CPU, {name}: {s:?}");
        assert_eq!(s.count, px.len());
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{name}: {s:?}"
        );
    }
}

// REQ-P07-08, IMP-GPU-008: vibsat + HSL gộp một pass so với hai pass, ΔE00 < 0,05.
// - Trung gian f32: p95 trên toàn chart, max trên màu trong Rec.2020 (ngoài gamut, LMS có thể ≈ 0, ở
//   đó `cbrt` có đạo hàm vô hạn nên pass tách mất chính xác khi đi vòng qua RGB).
// - Trung gian binary16 như pipeline: chỉ mean. Pass tách làm tròn thêm một lần, slider cực trị khuếch
//   đại sai số đó; bản gộp vẫn khớp CPU (`n11_gpu_matches_cpu`). Xem verification.md §6.
#[test]
fn fused_matches_unfused() {
    let mt = Mt0::new().expect("mt");
    let px = chart(&OklabWork::new().expect("oklab"));
    let in_gamut: Vec<bool> = px.iter().map(|c| c.iter().all(|v| *v >= 0.0)).collect();
    for store in [
        wgpu::TextureFormat::Rgba32Float,
        wgpu::TextureFormat::Rgba16Float,
    ] {
        let Some(mega) = Mega::new(store) else {
            eprintln!("SKIP fused_matches_unfused: không có adapter wgpu");
            return;
        };
        for (name, p) in cases() {
            if !(has_vibsat(&p) && p.has_bands()) {
                continue;
            }
            let u = uniform(&p);
            let fused = mega.run(&px, &u, &[(true, true)]);
            let unfused = mega.run(&px, &u, &[(true, false), (false, true)]);
            let all = delta_e(&mt, &fused, &unfused, 4, None);
            let inside = delta_e(&mt, &fused, &unfused, 4, Some(&in_gamut));
            eprintln!("gộp vs tách ({store:?}), {name}: tất cả {all:?}, trong gamut {inside:?}");
            assert!(all.mean < 0.05, "{store:?}, {name}: {all:?}");
            if store == wgpu::TextureFormat::Rgba32Float {
                assert!(all.p95 < 0.05, "{name}: {all:?}");
                assert!(inside.max < 0.05, "{name}: {inside:?}");
            }
        }
    }
}

// TC-INT-PIPE-019 (GPU), AC-P07-11: NaN/±Inf coi = 0; ±2¹⁶, laser, subnormal ⇒ đầu ra hữu hạn
#[test]
fn stress_inputs_stay_finite() {
    let Some(mega) = Mega::new(wgpu::TextureFormat::Rgba16Float) else {
        eprintln!("SKIP stress_inputs_stay_finite: không có adapter wgpu");
        return;
    };
    let vals = [
        0.0,
        1e-40,
        -1e-3,
        1.0,
        65536.0,
        -65536.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut px = Vec::new();
    for r in vals {
        for g in vals {
            px.extend(vals.map(|b| [r, g, b, 0.0]));
        }
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    let clean: Vec<[f32; 4]> = px
        .iter()
        .map(|c| c.map(|v| if v.is_finite() { v } else { 0.0 }))
        .collect();
    for (name, p) in cases() {
        let (u, pass) = (uniform(&p), [(has_vibsat(&p), p.has_bands())]);
        let got = mega.run(&px, &u, &pass);
        // `read_f16` trả Inf/NaN thành số > 65504.
        let bad = px
            .iter()
            .zip(got.chunks_exact(4))
            .find(|(_, o)| o.iter().any(|v| v.abs() > F16_MAX));
        assert!(bad.is_none(), "{name}: {bad:?}");
        assert_eq!(got, mega.run(&clean, &u, &pass), "{name}: NaN/Inf khác 0");
        let black = got.chunks_exact(4).last().expect("pixel");
        assert_eq!(black, [0.0, 0.0, 0.0, 1.0], "{name}: đen tuyệt đối");
    }
}

// REQ-P07-04: chỉ HSL, C ≤ gate_lo ⇒ giữ nguyên bit (đầu vào biểu diễn đúng bằng binary16)
#[test]
fn hsl_keeps_neutrals_bit_exact() {
    let Some(mega) = Mega::new(wgpu::TextureFormat::Rgba16Float) else {
        eprintln!("SKIP hsl_keeps_neutrals_bit_exact: không có adapter wgpu");
        return;
    };
    let px: Vec<[f32; 4]> = (0..W)
        .map(|i| {
            let v = i as f32 / 64.0;
            [v, v, v, 1.0]
        })
        .collect();
    for (name, p) in cases() {
        if !has_vibsat(&p) {
            let got = mega.run(&px, &uniform(&p), &[(false, true)]);
            assert_eq!(got, px.as_flattened(), "{name}");
        }
    }
}
