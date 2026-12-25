//! SPEC-P08 T-P08-13 — golden Look/LUT (N13): TC-GOLD-PRF-001, TC-GOLD-PRF-002, TC-INT-PIPE-019.
//! LUT-SET: `testdata/golden/look/*.cube`; baseline: `manifest.json` (chờ Imaging ký; không sinh
//! lại để ép xanh). GPU vs CPU: `literaw-gpu/tests/look_parity.rs` (TC-INT-PIPE-006).
// shortcut: chỉ mảng da và chart G7 tổng hợp; thêm G3 (30 chân dung + mask da) và 5 ảnh G7 khi
// testdata có bộ ảnh đã cấp phép.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]

use std::sync::Arc;

use literaw_color::cat::bradford_xy;
use literaw_color::drt::DRT_V1;
use literaw_color::lut::CubeFile;
use literaw_color::measure::{Mt0, image_stats};
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::{D50_XY, D65_XY, REC2020, mat_inv, mat_mul, mat_vec};
use literaw_color::skin::protect_weight;
use literaw_core::nodes::grading::GradingResolved;
use literaw_core::nodes::grading::masks::GRADING_CONSTS;
use literaw_core::nodes::hsl::bands::BandCenters;
use literaw_core::nodes::hsl::{HslResolved, hsl_apply};
use literaw_core::nodes::look::LookResolved;
use literaw_core::nodes::look::encode::{Codec, InputSpace};
use literaw_core::params::{Grading, Hsl, HslBand, SkinProtectScope, Wheel};
use serde_json::Value;

/// Cạnh chart (px).
const N: usize = 16;
const SRGB_IN: InputSpace = InputSpace::DisplaySrgb;

macro_rules! cube {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../testdata/golden/look/", $name, ".cube")),
        )
    };
}

/// LUT-SET (AC-P08-10): đồng nhất, 5 LUT sáng tạo (`syn-look` = SYN-LOOK teal-orange), 1 LUT HDR 1,5.
/// SYN-LOOK (17³): y = luma 709, t = smoothstep(y);
/// e + 0,075·(t − y) + (1 − t)·[−0,08; 0,025; 0,07] + t·[0,06; 0,025; −0,07], kẹp [0, 1].
fn lut_set() -> Vec<(&'static str, Arc<CubeFile>)> {
    [
        cube!("identity"),
        cube!("syn-look"),
        cube!("warm"),
        cube!("matte"),
        cube!("cross"),
        cube!("mono"),
        cube!("hdr"),
    ]
    .map(|(name, text)| {
        let lut = literaw_io::lut::cube::parse(text.as_bytes()).expect(name);
        (name, Arc::new(lut))
    })
    .into()
}

fn lut(name: &str) -> Arc<CubeFile> {
    lut_set()
        .into_iter()
        .find(|l| l.0 == name)
        .expect("LUT-SET")
        .1
}

fn look(lut: &Arc<CubeFile>, amount: f32, skin_protect: f32) -> LookResolved {
    LookResolved {
        chain: vec![(Arc::clone(lut), SRGB_IN)],
        amount,
        skin_protect,
        skin_scope: SkinProtectScope::Lut,
    }
}

/// Lab (MT-1) của `render` theo tên LUT.
fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../testdata/golden/look/manifest.json"))
        .expect("manifest")
}

/// Đổi giữa giá trị sRGB hiển thị `e` (đầu vào/ra LUT) và working scene-referred.
struct Display {
    codec: Codec,
    mt: Mt0,
}

impl Display {
    fn new() -> Self {
        Self {
            codec: Codec::new(DRT_V1).expect("codec"),
            mt: Mt0::new().expect("mt"),
        }
    }

    fn scene(&self, e: [f32; 3]) -> [f32; 3] {
        let by = self.codec.encode(SRGB_IN, [0.0; 3]).1;
        self.codec.decode(SRGB_IN, e, by)
    }

    fn encode(&self, x: [f32; 3]) -> [f32; 3] {
        self.codec.encode(SRGB_IN, x).0
    }

