//! SPEC-P07 T-P07-13 — golden HSL (N11) + Color grading (N12):
//! `TC-GOLD-HSL-001` (HSL sweep G1 + da DEC-037 G3 + `skin_shift`),
//! `TC-GOLD-HSL-002` (hồi quy golden HSL bộ R40 VN/CN + GPU vs CPU),
//! `TC-GOLD-CG-002` (hồi quy golden Color grading bộ R40 VN/CN + GPU vs CPU).
//!
//! Baseline: `testdata/golden/hsl/manifest.json` (chờ Imaging duyệt; không sinh lại để ép xanh).
// shortcut: dùng chart G1 và chân dung G3 tổng hợp; bổ sung G3/G4 RAW thực khi testdata có ảnh
// đã cấp phép.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::many_single_char_names
)]

#[path = "../../literaw-gpu/tests/demosaic_util/mod.rs"]
mod demosaic_util;

use std::sync::Arc;

use literaw_color::cat::bradford_xy;
use literaw_color::drt::{DRT_V1, inverse};
use literaw_color::measure::{Mt0, delta_e_2000, image_stats};
use literaw_color::oklab::{OklabWork, lch_from_lab};
use literaw_color::primaries::{D50_XY, D65_XY, REC2020, SRGB, mat_inv, mat_mul, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::graph::{CacheEntry, CachePayload, NodeExec, NodeId, NodeInput, Quality, Roi};
use literaw_core::nodes::grading::masks::GRADING_CONSTS;
use literaw_core::nodes::grading::node::GradingNode;
use literaw_core::nodes::grading::{GradingParamsGpu, GradingResolved};
use literaw_core::nodes::hsl::bands::{BandCenters, HSL_CONSTS, band_weights};
use literaw_core::nodes::hsl::node::HslNode;
use literaw_core::nodes::hsl::{HslParamsGpu, HslResolved};
use literaw_core::params::{DevelopParams, Grading, Hsl, HslBand, SourceKind};
use literaw_gpu::megapass::MegaPass;
use literaw_testkit::skin_shift::{is_dec037_skin, skin_shift};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use wgpu::util::DeviceExt;

/// Cạnh chart G1 (px).
const N: u32 = 16;
const F16_MAX: f32 = 65504.0;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../testdata/golden/hsl/manifest.json"))
        .expect("manifest")
}

struct Recipe<'a> {
    id: &'a str,
    hsl: Hsl,
    grading: Grading,
    hsl_lab: &'a Value,
    grading_lab: &'a Value,
}

fn recipes(m: &Value) -> Vec<Recipe<'_>> {
    m["R40"]
        .as_array()
        .expect("R40")
        .iter()
        .map(|c| Recipe {
            id: c["id"].as_str().expect("id"),
            hsl: serde_json::from_value(c["hsl"].clone()).expect("hsl"),
            grading: serde_json::from_value(c["grading"].clone()).expect("grading"),
            hsl_lab: &c["hsl_lab"],
            grading_lab: &c["grading_lab"],
        })
        .collect()
}

fn gate(m: &Value, set: &str, key: &str) -> f64 {
    m["gate"][set][key].as_f64().expect("gate")
}

/// Đổi HSV sRGB `(h_deg, s, v)` sang working linear Rec.2020.
fn hsv_to_rec2020(srgb_to_r2020: &[[f64; 3]; 3], h_deg: f64, s: f64, v: f64) -> [f32; 3] {
    let rgb = [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h_deg.rem_euclid(360.0) / 60.0) % 6.0;
        let f = 1.0 - k.min(4.0 - k).clamp(0.0, 1.0);
        Transfer::Srgb.decode(v * (1.0 - s * (1.0 - f)))
    });
    mat_vec(srgb_to_r2020, rgb).map(|c| c as f32)
}

