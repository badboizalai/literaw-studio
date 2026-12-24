//! SPEC-P07 T-P07-09: N12 trong `color_mega.wgsl` khớp CPU, chuỗi curve + HSL + grading, banding.

#![allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

mod demosaic_util;

use demosaic_util::{gpu, read_f16, readback};
use literaw_color::curvespace::{decode, encode};
use literaw_color::drt::{DRT_V1, inverse};
use literaw_color::measure::{DeStats, Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, LUT_SIZE, lut_lookup};
use literaw_core::nodes::grading::masks::GRADING_CONSTS;
use literaw_core::nodes::grading::{GradingParamsGpu, GradingResolved};
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS};
use literaw_core::nodes::hsl::{HslParamsGpu, HslResolved, hsl_apply};
use literaw_core::params::{Curve, Grading, Wheel};
use literaw_gpu::megapass::MegaPass;
use wgpu::util::DeviceExt;

/// Bề rộng không chia hết cho workgroup 16.
const W: u32 = 100;
const F16_MAX: f32 = 65504.0;
const F16: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const F32: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

type Lut = [f32; 3 * LUT_SIZE];

/// Bánh xe (h, s, l) theo thứ tự shadows, mids, highlights, global.
fn grading(wheels: [(i16, i16, i16); 4], blending: i16, balance: i16) -> Grading {
    let [shadows, mids, highlights, global] = wheels.map(|(h, s, l)| Wheel { h, s, l });
    Grading {
        shadows,
        mids,
        highlights,
        global,
        blending,
        balance,
    }
}

fn cases() -> Vec<(&'static str, Grading)> {
    const OFF: (i16, i16, i16) = (0, 0, 0);
    vec![
        (
            "teal & orange",
            grading([(200, 40, -10), OFF, (35, 35, 10), OFF], 50, 0),
        ),
        (
            "chỉ tint ±100",
            grading([(210, 100, 0), (120, 100, 0), (30, 100, 0), OFF], 100, -100),
        ),
        (
            "chỉ lum",
            grading([(0, 0, 100), (0, 0, -100), (0, 0, 100), (0, 0, 30)], 0, 100),
        ),
        (
            "đủ 4 bánh xe",
            grading(
                [(250, 60, 20), (90, 40, -30), (40, 70, 40), (330, 30, -20)],
                25,
                40,
            ),
        ),
    ]
}

/// Đóng gói uniform theo contract `hsl_uniforms.wgsl`.
fn gp(g: &Grading) -> GradingParamsGpu {
    let r = GradingResolved::from_params(g);
    let k = GRADING_CONSTS;
    let tint = r.tint.map(|t| t.map(|v| (k.kappa * v) as f32));
    let pivot = 0.5 - 0.25 * f64::from(g.balance) / 100.0;
    let y_max = DRT_V1.y_max as f32;
    GradingParamsGpu {
        tint_sm: [tint[0][0], tint[0][1], tint[1][0], tint[1][1]],
        tint_hg: [tint[2][0], tint[2][1], tint[3][0], tint[3][1]],
        lum: r.lum.map(|v| (k.lum_ev * v) as f32),
        masks: [
            (0.6 * pivot) as f32,
            (pivot + 0.4 * (1.0 - pivot)) as f32,
            (k.tau_min + k.tau_span * f64::from(g.blending) / 100.0) as f32,
            f32::from(u8::from(!r.is_identity())),
        ],
        lp: [y_max, inverse([y_max; 3], &DRT_V1)[0], 0.0, 0.0],
        pad: [0.0; 4],
    }
}

fn hsl() -> HslResolved {
    const ALT: [f64; 8] = [40.0, -40.0, 30.0, -30.0, 40.0, -40.0, 30.0, -30.0];
    HslResolved {
        h: ALT,
        s: ALT,
        l: ALT,
        vibrance: 0.0,
        saturation: 0.0,
    }
}

fn hp(p: &HslResolved) -> HslParamsGpu {
    let b = BandCenters::compute();
    let split = |v: [f64; 8]| -> [[f32; 4]; 2] {
        std::array::from_fn(|i| std::array::from_fn(|j| v[i * 4 + j] as f32))
    };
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
            1.0,
            0.0,
        ],
        vibsat: [0.0; 4],
    }
}

