//! SPEC-P06 T-P06-11 — golden curve (N09): TC-GOLD-CRV-001…003 trên chart G1 tổng hợp.
//! Baseline: `testdata/golden/curve/manifest.json` (chờ Imaging ký; không sinh lại để ép xanh).
// shortcut: chỉ G1 tổng hợp; thêm G2 (10 RAW) khi testdata có bộ ảnh đã cấp phép.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names
)]

#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::sync::Arc;

use literaw_color::curvespace::{decode, encode};
use literaw_color::drt::{self, DRT_V1};
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_core::graph::{CacheEntry, CachePayload, NodeExec, NodeId, NodeInput, Quality, Roi};
use literaw_core::nodes::curve::node::CurveNode;
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, lut_lookup};
use literaw_core::params::{Curve, DevelopParams, SourceKind};
use literaw_gpu::megapass::MegaPass;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use wgpu::util::DeviceExt;

/// Cạnh chart (px).
const N: u32 = 16;
const F16_MAX: f32 = 65504.0;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../testdata/golden/curve/manifest.json"))
        .expect("manifest")
}

fn recipes(m: &Value) -> Vec<(&str, Curve, &Value)> {
    m["R30_curve"]
        .as_array()
        .expect("R30_curve")
        .iter()
        .map(|c| {
            let curve = serde_json::from_value(c["curve"].clone()).expect("curve");
            (c["id"].as_str().expect("id"), curve, &c["lab"])
        })
        .collect()
}

fn gate(m: &Value, set: &str, key: &str) -> f64 {
    m["gate"][set][key].as_f64().expect("gate")
}