    fn lab(&self, px: &[[f32; 3]]) -> Vec<[f64; 3]> {
        px.iter().map(|&p| self.mt.mt1(p)).collect()
    }
}

/// G7 tổng hợp 16×16: 4 hàng xám, 12 hàng màu (giống `tools/ref/colour_lut.py`), giá trị sRGB.
fn chart() -> Vec<[f32; 3]> {
    let mut px: Vec<[f32; 3]> = (0..64u8).map(|i| [f32::from(i) / 63.0; 3]).collect();
    for v in [0.15, 0.35, 0.55, 0.75] {
        for s in [0.15, 0.4, 0.8] {
            px.extend((0..16u8).map(|i| {
                let h = f32::from(i) / 16.0 * std::f32::consts::TAU;
                [0.0, 1.0, 2.0].map(|c| {
                    (v * (1.0 + s * (h - c * std::f32::consts::TAU / 3.0).cos())).clamp(0.0, 1.0)
                })
            }));
        }
    }
    px
}

/// Mảng da trong mục tiêu DEC-037(1): Lab D50 h 42–55°, C* 18–28, ở 3 mức phơi sáng.
#[allow(clippy::cast_possible_truncation)]
fn skin() -> Vec<[f32; 3]> {
    let to_xyz = mat_mul(
        &bradford_xy(D65_XY, D50_XY).expect("cat"),
        &REC2020.rgb_to_xyz().expect("rec2020"),
    );
    let to_work = mat_inv(&to_xyz).expect("inverse");
    let white = D50_XY.to_xyz().expect("d50");
    let mt = Mt0::new().expect("mt");
    let mut px = Vec::new();
    for h in [42.5_f64, 45.0, 48.0, 51.0, 54.5] {
        for c in [18.5_f64, 23.0, 27.5] {
            let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
            let fy = (49.496 + 16.0) / 116.0;
            let f = [fy + a / 500.0, fy, fy - b / 200.0];
            let xyz = std::array::from_fn(|i| f[i].powi(3) * white[i]);
            let x = mat_vec(&to_work, xyz).map(|v| v as f32);
            let lab = mt.lab(x, 1.0);
            assert!(
                (lab[1] - a).abs() < 0.1 && (lab[2] - b).abs() < 0.1,
                "{lab:?}"
            );
            px.extend([0.5, 1.0, 2.0].map(|k: f32| x.map(|v| v * k)));
        }
    }
    px
}

fn hue_shift(a: [f64; 3], b: [f64; 3]) -> f64 {
    let h = |v: [f64; 3]| v[2].atan2(v[1]).to_degrees();
    ((h(a) - h(b) + 540.0).rem_euclid(360.0) - 180.0).abs()
}

// TC-GOLD-PRF-001 (AC-P08-07): SYN-LOOK, skin_protect 0 / 60 / 100.
#[test]
fn tc_gold_prf_001_skin_protect_limits_hue_shift() {
    let d = Display::new();
    let syn = lut("syn-look");
    let run = |x: [f32; 3], k: f32| look(&syn, 1.0, k).apply(x, None);

    let px = skin();
    let mut shift = [Vec::new(), Vec::new(), Vec::new()];
    let mut core = 0;
    for &x in &px {
        let before = d.mt.mt1(x);
        let w = protect_weight(x, None);
        for (out, k) in shift.iter_mut().zip([0.0, 0.6, 1.0]) {
            out.push(hue_shift(d.mt.mt1(run(x, k)), before));
        }
        let i = shift[0].len() - 1;
        assert!(shift[1][i] <= 8.0, "{x:?} @60: {}°", shift[1][i]);
        if w >= 0.99 {
            core += 1;
            assert!(shift[2][i] <= 1.0, "{x:?} @100: {}°", shift[2][i]);
        }
    }
    let mean = shift.map(|s| s.iter().sum::<f64>() / s.len() as f64);
    eprintln!(
        "Δh_ab trung bình @0/60/100: {mean:?}; {core}/{} mảng w ≥ 0,99",
        px.len()
    );
    assert!(core > 0, "không mảng nào có w ≥ 0,99");
    // Look đủ mạnh để mục tiêu 8° có ý nghĩa.
    assert!(mean[0] > 8.0, "SYN-LOOK quá yếu: {mean:?}");
    assert!(mean[1] <= 0.5 * mean[0], "giảm chưa tới 50 %: {mean:?}");

    // Nền (w = 0) giống từng bit giữa các mức.
    let background: Vec<_> = chart()
        .into_iter()
        .map(|e| d.scene(e))
        .filter(|&x| protect_weight(x, None) == 0.0)
        .collect();
    assert!(background.len() > N * N / 2);
    for x in background {
        let bits = |k| run(x, k).map(f32::to_bits);
        assert!(bits(0.0) == bits(0.6) && bits(0.0) == bits(1.0), "{x:?}");
    }
}