fn curve() -> Box<Lut> {
    let mut c = Curve::default();
    c.parametric.shadows = 60;
    c.parametric.highlights = -60;
    c.lift_blacks = 30;
    CurveResolved::from_params(&c, &CURVE_CONSTS).bake()
}

/// G1 tổng hợp: lưới 17³ ở 1× và 8× (HDR), ramp xám log 2⁻¹⁶…2¹⁶, kênh âm nhỏ.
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
        let e = (32.0 * v - 16.0).exp2();
        px.push([e, e, e, 1.0]);
        px.push([v, -0.02 * v, 0.3, 1.0]);
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    px
}

/// Một pass: (curve, HSL, grading); `None` ⇒ node đó tắt.
type Pass<'a> = (
    Option<&'a Lut>,
    Option<&'a HslParamsGpu>,
    Option<&'a GradingParamsGpu>,
);

struct Mega {
    device: wgpu::Device,
    queue: wgpu::Queue,
    host: MegaPass,
}

impl Mega {
    fn new(store: wgpu::TextureFormat) -> Option<Self> {
        let Some((device, queue)) = gpu() else {
            eprintln!("SKIP grading_parity: không có adapter wgpu");
            return None;
        };
        let host = MegaPass::new(&device, &queue, store);
        Some(Self {
            device,
            queue,
            host,
        })
    }