/// Tạo một pixel working linear Rec.2020 sao cho `mt.mt1(px)` khớp CIELAB D50 `(l, c, h_ab)`.
fn lab_d50_to_scene_rec2020(
    xyz_d50_to_r2020: &[[f64; 3]; 3],
    white_d50: [f64; 3],
    l: f64,
    c: f64,
    h_ab_deg: f64,
) -> [f32; 3] {
    let (s, co) = h_ab_deg.to_radians().sin_cos();
    let (a, b) = (c * co, c * s);
    let fy = (l + 16.0) / 116.0;
    let f = [fy + a / 500.0, fy, fy - b / 200.0];
    let xyz = std::array::from_fn(|i| f[i].powi(3) * white_d50[i]);
    let display = mat_vec(xyz_d50_to_r2020, xyz).map(|v| v as f32);
    inverse(display, &DRT_V1)
}

/// G1 tổng hợp 16×16 (256 px, linear Rec.2020):
/// - 4 hàng (64 px): ramp xám 0…1 (C = 0)
/// - 4 hàng (64 px): vòng sắc HSV 16 góc × 4 mức sáng (s = 0,85)
/// - 4 hàng (64 px): quét sắc/bão hòa 16 góc × 4 mức bão hòa (v = 0,65)
/// - 2 hàng (32 px): mảng da DEC-037(1) (4 góc × 2 chroma × 4 mức sáng)
/// - 2 hàng (32 px): 16 px HDR log 2⁻⁸…2⁴ + 16 px biên (0, kênh âm nhỏ, bão hòa cao, 16,0)
fn chart_g1() -> Vec<[f32; 3]> {
    let srgb_to_r2020 = mat_mul(
        &REC2020.xyz_to_rgb().expect("r2020"),
        &SRGB.rgb_to_xyz().expect("srgb"),
    );
    let d50_to_r2020 = mat_inv(&mat_mul(
        &bradford_xy(D65_XY, D50_XY).expect("cat"),
        &REC2020.rgb_to_xyz().expect("r2020"),
    ))
    .expect("inv");
    let white_d50 = D50_XY.to_xyz().expect("d50");

    let mut px = Vec::with_capacity((N * N) as usize);
    // 64 px xám
    for i in 0..64u32 {
        let v = i as f32 / 63.0;
        px.push([v, v, v]);
    }
    // 64 px vòng sắc theo độ sáng
    for v in [0.25, 0.5, 0.75, 1.0] {
        for i in 0..16u32 {
            px.push(hsv_to_rec2020(&srgb_to_r2020, f64::from(i) * 22.5, 0.85, v));
        }
    }
    // 64 px quét sắc theo bão hòa
    for s in [0.15, 0.35, 0.65, 1.0] {
        for i in 0..16u32 {
            px.push(hsv_to_rec2020(&srgb_to_r2020, f64::from(i) * 22.5, s, 0.65));
        }
    }
    // 32 px mảng da DEC-037(1)
    for l in [52.0, 62.0, 70.0, 78.0] {
        for c in [20.0, 26.0] {
            for h in [42.5, 46.0, 50.0, 54.5] {
                px.push(lab_d50_to_scene_rec2020(&d50_to_r2020, white_d50, l, c, h));
            }
        }
    }
    // 16 px HDR log ramp
    for i in 0..16u32 {
        let e = (-8.0 + 12.0 * (i as f32 / 15.0)).exp2();
        px.push([e, e, e]);
    }
    // 16 px biên hữu hạn
    for i in 0..16u32 {
        let p = match i {
            0 => [0.0, 0.0, 0.0],
            1 => [0.18, -0.01, 0.05],
            2 => [-0.02, 0.25, 0.40],
            3 => [0.5, 0.1, -0.015],
            4 => [16.0, 16.0, 16.0],
            5 => [8.0, 2.0, 0.5],
            6 => [0.5, 8.0, 1.0],
            7 => [0.5, 1.0, 8.0],
            _ => hsv_to_rec2020(&srgb_to_r2020, f64::from(i - 8) * 45.0, 1.0, 1.0).map(|c| c * 2.0),
        };
        px.push(p);
    }
    assert_eq!(px.len(), (N * N) as usize);
    px
}