/// Preset HSL + Grading teal-orange mạnh ở N11–N12 trước SYN-LOOK (nơi scope `lut` không đỡ được).
fn color_stack_preset() -> (HslResolved, GradingResolved) {
    let hsl = HslResolved::from_params(
        &Hsl {
            orange: HslBand { h: 10, s: 12, l: 0 },
            yellow: HslBand { h: 15, s: 10, l: 0 },
            ..Hsl::default()
        },
        0,
        0,
    );
    let grading = GradingResolved::from_params(&Grading {
        mids: Wheel {
            h: 195,
            s: 14,
            l: 0,
        },
        highlights: Wheel {
            h: 195,
            s: 25,
            l: 0,
        },
        ..Grading::default()
    });
    (hsl, grading)
}

// TC-GOLD-PRF-001 (mở rộng `color_stack`, AC-P08-12, REQ-P08-30):
// Preset HSL/grading mạnh + SYN-LOOK, `skin_protect_scope = color_stack`, skin_protect 0 / 60 / 100.
#[test]
#[allow(clippy::cast_possible_truncation)]
fn tc_gold_prf_001_color_stack_limits_hue_shift() {
    let d = Display::new();
    let syn = lut("syn-look");
    let work = OklabWork::new().expect("oklab");
    let centers = BandCenters::compute();
    let (hsl, grading) = color_stack_preset();
    let n11_n12 = |x11: [f32; 3]| -> [f32; 3] {
        let after_n11 = hsl_apply(&work, &centers, &hsl, x11.map(f64::from));
        grading
            .apply(&work, &GRADING_CONSTS, after_n11)
            .map(|v| v as f32)
    };
    let run_scope = |x11: [f32; 3], k: f32, scope: SkinProtectScope| {
        let x13_in = n11_n12(x11);
        let mut l = look(&syn, 1.0, k);
        l.skin_scope = scope;
        l.apply_with_color_stack(x13_in, x11, None)
    };

    let px = skin();
    let mut shift_cs = [Vec::new(), Vec::new(), Vec::new()];
    let mut shift_lut_60 = Vec::new();
    let mut core = 0;
    for &x11 in &px {
        let before = d.mt.mt1(x11);
        let w11 = protect_weight(x11, None);
        for (out, k) in shift_cs.iter_mut().zip([0.0, 0.6, 1.0]) {
            out.push(hue_shift(
                d.mt.mt1(run_scope(x11, k, SkinProtectScope::ColorStack)),
                before,
            ));
        }
        shift_lut_60.push(hue_shift(
            d.mt.mt1(run_scope(x11, 0.6, SkinProtectScope::Lut)),
            before,
        ));
        if w11 >= 0.99 {
            core += 1;
        }
    }
    let mean_cs = shift_cs
        .each_ref()
        .map(|s| s.iter().sum::<f64>() / s.len() as f64);
    let max_cs = shift_cs
        .each_ref()
        .map(|s| s.iter().copied().fold(0.0_f64, f64::max));
    let mean_lut_60 = shift_lut_60.iter().sum::<f64>() / shift_lut_60.len() as f64;
    let max_lut_60 = shift_lut_60.iter().copied().fold(0.0_f64, f64::max);
    eprintln!(
        "color_stack Δh_ab mean @0/60/100: {mean_cs:?}, max: {max_cs:?}; lut @60 mean={mean_lut_60:.2}° max={max_lut_60:.2}°; {core}/{} mảng w ≥ 0,99",
        px.len()
    );
    for (i, &x11) in px.iter().enumerate() {
        let w11 = protect_weight(x11, None);
        assert!(
            shift_cs[1][i] <= 8.0,
            "color_stack {x11:?} @60: {}°",
            shift_cs[1][i]
        );
        if w11 >= 0.99 {
            assert!(
                shift_cs[2][i] <= 1.0,
                "color_stack {x11:?} @100: {}°",
                shift_cs[2][i]
            );
        }
    }
    assert!(core > 0);
    assert!(
        mean_cs[0] > 8.0,
        "stack HSL+grading+LUT quá yếu: {mean_cs:?}"
    );
    assert!(
        mean_cs[1] <= 0.5 * mean_cs[0],
        "color_stack @60 giảm chưa tới 50 %: {mean_cs:?}"
    );
    assert!(
        mean_cs[1] < mean_lut_60,
        "color_stack ({:.2}°) phải bảo vệ tốt hơn lut ({mean_lut_60:.2}°)",
        mean_cs[1]
    );

    // AC-P08-12: scope = lut qua `apply_with_color_stack` bit-identical với `apply` (AC-P08-07).
    for &x11 in &px {
        let x13_in = n11_n12(x11);
        let l = look(&syn, 1.0, 0.6);
        assert_eq!(
            l.apply_with_color_stack(x13_in, x11, None)
                .map(f32::to_bits),
            l.apply(x13_in, None).map(f32::to_bits)
        );
    }

    // Nền (w(x11) = 0) bit-identical giữa các mức 0 / 60 / 100.
    let background: Vec<_> = chart()
        .into_iter()
        .map(|e| d.scene(e))
        .filter(|&x| protect_weight(x, None) == 0.0)
        .collect();
    assert!(background.len() > N * N / 2);
    for x11 in background {
        let bits = |k| run_scope(x11, k, SkinProtectScope::ColorStack).map(f32::to_bits);
        assert!(bits(0.0) == bits(0.6) && bits(0.0) == bits(1.0), "{x11:?}");
    }
}

