//! SPEC-P06 T-P06-07: N09 trong `color_mega.wgsl` khớp CPU; gộp khớp pass riêng trước N10.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16, readback};
use literaw_color::curvespace::{decode, encode, perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_color::measure::{DeStats, Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, LUT_SIZE, lut_lookup};
use literaw_core::nodes::hsl::HslParamsGpu;
use literaw_core::nodes::hsl::bands::HSL_CONSTS;
use literaw_core::ops::skin::SKIN_BAND_V1;
use literaw_core::ops::vibsat::{VIBSAT_CONSTS_V1, apply};
use literaw_core::params::{Curve, CurvePoints};
use literaw_gpu::megapass::{MEGA_WGSL, MegaPass};
use wgpu::util::DeviceExt;

/// Bề rộng không chia hết cho workgroup 16.
const W: u32 = 100;
const F16_MAX: f32 = 65504.0;
const F16: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const F32: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

type Lut = [f32; 3 * LUT_SIZE];
/// (vibrance, saturation) của N11.
type VibSat = (i16, i16);

fn pts255(p: &[(u8, u8)]) -> CurvePoints {
    p.iter()
        .map(|&(x, y)| [f32::from(x) / 255.0, f32::from(y) / 255.0])
        .collect()
}

fn cases() -> Vec<(&'static str, Curve)> {
    let base = Curve::default;
    let mut parametric = base();
    parametric.parametric.shadows = 100;
    parametric.parametric.highlights = -100;
    let mut all = Curve {
        rgb: pts255(&[(0, 0), (64, 48), (128, 132), (192, 212), (255, 255)]),
        r: pts255(&[(0, 8), (128, 136), (255, 250)]),
        b: pts255(&[(0, 20), (128, 122), (255, 235)]),
        lift_blacks: 40,
        ..base()
    };
    all.parametric.highlights = -60;
    all.parametric.shadows = 60;
    vec![
        (
            "vn-kem-01",
            Curve {
                rgb: pts255(&[(0, 15), (64, 70), (192, 200), (255, 250)]),
                ..base()
            },
        ),
        (
            "S mạnh",
            Curve {
                rgb: pts255(&[(0, 0), (64, 30), (192, 225), (255, 255)]),
                ..base()
            },
        ),
        (
            "chỉ kênh R",
            Curve {
                r: vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]],
                ..base()
            },
        ),
        (
            "B fade xanh",
            Curve {
                b: pts255(&[(0, 30), (128, 128), (255, 225)]),
                ..base()
            },
        ),
        (
            "fade 100",
            Curve {
                lift_blacks: 100,
                ..base()
            },
        ),
        ("parametric ±100", parametric),
        (
            "đảo ngược",
            Curve {
                rgb: vec![[0.0, 1.0], [1.0, 0.0]],
                ..base()
            },
        ),
        ("đủ thành phần", all),
    ]
}

fn bake(c: &Curve) -> Box<Lut> {
    CurveResolved::from_params(c, &CURVE_CONSTS).bake()
}