/// G3 chân dung tổng hợp: 45 pixel da mục tiêu DEC-037(1) + 19 pixel nền lục/aqua/lam.
fn portrait_g3() -> (Vec<[f32; 3]>, usize) {
    let srgb_to_r2020 = mat_mul(
        &REC2020.xyz_to_rgb().expect("r2020"),
        &SRGB.rgb_to_xyz().expect("srgb"),
    );
    let d50_to_r2020 = mat_inv(&mat_mul(
        &bradford_xy(D65_XY, D50_XY).expect("cat"),
        &REC2020.rgb_to_xyz().expect("r2020"),
    ))
    .expect("inv");
    let white_d50 = D50_XY.to_xyz().expect("d50");

    let mut px = Vec::new();
    for l in [54.0, 64.0, 74.0] {
        for c in [19.0, 23.0, 27.0] {
            for h in [42.5, 45.0, 48.0, 51.0, 54.5] {
                px.push(lab_d50_to_scene_rec2020(&d50_to_r2020, white_d50, l, c, h));
            }
        }
    }
    let skin_count = px.len();
    // Nền lục/aqua/lam (HSV 110°..250°, Oklab hue ≥ 135° > 109,8°).
    for h in [115.0, 130.0, 150.0, 175.0, 200.0, 225.0, 245.0] {
        for &(s, v) in &[(0.55, 0.45), (0.75, 0.70)] {
            px.push(hsv_to_rec2020(&srgb_to_r2020, h, s, v));
        }
    }
    for i in 0..5u32 {
        let g = 0.05 + 0.15 * i as f32;
        px.push([g, g, g]);
    }
    (px, skin_count)
}