/// SSIM theo docs/08-qa/04 §3: Gauss 11×11 (σ 1,5) trên L*.
fn ssim(a: &[[f64; 3]], b: &[[f64; 3]]) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let g: Vec<f64> = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect();
    let norm = g.iter().sum::<f64>().powi(2);
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in 0..=N - 11 {
        for x0 in 0..=N - 11 {
            let mut m = [0.0; 5]; // E[p], E[q], E[p²], E[q²], E[pq]
            for i in 0..121 {
                let at = (y0 + i / 11) * N + x0 + i % 11;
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

fn render(d: &Display, lut: &Arc<CubeFile>) -> Vec<[f32; 3]> {
    let l = look(lut, 1.0, 0.0);
    chart().iter().map(|&e| l.apply(d.scene(e), None)).collect()
}

// TC-GOLD-PRF-002 (AC-P08-10): hồi quy golden LUT-SET.
#[test]
fn tc_gold_prf_002_lut_set_matches_golden() {
    let (d, m) = (Display::new(), manifest());
    for (name, lut) in lut_set() {
        let want: Vec<[f64; 3]> = serde_json::from_value(m[name].clone()).expect(name);
        let got = d.lab(&render(&d, &lut));
        assert_eq!(want.len(), got.len(), "{name}");
        let s = image_stats(&got, &want, None);
        let score = ssim(&got, &want);
        assert!(
            s.mean <= 0.05 && s.p95 <= 0.15 && score >= 0.999,
            "{name}: {s:?}, SSIM {score}"
        );
    }
}

// TC-GOLD-PRF-002 (AC-P08-10): LUT đồng nhất qua toàn N13; không LUT ⇒ không đổi bit nào.
#[test]
fn tc_gold_prf_002_identity_and_no_lut() {
    let d = Display::new();
    let scene: Vec<_> = chart().iter().map(|&e| d.scene(e)).collect();
    let hdr: Vec<_> = scene.iter().map(|x| x.map(|v| v * 8.0)).collect();
    let id = look(&lut("identity"), 1.0, 0.0);
    let none = LookResolved {
        chain: Vec::new(),
        amount: 1.0,
        skin_protect: 0.6,
        skin_scope: SkinProtectScope::Lut,
    };
    for px in [scene, hdr] {
        let out: Vec<_> = px.iter().map(|&x| id.apply(x, None)).collect();
        let s = image_stats(&d.lab(&out), &d.lab(&px), None);
        assert!(s.max <= 0.2, "{s:?}");
        for x in px {
            assert_eq!(none.apply(x, None).map(f32::to_bits), x.map(f32::to_bits));
        }
    }
}

// TC-GOLD-PRF-002 (AC-P08-10): N13 so với colour-science, đầu vào sRGB 8/16-bit.
#[test]
#[ignore = "chưa có reference.json: chạy tools/ref/colour_lut.py (cần colour-science)"]
fn tc_gold_prf_002_colour_science() {
    let d = Display::new();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/golden/look/reference.json"
    );
    let text = std::fs::read_to_string(path).expect("reference.json");
    let reference: Value = serde_json::from_str(&text).expect("json");
    let pixels = |v: &Value| -> Vec<[f32; 3]> { serde_json::from_value(v.clone()).expect("px") };
    for (name, lut) in lut_set() {
        let l = look(&lut, 1.0, 0.0);
        for set in 0..2 {
            let got: Vec<_> = pixels(&reference["inputs"][set])
                .iter()
                .map(|&e| d.scene(d.encode(l.apply(d.scene(e), None))))
                .collect();
            // `encode` kẹp [0, 1] nên tham chiếu cũng kẹp (LUT HDR).
            let want: Vec<_> = pixels(&reference["out"][name][set])
                .iter()
                .map(|o| d.scene(o.map(|v| v.clamp(0.0, 1.0))))
                .collect();
            assert_eq!(want.len(), got.len(), "{name}");
            let s = image_stats(&d.lab(&got), &d.lab(&want), None);
            assert!(s.mean <= 0.1 && s.max < 0.5, "{name}: {s:?}");
        }
    }
}

// TC-INT-PIPE-019 (REQ-P08-16): NaN/±Inf vào ⇒ ra hữu hạn; giá trị LUT > 1 không bị kẹp.
#[test]
fn tc_int_pipe_019_non_finite_in_hdr_lut_out() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.5,
        0.0,
        65504.0,
    ];
    for (name, lut) in lut_set() {
        for space in [
            SRGB_IN,
            InputSpace::DisplayRec709G24,
            InputSpace::SceneLogLiteraw,
        ] {
            for (amount, k) in [(0.5, 0.0), (1.0, 0.6), (2.0, 1.0)] {
                let mut l = look(&lut, amount, k);
                l.chain[0].1 = space;
                for r in odd {
                    for g in odd {
                        let out = l.apply([r, g, 0.18], None);
                        assert!(
                            out.iter().all(|v| v.is_finite()),
                            "{name} [{r}, {g}]: {out:?}"
                        );
                    }
                }
            }
        }
    }

    let d = Display::new();
    let hdr = lut("hdr");
    let mut clamped = (*hdr).clone();
    for v in clamped.lut3d.iter_mut().flat_map(|l| &mut l.data) {
        *v = v.map(|c| c.min(1.0));
    }
    // Kênh đỏ ra 1,35: tới bộ giải mã nguyên giá trị nên đỏ ra cao hơn bản đã kẹp về 1.
    let red = d.scene([0.95, 0.2, 0.2]);
    let [full, cut] = [hdr, Arc::new(clamped)].map(|l| look(&l, 1.0, 0.0).apply(red, None)[0]);
    assert!(full > 1.2 * cut && full.is_finite(), "{full} vs {cut}");
}