/// G1: 4 hàng ramp xám, 4 hàng hue/chroma, 4 hàng HDR tới 2^16, 4 hàng stress (âm, 0, NaN, Inf).
fn chart() -> Vec<[f32; 3]> {
    let t = |i: u32| i as f32 / 63.0;
    let mut px: Vec<[f32; 3]> = (0..64).map(|i| [t(i); 3]).collect();
    px.extend((0..64u32).map(|i| {
        let h = (i % 16) as f32 / 16.0 * std::f32::consts::TAU;
        let level = [0.05, 0.18, 0.5, 1.0][(i / 16) as usize];
        [0.0, 1.0, 2.0].map(|c| level * (1.0 + 0.8 * (h - c * std::f32::consts::TAU / 3.0).cos()))
    }));
    px.extend((0..64).map(|i| [(32.0 * t(i) - 16.0).exp2(); 3]));
    let odd = [
        0.0,
        -0.001,
        -0.02,
        1.0,
        65536.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    px.extend((0..64).map(|i| [odd[i / 8], odd[i % 8], 0.3]));
    px
}

fn render(curve: &Curve, level: u8, quality: Quality) -> Vec<[f32; 3]> {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.curve = curve.clone();
    let data: Arc<[f32]> = chart().as_flattened().into();
    let input = Arc::new(CacheEntry::new(
        CachePayload::Cpu(data),
        0,
        NodeId("N10"),
        level,
        String::new(),
    ));
    let out = CurveNode
        .run_cpu(
            &p,
            NodeInput {
                inputs: &[input],
                roi: Roi {
                    x: 0,
                    y: 0,
                    w: N,
                    h: N,
                },
                level,
                quality,
                cancel: &CancellationToken::new(),
            },
        )
        .expect("N09");
    let CachePayload::Cpu(d) = &out.payload else {
        panic!("CPU payload")
    };
    d.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn lab(mt: &Mt0, px: &[[f32; 3]]) -> Vec<[f64; 3]> {
    px.iter().map(|&p| mt.mt1(p)).collect()
}

/// SSIM theo docs/08-qa/04 §3: Gauss 11×11 (σ 1,5) trên L*.
fn ssim(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let n = N as usize;
    let g: Vec<f64> = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect();
    let norm = g.iter().sum::<f64>().powi(2);
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in 0..=n - 11 {
        for x0 in 0..=n - 11 {
            let mut m = [0.0; 5]; // E[p], E[q], E[p²], E[q²], E[pq]
            for i in 0..121 {
                let at = (y0 + i / 11) * n + x0 + i % 11;
                let w = g[i / 11] * g[i % 11] / norm;
                let (p, q) = (a[at][0] / 100.0, b[at][0] / 100.0);
                for (m, v) in m.iter_mut().zip([p, q, p * p, q * q, p * q]) {
                    *m += w * v;
                }
            }
            let [ma, mb, aa, bb, ab] = m;
            let (va, vb, cov) = (aa - ma * ma, bb - mb * mb, ab - ma * mb);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

fn check_golden(mt: &Mt0, m: &Value, id: &str, curve: &Curve, golden: &Value) {
    let want: Vec<[f64; 3]> = serde_json::from_value(golden.clone()).expect("golden lab");
    let got = lab(mt, &render(curve, 0, Quality::Export));
    assert_eq!(want.len(), got.len(), "{id}");
    let s = image_stats(&got, &want, None);
    let score = ssim(&got, &want);
    assert!(
        s.mean <= gate(m, "golden", "de00_mean")
            && s.p95 <= gate(m, "golden", "de00_p95")
            && score >= gate(m, "golden", "ssim_min"),
        "{id}: {s:?}, SSIM {score}"
    );
}

// TC-GOLD-CRV-001 (AC-P06-05): preset fade VN — điểm đen nâng, ramp xám không giảm, khớp golden.
#[test]
fn tc_gold_crv_001_vn_fade_presets() {
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let all = recipes(&m);
    let vn: Vec<_> = all.iter().filter(|r| r.0.starts_with("vn-")).collect();
    assert_eq!(vn.len(), 4);
    for (id, curve, golden) in vn {
        let out = render(curve, 0, Quality::Export);
        assert!(
            out[..64]
                .windows(2)
                .all(|w| (0..3).all(|c| w[1][c] >= w[0][c])),
            "{id}: ramp xám giảm"
        );
        check_golden(&mt, &m, id, curve, golden);
    }
    let lut = CurveResolved::from_params(&all[0].1, &CURVE_CONSTS).bake();
    assert!((lut_lookup(&lut[..], 0, 0.0) - 15.0 / 255.0).abs() <= 1e-6);
}

// TC-GOLD-CRV-002 (AC-P06-07): curve B fade xanh — xám tối q = 0,05 ngả xanh sau N18.
#[test]
fn tc_gold_crv_002_blue_fade_tints_shadows() {
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let all = recipes(&m);
    let (id, curve, golden) = all.iter().find(|r| r.0 == "b-fade-xanh").expect("recipe");

    let x = decode(&DRT_V1, [0.05; 3], encode(&DRT_V1, [0.0; 3]).1).0;
    let (mut q, res) = encode(&DRT_V1, x);
    assert!(q.iter().all(|v| (v - 0.05).abs() < 1e-4), "{q:?}");
    let lut = CurveResolved::from_params(curve, &CURVE_CONSTS).bake();
    for (c, v) in q.iter_mut().enumerate() {
        *v = lut_lookup(&lut[..], c, *v);
    }
    let shown = drt::forward(decode(&DRT_V1, q, res).0, &DRT_V1).map(f64::from);
    let [_, a, b] = OklabWork::new().expect("oklab").from_work(shown);
    let (chroma, hue) = (a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0));
    assert!(
        chroma >= 0.02 && (230.0..=290.0).contains(&hue),
        "C {chroma}, h {hue}"
    );

    check_golden(&mt, &m, id, curve, golden);
}

// TC-GOLD-CRV-003 (AC-P06-11, BR-034): bộ R30 khớp golden; preview bit-identical export (point-op).
#[test]
fn tc_gold_crv_003_r30_regression() {
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    for (id, curve, golden) in recipes(&m) {
        check_golden(&mt, &m, id, &curve, golden);
        let bits = |level, quality| -> Vec<u32> {
            let out = render(&curve, level, quality);
            assert!(out.as_flattened().iter().all(|v| v.is_finite()), "{id}");
            out.as_flattened().iter().map(|v| v.to_bits()).collect()
        };
        assert_eq!(bits(2, Quality::Settled), bits(0, Quality::Export), "{id}");
    }
}

// TC-GOLD-CRV-003 (AC-P06-11): GPU vs CPU trên bộ R30.
#[test]
fn tc_gold_crv_003_r30_gpu_matches_cpu() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP tc_gold_crv_003_r30_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let mut host = MegaPass::new(&device, &queue, wgpu::TextureFormat::Rgba16Float);
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let px: Vec<[f32; 4]> = chart().iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let src = device.create_texture_with_data(
        &queue,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: N,
                height: N,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    );
    for (id, curve, _) in recipes(&m) {
        let lut = CurveResolved::from_params(&curve, &CURVE_CONSTS).bake();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = host.encode(&device, &mut enc, &src, Some(&lut), None, None);
        queue.submit([enc.finish()]);
        let got: Vec<[f32; 3]> = demosaic_util::read_f16(&device, &queue, &out)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        let cpu: Vec<[f32; 3]> = render(&curve, 0, Quality::Export)
            .iter()
            .map(|p| p.map(|v| v.clamp(-F16_MAX, F16_MAX)))
            .collect();
        let s = image_stats(&lab(&mt, &got), &lab(&mt, &cpu), None);
        eprintln!("GPU vs CPU, {id}: {s:?}");
        assert!(
            s.count == px.len()
                && s.mean <= gate(&m, "gpu_vs_cpu", "de00_mean")
                && s.p95 <= gate(&m, "gpu_vs_cpu", "de00_p95")
                && s.max <= gate(&m, "gpu_vs_cpu", "de00_max"),
            "{id}: {s:?}"
        );
    }
}