    fn run(&mut self, px: &[[f32; 4]], passes: &[Pass<'_>]) -> Vec<f32> {
        let device = &self.device;
        let mut tex = device.create_texture_with_data(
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
        );
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for &(curve, hsl, grading) in passes {
            self.host.set_grading(grading.map(bytemuck::cast_ref));
            let hsl = hsl.map(bytemuck::cast_ref);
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

/// Tham chiếu CPU theo thứ tự N09 → N11 → N12.
fn cpu_image(
    px: &[[f32; 4]],
    lut: Option<&Lut>,
    hsl: Option<&HslResolved>,
    grade: &Grading,
) -> Vec<f32> {
    let work = OklabWork::new().expect("oklab");
    let centers = BandCenters::compute();
    let grade = GradingResolved::from_params(grade);
    px.iter()
        .flat_map(|p| {
            let mut x = [p[0], p[1], p[2]];
            if let Some(lut) = lut {
                let (q, res) = encode(&DRT_V1, x);
                let q = std::array::from_fn(|c| lut_lookup(lut, c, q[c]));
                x = decode(&DRT_V1, q, res).0;
            }
            let mut v = x.map(f64::from);
            if let Some(p) = hsl {
                v = hsl_apply(&work, &centers, p, v);
            }
            let out = grade.apply(&work, &GRADING_CONSTS, v);
            let [red, green, blue] = out.map(|v| (v as f32).clamp(-F16_MAX, F16_MAX));
            [red, green, blue, 1.0]
        })
        .collect()
}

fn delta_e(mt: &Mt0, a: &[f32], b: &[f32]) -> DeStats {
    let lab = |v: &[f32]| -> Vec<_> {
        v.chunks_exact(4)
            .map(|c| mt.mt1([c[0], c[1], c[2]]))
            .collect()
    };
    image_stats(&lab(a), &lab(b), None)
}

// TC-INT-PIPE-004 (phần grading), AC-P07-13: MT-1 mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0
#[test]
fn n12_gpu_matches_cpu() {
    let Some(mut mega) = Mega::new(F16) else {
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px = chart();
    for (name, g) in cases() {
        let got = mega.run(&px, &[(None, None, Some(&gp(&g)))]);
        let s = delta_e(&mt, &got, &cpu_image(&px, None, None, &g));
        eprintln!("GPU vs CPU, {name}: {s:?}");
        assert_eq!(s.count, px.len());
        assert!(
            s.mean <= 0.1 && s.p95 <= 0.5 && s.max <= 1.0,
            "{name}: {s:?}"
        );
    }
}

// TC-INT-PIPE-004, AC-P07-13: chuỗi curve + HSL + grading mean ≤ 0,3, p95 ≤ 0,8; gộp khớp tách pass
#[test]
fn full_chain_matches_cpu_and_unfused() {
    let Some(mut mega) = Mega::new(F16) else {
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px = chart();
    let (lut, hsl) = (curve(), hsl());
    let h = hp(&hsl);
    for (name, g) in cases() {
        let u = gp(&g);
        let got = mega.run(&px, &[(Some(&lut), Some(&h), Some(&u))]);
        let s = delta_e(&mt, &got, &cpu_image(&px, Some(&lut), Some(&hsl), &g));
        eprintln!("chuỗi GPU vs CPU, {name}: {s:?}");
        assert!(s.mean <= 0.3 && s.p95 <= 0.8, "{name}: {s:?}");
        let split = mega.run(
            &px,
            &[
                (Some(&lut), None, None),
                (None, Some(&h), None),
                (None, None, Some(&u)),
            ],
        );
        let s = delta_e(&mt, &got, &split);
        eprintln!("gộp vs tách, {name}: {s:?}");
        assert!(s.mean < 0.05, "{name}: {s:?}");
    }
}

// TC-GOLD-CG-001, AC-P07-10: ramp 16-bit, blending 0 — không bước ΔL* > 0,5 giữa pixel kề
#[test]
fn gradient_has_no_banding() {
    let Some(mut mega) = Mega::new(F16) else {
        return;
    };
    let mt = Mt0::new().expect("mt");
    let px: Vec<[f32; 4]> = (0..65536usize.next_multiple_of(W as usize))
        .map(|i| {
            let v = (20.0 * i.min(65535) as f32 / 65535.0 - 12.0).exp2();
            [v, v, v, 1.0]
        })
        .collect();
    for balance in [-100, 0, 100] {
        for l in [[100, -100, 100], [-100, 100, -100]] {
            let g = grading(
                [
                    (210, 100, l[0]),
                    (90, 100, l[1]),
                    (30, 100, l[2]),
                    (0, 0, 0),
                ],
                0,
                balance,
            );
            let got = mega.run(&px, &[(None, None, Some(&gp(&g)))]);
            let lstar: Vec<_> = got
                .chunks_exact(4)
                .map(|c| mt.mt1([c[0], c[1], c[2]])[0])
                .collect();
            let step = lstar
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, |a, b| if b > a { b } else { a });
            eprintln!("banding β={balance} l={l:?}: max ΔL* {step}");
            assert!(step <= 0.5, "β={balance} l={l:?}: ΔL* {step}");
        }
    }
}

// REQ-P07-08: grading trung tính (`None` hoặc has_grading = 0) ⇒ giữ nguyên bit; NaN/Inf coi = 0
#[test]
fn neutral_is_bit_exact_and_stress_is_finite() {
    let Some(mut mega) = Mega::new(F32) else {
        return;
    };
    let px: Vec<[f32; 4]> = (0..W)
        .map(|i| {
            let v = i as f32 / 64.0;
            [v, 0.5 * v, -0.01 * v, 1.0]
        })
        .collect();
    let off = gp(&Grading::default());
    for pass in [(None, None, None), (None, None, Some(&off))] {
        assert_eq!(mega.run(&px, &[pass]), px.as_flattened());
    }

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
            px.extend(vals.map(|b| [r, g, b, 1.0]));
        }
    }
    px.resize(px.len().next_multiple_of(W as usize), [0.0; 4]);
    let clean: Vec<[f32; 4]> = px
        .iter()
        .map(|c| c.map(|v| if v.is_finite() { v } else { 0.0 }))
        .collect();
    for (name, g) in cases() {
        let u = gp(&g);
        let got = mega.run(&px, &[(None, None, Some(&u))]);
        assert!(got.iter().all(|v| v.is_finite()), "{name}");
        assert_eq!(
            got,
            mega.run(&clean, &[(None, None, Some(&u))]),
            "{name}: NaN/Inf khác 0"
        );
    }
}