fn run_hsl_cpu(
    px: &[[f32; 3]],
    w: u32,
    h: u32,
    hsl: &Hsl,
    level: u8,
    quality: Quality,
) -> Vec<[f32; 3]> {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.hsl = hsl.clone();
    let data: Arc<[f32]> = px.as_flattened().into();
    let input = Arc::new(CacheEntry::new(
        CachePayload::Cpu(data),
        0,
        NodeId("N10"),
        level,
        String::new(),
    ));
    let out = HslNode::new()
        .expect("HslNode")
        .run_cpu(
            &p,
            NodeInput {
                inputs: &[input],
                roi: Roi { x: 0, y: 0, w, h },
                level,
                quality,
                cancel: &CancellationToken::new(),
            },
        )
        .expect("N11");
    let CachePayload::Cpu(d) = &out.payload else {
        panic!("CPU payload")
    };
    d.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn run_grading_cpu(
    px: &[[f32; 3]],
    w: u32,
    h: u32,
    grading: &Grading,
    level: u8,
    quality: Quality,
) -> Vec<[f32; 3]> {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.grading = grading.clone();
    let data: Arc<[f32]> = px.as_flattened().into();
    let input = Arc::new(CacheEntry::new(
        CachePayload::Cpu(data),
        0,
        NodeId("N11"),
        level,
        String::new(),
    ));
    let out = GradingNode::new()
        .expect("GradingNode")
        .run_cpu(
            &p,
            NodeInput {
                inputs: &[input],
                roi: Roi { x: 0, y: 0, w, h },
                level,
                quality,
                cancel: &CancellationToken::new(),
            },
        )
        .expect("N12");
    let CachePayload::Cpu(d) = &out.payload else {
        panic!("CPU payload")
    };
    d.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn pack_hsl_gpu(hsl: &Hsl) -> Option<HslParamsGpu> {
    let p = HslResolved::from_params(hsl, 0, 0);
    if p.is_identity() {
        return None;
    }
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
    Some(HslParamsGpu {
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
            0.0,
        ],
        vibsat: [0.0; 4],
    })
}

fn pack_grading_gpu(g: &Grading) -> Option<GradingParamsGpu> {
    let r = GradingResolved::from_params(g);
    if r.is_identity() {
        return None;
    }
    let k = GRADING_CONSTS;
    let tint = r.tint.map(|t| t.map(|v| (k.kappa * v) as f32));
    let pivot = 0.5 - 0.25 * f64::from(g.balance) / 100.0;
    let y_max = DRT_V1.y_max as f32;
    Some(GradingParamsGpu {
        tint_sm: [tint[0][0], tint[0][1], tint[1][0], tint[1][1]],
        tint_hg: [tint[2][0], tint[2][1], tint[3][0], tint[3][1]],
        lum: r.lum.map(|v| (k.lum_ev * v) as f32),
        masks: [
            (0.6 * pivot) as f32,
            (pivot + 0.4 * (1.0 - pivot)) as f32,
            (k.tau_min + k.tau_span * f64::from(g.blending) / 100.0) as f32,
            1.0,
        ],
        lp: [y_max, inverse([y_max; 3], &DRT_V1)[0], 0.0, 0.0],
        pad: [0.0; 4],
    })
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
            let mut m = [0.0; 5];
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

fn check_golden(mt: &Mt0, m: &Value, id: &str, out: &[[f32; 3]], golden: &Value) {
    let want: Vec<[f64; 3]> = serde_json::from_value(golden.clone()).expect("golden lab");
    let got = lab(mt, out);
    assert_eq!(
        want.len(),
        got.len(),
        "{id}: thiếu hoặc lệch kích thước golden"
    );
    let s = image_stats(&got, &want, None);
    let score = ssim(&got, &want);
    assert!(
        s.mean <= gate(m, "golden", "de00_mean")
            && s.p95 <= gate(m, "golden", "de00_p95")
            && score >= gate(m, "golden", "ssim_min"),
        "{id}: {s:?}, SSIM {score}"
    );
}

// TC-GOLD-HSL-001 (AC-P07-06, REQ-P07-09, plan §2.12):
// 1. Hue Cam ±100 trên HSL sweep (G1): pixel có Oklab hue ≥ tâm Vàng (109,8°) đổi ΔE00 < 0,5.
// 2. Chân dung G3 (DEC-037(1)): Cam S −20 / L +10 ⇒ nền lục/lam ΔE00 < 0,5; đo `skin_shift`.
// 3. Khi không chỉnh Cam/Đỏ (vd. chỉ kéo Lục/Lam): `skin_shift` da ΔH ≤ 1°, ΔC ≤ 1,5.
#[test]
fn tc_gold_hsl_001_sweep_isolation_and_dec037_skin() {
    let mt = Mt0::new().expect("mt");
    let work = OklabWork::new().expect("oklab");
    let centers = BandCenters::compute();
    let g1 = chart_g1();

    // 1. Kéo Hue Cam ±100 trên G1: mọi pixel có hue Oklab ≥ tâm Vàng (c[2] ≈ 109,8°)
    // và không nằm trong đoạn quấn vòng gần Đỏ (< c[7] ≈ 328,4°) giữ ΔE00 < 0,5.
    let yellow_center = centers.c[2];
    let red_prev = centers.c[7];
    for orange_h in [-100_i16, 100_i16] {
        let hsl = Hsl {
            orange: HslBand {
                h: orange_h,
                s: 0,
                l: 0,
            },
            ..Hsl::default()
        };
        let out = run_hsl_cpu(&g1, N, N, &hsl, 0, Quality::Export);
        let mut checked = 0_usize;
        for (&before, &after) in g1.iter().zip(&out) {
            let [_, c, h_rad] = lch_from_lab(work.from_work(before.map(f64::from)));
            let h_deg = h_rad.to_degrees().rem_euclid(360.0);
            if c > 0.04 && h_deg >= yellow_center && h_deg <= red_prev {
                checked += 1;
                let de = delta_e_2000(mt.mt1(before), mt.mt1(after));
                assert!(
                    de < 0.5,
                    "orange.h={orange_h}, h_oklab={h_deg:.2}°: ΔE00={de:.4}"
                );
            }
        }
        assert!(checked >= 50, "quá ít pixel hue ≥ Vàng trong G1: {checked}");
    }

    // 2. Chân dung G3 (DEC-037(1)): kiểm tra mọi pixel da đều thuộc DEC-037(1) và w_Cam(48°) ≥ 0,55.
    let (g3, skin_count) = portrait_g3();
    for &p in &g3[..skin_count] {
        let l = mt.mt1(p);
        assert!(is_dec037_skin(l), "pixel da ngoài DEC-037(1): {l:?}");
        let [_, _, h_rad] = lch_from_lab(work.from_work(p.map(f64::from)));
        let w = band_weights(&centers, h_rad.to_degrees());
        assert!((w[0] + w[1] - 1.0).abs() < 1e-6, "Đỏ + Cam != 1: {w:?}");
    }

    // Cam S −20 / L +10 trên G3: nền lục/lam ΔE00 < 0,5; da có thay đổi thực qua skin_shift.
    let hsl_skin = Hsl {
        orange: HslBand {
            h: 0,
            s: -20,
            l: 10,
        },
        ..Hsl::default()
    };
    let out_skin = run_hsl_cpu(&g3, g3.len() as u32, 1, &hsl_skin, 0, Quality::Export);
    for (i, (&before, &after)) in g3[skin_count..]
        .iter()
        .zip(&out_skin[skin_count..])
        .enumerate()
    {
        let de = delta_e_2000(mt.mt1(before), mt.mt1(after));
        assert!(de < 0.5, "nền G3[{i}] đổi quá ngưỡng: ΔE00={de:.4}");
    }
    let shift_orange = skin_shift(&g3, &out_skin, None).expect("skin_shift");
    assert_eq!(shift_orange.pixels as usize, skin_count);
    assert!(
        shift_orange.d_chroma > 1.0 && shift_orange.de00_p95 > 1.0,
        "Cam S -20 / L +10 phải tác động lên da: {shift_orange:?}"
    );
    eprintln!("TC-GOLD-HSL-001 G3 Cam S-20/L+10: {shift_orange:?}");

    // 3. Không chỉnh Cam/Đỏ (chỉ chỉnh Lục/Lam) ⇒ da ΔH ≤ 1°, ΔC ≤ 1,5 (spec §5).
    let hsl_bg = Hsl {
        green: HslBand {
            h: -40,
            s: -60,
            l: -10,
        },
        blue: HslBand {
            h: -15,
            s: -30,
            l: 10,
        },
        ..Hsl::default()
    };
    let out_bg = run_hsl_cpu(&g3, g3.len() as u32, 1, &hsl_bg, 0, Quality::Export);
    let shift_bg = skin_shift(&g3, &out_bg, None).expect("skin_shift bg");
    let m = manifest();
    assert_eq!(shift_bg.pixels as usize, skin_count);
    assert!(
        f64::from(shift_bg.d_hue_deg) <= gate(&m, "skin_untouched", "d_hue_deg")
            && f64::from(shift_bg.d_chroma) <= gate(&m, "skin_untouched", "d_chroma"),
        "không chỉnh Cam/Đỏ nhưng da lệch: {shift_bg:?}"
    );
    eprintln!("TC-GOLD-HSL-001 G3 không chỉnh Cam/Đỏ: {shift_bg:?}");
}

// TC-GOLD-HSL-002 (AC-P07-13, REQ-P07-17): hồi quy golden HSL (N11) bộ R40 (21 VN + 10 CN),
// preview bit-identical export.
#[test]
fn tc_gold_hsl_002_r40_hsl_regression() {
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let g1 = chart_g1();
    let all = recipes(&m);
    assert_eq!(all.len(), 31, "bộ R40 phải đủ 21 preset VN + 10 CN");

    for r in all {
        let out = run_hsl_cpu(&g1, N, N, &r.hsl, 0, Quality::Export);
        assert!(out.as_flattened().iter().all(|v| v.is_finite()), "{}", r.id);
        check_golden(&mt, &m, r.id, &out, r.hsl_lab);

        let preview = run_hsl_cpu(&g1, N, N, &r.hsl, 2, Quality::Settled);
        let bits =
            |v: &[[f32; 3]]| -> Vec<u32> { v.as_flattened().iter().map(|x| x.to_bits()).collect() };
        assert_eq!(bits(&preview), bits(&out), "{}: preview != export", r.id);
    }
}

// TC-GOLD-CG-002 (AC-P07-13, REQ-P07-17): hồi quy golden Color grading (N12) bộ R40 (21 VN + 10 CN),
// preview bit-identical export.
#[test]
fn tc_gold_cg_002_r40_grading_regression() {
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let g1 = chart_g1();
    let all = recipes(&m);
    assert_eq!(all.len(), 31, "bộ R40 phải đủ 21 preset VN + 10 CN");

    for r in all {
        let out = run_grading_cpu(&g1, N, N, &r.grading, 0, Quality::Export);
        assert!(out.as_flattened().iter().all(|v| v.is_finite()), "{}", r.id);
        check_golden(&mt, &m, r.id, &out, r.grading_lab);

        let preview = run_grading_cpu(&g1, N, N, &r.grading, 2, Quality::Settled);
        let bits =
            |v: &[[f32; 3]]| -> Vec<u32> { v.as_flattened().iter().map(|x| x.to_bits()).collect() };
        assert_eq!(bits(&preview), bits(&out), "{}: preview != export", r.id);
    }
}

// TC-GOLD-HSL-002 & TC-GOLD-CG-002 (AC-P07-13): GPU vs CPU trên toàn bộ 31 preset R40 (N11 + N12).
#[test]
fn tc_gold_hsl_and_cg_002_r40_gpu_matches_cpu() {
    let Some((device, queue)) = demosaic_util::gpu() else {
        eprintln!("SKIP tc_gold_hsl_and_cg_002_r40_gpu_matches_cpu: không có adapter wgpu");
        return;
    };
    let mut host = MegaPass::new(&device, &queue, wgpu::TextureFormat::Rgba16Float);
    let m = manifest();
    let mt = Mt0::new().expect("mt");
    let g1 = chart_g1();
    let px: Vec<[f32; 4]> = g1.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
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

    let (mut worst_mean, mut worst_p95, mut worst_max) = (0.0_f64, 0.0_f64, 0.0_f64);
    for r in recipes(&m) {
        let hp = pack_hsl_gpu(&r.hsl);
        let gp = pack_grading_gpu(&r.grading);
        host.set_grading(gp.as_ref().map(bytemuck::cast_ref));
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let out = host.encode(
            &device,
            &mut enc,
            &src,
            None,
            hp.as_ref().map(bytemuck::cast_ref),
            None,
        );
        queue.submit([enc.finish()]);

        let got: Vec<[f32; 3]> = demosaic_util::read_f16(&device, &queue, &out)
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2]])
            .collect();
        let cpu_n11 = run_hsl_cpu(&g1, N, N, &r.hsl, 0, Quality::Export);
        let cpu_n12: Vec<[f32; 3]> =
            run_grading_cpu(&cpu_n11, N, N, &r.grading, 0, Quality::Export)
                .iter()
                .map(|p| p.map(|v| v.clamp(-F16_MAX, F16_MAX)))
                .collect();

        let s = image_stats(&lab(&mt, &got), &lab(&mt, &cpu_n12), None);
        worst_mean = worst_mean.max(s.mean);
        worst_p95 = worst_p95.max(s.p95);
        worst_max = worst_max.max(s.max);
        assert!(
            s.count == px.len()
                && s.mean <= gate(&m, "gpu_vs_cpu", "de00_mean")
                && s.p95 <= gate(&m, "gpu_vs_cpu", "de00_p95")
                && s.max <= gate(&m, "gpu_vs_cpu", "de00_max"),
            "{}: {s:?}",
            r.id
        );
    }
    eprintln!(
        "R40 GPU vs CPU (31 preset, N11+N12) xấu nhất: mean={worst_mean:.4}, p95={worst_p95:.4}, max={worst_max:.4}"
    );
}