/// G1 tổng hợp: lưới 17³ ở 1× và 8× (HDR), kênh âm nhỏ, ramp xám, ramp log tới 2¹⁶.
fn chart() -> Vec<[f32; 4]> {
    let mut px = Vec::new();
    for scale in [1.0, 8.0] {
        let axis: Vec<f32> = (0..17u8).map(|i| scale * f32::from(i) / 16.0).collect();
        for &r in &axis {
            for &g in &axis {
                px.extend(axis.iter().map(|&b| [r, g, b, 1.0]));
            }
        }
    }
    for i in 0..=1000u16 {
        let v = f32::from(i) / 1000.0;
        px.push([v, v, v, 1.0]);
        px.push([v, -0.02 * v, 0.3, 1.0]);
        let e = (32.0 * v - 16.0).exp2();
        px.push([e, e, e, 1.0]);
        px.push([e, 0.5 * e, 0.1 * e, 1.0]);
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

/// Tham chiếu CPU: cùng các bước như `CurveNode::run_cpu` rồi vibsat của N11.
fn cpu_px(work: &OklabWork, lut: &Lut, vibsat: Option<VibSat>, p: &[f32; 4]) -> [f32; 3] {
    let (q, res) = encode(&DRT_V1, [p[0], p[1], p[2]]);
    let q = std::array::from_fn(|c| lut_lookup(lut, c, q[c]));
    let mut x = decode(&DRT_V1, q, res).0;
    if let Some((vib, sat)) = vibsat {
        x = apply(work, x, vib, sat, &VIBSAT_CONSTS_V1, &SKIN_BAND_V1);
    }
    x.map(|v| v.clamp(-F16_MAX, F16_MAX))
}

fn n11(vibsat: VibSat) -> HslParamsGpu {
    let mut p: HslParamsGpu = bytemuck::Zeroable::zeroed();
    p.consts = [
        HSL_CONSTS.gate_lo as f32,
        HSL_CONSTS.gate_hi as f32,
        0.0,
        1.0,
    ];
    p.vibsat[0] = f32::from(vibsat.0) / 100.0;
    p.vibsat[1] = f32::from(vibsat.1) / 100.0;
    p
}

struct Mega {
    device: wgpu::Device,
    queue: wgpu::Queue,
    host: MegaPass,
}

impl Mega {
    /// `store`: `Rgba16Float` như pipeline; `Rgba32Float` để đo riêng sai số phép tính.
    fn new(store: wgpu::TextureFormat) -> Option<Self> {
        let (device, queue) = gpu()?;
        let host = MegaPass::new(&device, &queue, store);
        Some(Self {
            device,
            queue,
            host,
        })
    }

    fn source(&self, px: &[[f32; 4]]) -> wgpu::Texture {
        self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: W,
                    height: px.len() as u32 / W,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // f32 giữ nguyên bit đầu vào giữa CPU và GPU.
                format: F32,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(px),
        )
    }

    /// Chạy lần lượt các pass (N09, N11); `None` ⇒ node đó tắt trong pass.
    fn run(&mut self, px: &[[f32; 4]], passes: &[(Option<&Lut>, Option<VibSat>)]) -> Vec<f32> {
        let mut tex = self.source(px);
        let device = &self.device;
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for &(curve, vibsat) in passes {
            let hsl = vibsat.map(n11);
            let hsl = hsl.as_ref().map(bytemuck::cast_ref);
            tex = self.host.encode(device, &mut enc, &tex, curve, hsl, None);
        }
        self.queue.submit([enc.finish()]);
        if tex.format() == F32 {
            readback(device, &self.queue, &tex)
        } else {
            read_f16(device, &self.queue, &tex)
        }
    }
}

fn delta_e(mt: &Mt0, a: &[f32], b: &[f32]) -> DeStats {
    let lab = |v: &[f32]| -> Vec<_> {
        v.chunks_exact(4)
            .map(|c| mt.mt1([c[0], c[1], c[2]]))
            .collect()
    };
    image_stats(&lab(a), &lab(b), None)
}

fn cpu_image(px: &[[f32; 4]], lut: &Lut, vibsat: Option<VibSat>) -> Vec<f32> {
    let work = OklabWork::new().expect("oklab");
    px.iter()
        .flat_map(|p| {
            let [r, g, b] = cpu_px(&work, lut, vibsat, p);
            [r, g, b, 1.0]
        })
        .collect()
}

// TC-INT-PIPE-004 (phần curve), AC-P06-11: MT-1 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0
#[test]
fn n09_gpu_matches_cpu() {
    let Some(mut mega) = Mega::new(F16) else {
        eprintln!("SKIP n09_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px = chart();
    for (name, c) in cases() {
        let lut = bake(&c);
        let got = mega.run(&px, &[(Some(&lut), None)]);
        let s = delta_e(&mt, &got, &cpu_image(&px, &lut, None));
        eprintln!("GPU vs CPU, {name}: {s:?}");
        assert_eq!(s.count, px.len());
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{name}: {s:?}"
        );
    }
}

// TC-INT-PIPE-004, REQ-P06-13: chuỗi curve + N11 mean ≤ 0,3, p95 ≤ 0,8 (grading: T-P07-09)
#[test]
fn curve_then_vibsat_matches_cpu() {
    let Some(mut mega) = Mega::new(F16) else {
        eprintln!("SKIP curve_then_vibsat_matches_cpu: không có adapter wgpu");
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px = chart();
    for (name, c) in cases() {
        let lut = bake(&c);
        let vibsat = Some((50, 20));
        let got = mega.run(&px, &[(Some(&lut), vibsat)]);
        let s = delta_e(&mt, &got, &cpu_image(&px, &lut, vibsat));
        eprintln!("chuỗi GPU vs CPU, {name}: {s:?}");
        assert!(s.mean <= 0.3 && s.p95 <= 0.8, "{name}: {s:?}");
    }
}

// IMP-GPU-008: N09 + N11 gộp một pass so với N09 pass riêng (đường đi khi N10/N10D bật), ΔE00 < 0,05.
// Trung gian f32: max. Binary16: chỉ mean, vì pass tách làm tròn thêm một lần (như `hsl_parity`, xem
// verification.md §6).
#[test]
fn fused_matches_unfused() {
    let mt = Mt0::new().expect("mt");
    let px = chart();
    for store in [F32, F16] {
        let Some(mut mega) = Mega::new(store) else {
            eprintln!("SKIP fused_matches_unfused: không có adapter wgpu");
            return;
        };
        for (name, c) in cases() {
            let lut = bake(&c);
            let vibsat = Some((50, 20));
            let fused = mega.run(&px, &[(Some(&lut), vibsat)]);
            let unfused = mega.run(&px, &[(Some(&lut), None), (None, vibsat)]);
            let s = delta_e(&mt, &fused, &unfused);
            eprintln!("gộp vs tách ({store:?}), {name}: {s:?}");
            assert!(s.mean < 0.05, "{store:?}, {name}: {s:?}");
            assert!(store == F16 || s.max < 0.05, "{name}: {s:?}");
        }
    }
}

// AC-P06-08, REQ-P06-10: N09 trung tính (`None`) ⇒ giữ nguyên bit
#[test]
fn neutral_is_bit_exact() {
    let Some(mut mega) = Mega::new(F32) else {
        eprintln!("SKIP neutral_is_bit_exact: không có adapter wgpu");
        return;
    };
    let px: Vec<[f32; 4]> = (0..W)
        .map(|i| {
            let v = i as f32 / 64.0;
            [v, 0.5 * v, -0.01 * v, 1.0]
        })
        .collect();
    assert_eq!(mega.run(&px, &[(None, None)]), px.as_flattened());
}

// TC-INT-PIPE-019 (N09), REQ-P06-14: NaN/±Inf coi = 0; [−2¹⁶, 2²⁰] ⇒ đầu ra hữu hạn
#[test]
fn stress_inputs_stay_finite() {
    let Some(mut mega) = Mega::new(F32) else {
        eprintln!("SKIP stress_inputs_stay_finite: không có adapter wgpu");
        return;
    };
    let vals = [
        0.0,
        1e-40,
        -1e-3,
        1.0,
        65536.0,
        1_048_576.0,
        -65536.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut px = Vec::new();
    for r in vals {
        for g in vals {
            px.extend(vals.map(|b| [r, g, b, 1.0]));
        }
    }
    let clean: Vec<[f32; 4]> = px
        .iter()
        .map(|c| c.map(|v| if v.is_finite() { v } else { 0.0 }))
        .collect();
    for (name, c) in cases() {
        let lut = bake(&c);
        let pass = [(Some(&*lut), None)];
        let got = mega.run(&px, &pass);
        assert!(got.iter().all(|v| v.is_finite()), "{name}");
        assert_eq!(got, mega.run(&clean, &pass), "{name}: NaN/Inf khác 0");
    }
}

// REQ-P06-02: `perceptual_luma` / `perceptual_luma_inv` WGSL (dùng ở P07, P09) khớp CPU ≤ 1e-5
#[test]
fn perceptual_luma_matches_cpu() {
    let Some(mega) = Mega::new(F32) else {
        eprintln!("SKIP perceptual_luma_matches_cpu: không có adapter wgpu");
        return;
    };
    let (device, queue) = (&mega.device, &mega.queue);
    // `e.a` = p cho hàm nghịch đảo; v_max = Ψ⁻¹(1).
    let wgsl = MEGA_WGSL.replace("<rgba16float, write>", "<rgba32float, write>")
        + "
@compute @workgroup_size(16, 16, 1)
fn probe(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) { return; }
  let e = textureLoad(src, id.xy, 0);
  let y_max = drt.misc.y;
  let l = perceptual_luma(e.rgb, drt, y_max, perceptual_luma_inv(1.0, drt, y_max));
  textureStore(dst, id.xy, vec4<f32>(l, perceptual_luma_inv(e.a, drt, y_max), 0.0, 0.0));
}
";
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("luma probe"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("luma probe"),
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let mut px = chart();
    px[0] = [f32::NAN, 0.5, f32::INFINITY, 0.0];
    px[1] = [1e6, 1e6, 1e6, 1.0];
    let n = px.len() as f32;
    for (i, p) in px.iter_mut().enumerate() {
        p[3] = i as f32 / (n - 1.0);
    }
    let src = mega.source(&px);
    let dst = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: src.size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: F32,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let drt = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&literaw_color::drt::gpu_params(&DRT_V1)),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let views = [&src, &dst].map(|t| t.create_view(&wgpu::TextureViewDescriptor::default()));
    let bind = |group, resources: &[wgpu::BindingResource<'_>]| {
        let entries: Vec<_> = (0..)
            .zip(resources)
            .map(|(binding, r)| wgpu::BindGroupEntry {
                binding,
                resource: r.clone(),
            })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(group),
            entries: &entries,
        })
    };
    let io = bind(0, &views.each_ref().map(wgpu::BindingResource::TextureView));
    let params = bind(1, &[drt.as_entire_binding()]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &io, &[]);
    pass.set_bind_group(1, &params, &[]);
    pass.dispatch_workgroups(src.width().div_ceil(16), src.height().div_ceil(16), 1);
    drop(pass);
    queue.submit([enc.finish()]);

    let (mut worst, mut worst_inv) = (0.0f32, 0.0f32);
    for (p, g) in px.iter().zip(readback(device, queue, &dst).chunks_exact(4)) {
        let d = (perceptual_luma(&DRT_V1, [p[0], p[1], p[2]]) - g[0]).abs();
        assert!(d <= 1e-5, "{p:?}: Ψ GPU {}, lệch {d:e}", g[0]);
        // So ở miền Ψ: Ψ⁻¹ khuếch đại sai số làm tròn f32 khi p → 1.
        let [want, got] =
            [perceptual_luma_inv(&DRT_V1, p[3]), g[1]].map(|y| perceptual_luma(&DRT_V1, [y; 3]));
        let di = (want - got).abs();
        assert!(di <= 1e-5, "p = {}: Ψ⁻¹ GPU {}, lệch {di:e}", p[3], g[1]);
        (worst, worst_inv) = (worst.max(d), worst_inv.max(di));
    }
    eprintln!("Ψ max|Δ| {worst:e}, Ψ⁻¹ max|Δ| {worst_inv:e}");
}
