//! SPEC-M01 T-M01-04 — linear/radial/luminance/color và khung O qua `GeomMap`.
#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    clippy::many_single_char_names
)] // tests only
use literaw_color::oklab::OklabWork;
use literaw_core::geom::frames::Homography;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::mask::analytic::{color, eval_analytic, linear, luminance, radial, sample_color};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::mask::{OklabSample, Shape, UvO};
use proptest::prelude::*;

const SRC: (u32, u32) = (600, 400);

fn geom(src: (u32, u32), exif: u8, dist: DistortionModel) -> GeomMap {
    let (w, h) = (f64::from(src.0), f64::from(src.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    let Homography { h: hom, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: src,
        out_size: src,
        out_scale: 1.0,
        lens: Some(LensResolved {
            s_auto: s_auto(&dist, 1.0, w, h, r_n),
            distortion: dist,
            tca: TcaModel::None,
            vignette: None,
            r_norm_px: r_n,
            r_norm_vig_px: r_vig,
            s_dist: 1.0,
            v_vig: 0.0,
        }),
        orient: Orientation::from_exif(exif),
        h: hom,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

fn region(level: u8, w: u32, h: u32) -> RenderRegion {
    RenderRegion {
        level,
        x: 0,
        y: 0,
        w,
        h,
    }
}

fn work() -> OklabWork {
    OklabWork::new().expect("oklab")
}

fn eval(shape: &Shape, r: RenderRegion, m: &GeomMap) -> Vec<f32> {
    let a = eval_analytic(shape, r, m, &[], &work()).expect("analytic");
    assert_eq!(a.len(), (r.w * r.h) as usize);
    a
}

fn disc(c: UvO, r: f32, edge: f32) -> Shape {
    Shape::Radial {
        c,
        rx: r,
        ry: r,
        angle_deg: 0.0,
        edge,
    }
}

/// Đỉnh α dưới pixel (parabol 3 điểm mỗi trục), toạ độ px L0.
fn peak(a: &[f32], w: usize, level: u8) -> [f64; 2] {
    let i = (0..a.len())
        .max_by(|&i, &j| a[i].total_cmp(&a[j]))
        .expect("peak");
    let sub = |l: f32, c: f32, r: f32| {
        let (l, c, r) = (f64::from(l), f64::from(c), f64::from(r));
        0.5 * (l - r) / (l - 2.0 * c + r)
    };
    let k = f64::from(1u32 << level);
    [
        ((i % w) as f64 + 0.5 + sub(a[i - 1], a[i], a[i + 1])) * k,
        ((i / w) as f64 + 0.5 + sub(a[i - w], a[i], a[i + w])) * k,
    ]
}

// ---------- TC-UNIT-MASK-002: khung O (AC-M01-02) ----------

// TC-UNIT-MASK-002: tâm radial render ở khung S đúng vị trí GeomMap O→S, orientation 6 + méo
#[test]
fn radial_center_follows_geom_map() {
    for dist in [
        DistortionModel::Poly3 { k1: -0.04 },
        DistortionModel::Ptlens {
            a: 0.01,
            b: -0.03,
            c: 0.02,
        },
    ] {
        let m = geom(SRC, 6, dist);
        assert_eq!(m.o_pixel_size(), [400, 600]);
        for c in [[0.5f32, 0.5], [0.2, 0.3], [0.83, 0.71]] {
            let want = m
                .oriented_to_source(c.map(f64::from))
                .expect("center in source");
            for level in 0..=2u8 {
                let (w, h) = (SRC.0 >> level, SRC.1 >> level);
                let a = eval(&disc(c, 0.08, 1.0), region(level, w, h), &m);
                let got = peak(&a, w as usize, level);
                let e = (got[0] - want[0]).hypot(got[1] - want[1]);
                assert!(e <= 0.5, "c={c:?} L{level}: {got:?} vs {want:?} ({e} px)");
            }
        }
    }
}

// TC-UNIT-MASK-002: rx = ry cho đường đồng mức tròn dù khung O không vuông (lệch trục ≤ 0,5 %)
#[test]
fn equal_radii_give_a_circle_in_o() {
    for exif in [1u8, 6] {
        let m = geom(SRC, exif, DistortionModel::None);
        let a = eval(&disc([0.5, 0.5], 0.2, 0.5), region(0, SRC.0, SRC.1), &m);
        let (w, h) = (SRC.0 as usize, SRC.1 as usize);
        let row: Vec<f32> = (0..w).map(|x| a[h / 2 * w + x]).collect();
        let col: Vec<f32> = (0..h).map(|y| a[y * w + w / 2]).collect();
        let half = |v: &[f32]| {
            let i = (v.len() / 2..v.len())
                .find(|&i| v[i] < 0.5)
                .expect("crossing");
            let x = (i - 1) as f32 + (v[i - 1] - 0.5) / (v[i - 1] - v[i]);
            x + 0.5 - v.len() as f32 / 2.0
        };
        let (rx, ry) = (half(&row), half(&col));
        assert!((rx / ry - 1.0).abs() <= 0.005, "exif {exif}: {rx} vs {ry}");
        // α = 0,5 tại d = 1 − f/2 = 0,75 ⇒ 0,75·0,2·600 = 90 px
        assert!((rx - 90.0).abs() < 0.1, "{rx}");
    }
}

// TC-UNIT-MASK-002: ROI là cửa sổ của toàn khung; level k lấy mẫu tại (i + ½)·2^k px L0
#[test]
fn region_offset_and_level_grid() {
    let m = geom((601, 401), 6, DistortionModel::Poly3 { k1: 0.03 });
    let s = disc([0.4, 0.6], 0.3, 0.7);
    let full = eval(&s, region(0, 601, 401), &m);
    let roi = RenderRegion {
        level: 0,
        x: 100,
        y: 50,
        w: 7,
        h: 5,
    };
    let tile = eval(&s, roi, &m);
    for (i, v) in tile.iter().enumerate() {
        assert_eq!(*v, full[(50 + i / 7) * 601 + 100 + i % 7]);
    }
    assert_eq!(m.s_to_o(2, [10.5, 7.5]), m.s_to_o(0, [42.0, 30.0]));
    // Cạnh lẻ: tâm pixel cuối của L3 nằm ngoài ảnh, kẹp về mép
    assert_eq!(m.s_to_o(3, [75.5, 50.5]), m.s_to_o(0, [601.0, 401.0]));
}

// TC-UNIT-MASK-002: vùng gập của profile (S không ánh xạ được về O) vẫn cho toạ độ hữu hạn
#[test]
fn folded_lens_region_stays_finite() {
    let m = geom(SRC, 6, DistortionModel::Poly3 { k1: -0.5 });
    assert!(m.source_to_oriented([0.5, 0.5]).is_none(), "cần ca gập");
    let u = m.s_to_o(0, [0.5, 0.5]);
    // EXIF 6: góc trên-trái S là góc trên-phải O
    assert!((u[0] - 1.0).abs() < 0.01 && u[1].abs() < 0.01, "{u:?}");
}

// ---------- TC-UNIT-MASK-003: linear, radial (AC-M01-03) ----------

const O: [u32; 2] = [6000, 4000];

fn ramp(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// u → ℓ (px O chia cạnh dài).
fn ell(u: UvO, o: [u32; 2]) -> [f64; 2] {
    let m = f64::from(o[0].max(o[1]));
    [
        f64::from(u[0]) * f64::from(o[0]) / m,
        f64::from(u[1]) * f64::from(o[1]) / m,
    ]
}

fn uv() -> impl Strategy<Value = UvO> {
    [-0.5f32..1.5, -0.5f32..1.5]
}

fn radius() -> impl Strategy<Value = f32> {
    const MIN: f32 = 0.001;
    // Proptest 1.12 can panic when its float sampler overshoots the lower bound.
    (0.0f32..1.0).prop_map(|t| (2.0 - MIN).mul_add(t, MIN))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    // TC-UNIT-MASK-003
    #[test]
    fn linear_matches_reference(p0 in uv(), p1 in uv(), u in uv(), portrait: bool) {
        let o = if portrait { [O[1], O[0]] } else { O };
        let (a, b, q) = (ell(p0, o), ell(p1, o), ell(u, o));
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = ((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
        let f = linear(p0, p1, o);
        prop_assert!((f64::from(f(u)) - ramp(t)).abs() <= 1e-6);
        prop_assert_eq!(f(p0), 1.0);
        prop_assert!(f(p1) <= 1e-6);
    }

    // TC-UNIT-MASK-003
    #[test]
    fn radial_matches_reference(
        c in uv(), u in uv(), rx in radius(), ry in radius(),
        angle in -180.0f32..=180.0, edge in 0.0f32..=1.0, level in 0u8..=4,
    ) {
        let (p, q) = (ell(c, O), ell(u, O));
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        // Xoay trục elip một góc `angle` rồi chiếu lên từng trục
        let th = f64::from(angle).to_radians();
        let (ax, ay) = ([th.cos(), th.sin()], [-th.sin(), th.cos()]);
        let ex = (dx * ax[0] + dy * ax[1]) / f64::from(rx);
        let ey = (dx * ay[0] + dy * ay[1]) / f64::from(ry);
        let w_aa = f64::from(1u32 << level) / f64::from(O[0]);
        let f = f64::from(edge).max(w_aa / f64::from(rx.min(ry)));
        let want = ramp(((ex * ex + ey * ey).sqrt() - (1.0 - f)) / f);
        let got = radial(c, [rx, ry], angle, edge, O, level)(u);
        prop_assert!((f64::from(got) - want).abs() <= 1e-6, "{} vs {}", got, want);
    }
}

// TC-UNIT-MASK-003: đơn điệu theo t/d, hai đầu mút, mọi `edge` 0..1
#[test]
fn gradients_are_monotonic_with_exact_ends() {
    let lin = linear([0.1, 0.5], [0.9, 0.5], O);
    let a: Vec<f32> = (0..=4000).map(|i| lin([i as f32 / 4000.0, 0.2])).collect();
    assert!(a.windows(2).all(|w| w[0] >= w[1]));
    assert_eq!((a[0], a[4000]), (1.0, 0.0));
    for e in 0..=10u8 {
        let r = radial([0.5, 0.5], [0.3, 0.2], 0.0, f32::from(e) / 10.0, O, 0);
        let a: Vec<f32> = (0..=4000)
            .map(|i| r([0.5 + i as f32 / 8000.0, 0.5]))
            .collect();
        assert!(a.windows(2).all(|w| w[0] >= w[1]), "edge {e}");
        assert_eq!((a[0], a[4000]), (1.0, 0.0), "edge {e}");
    }
}

// TC-UNIT-MASK-003: edge = 0 ⇒ mép rộng đúng 1 px ở mỗi level
#[test]
fn hard_radial_edge_is_one_pixel_wide() {
    for level in 0..=3u8 {
        let r = radial([0.5, 0.5], [0.2, 0.2], 0.0, 0.0, O, level);
        let px = f32::from(1u16 << level);
        // khoảng cách tới tâm (px L0); bán kính = 0,2·6000 = 1200
        let at = |d: f32| r([0.5 + d / 6000.0, 0.5]);
        assert!(at(1200.0 - 1.02 * px) == 1.0 && at(1200.0 + 0.02 * px) <= 1e-3);
        assert!((at(1200.0 - 0.5 * px) - 0.5).abs() < 0.01, "L{level}");
    }
}

// TC-UNIT-MASK-003: p0 = p1 không có hướng gradient ⇒ α = 0, không NaN
#[test]
fn degenerate_linear_has_no_effect() {
    let f = linear([0.3, 0.3], [0.3, 0.3], O);
    assert_eq!((f([0.3, 0.3]), f([0.9, 0.1])), (0.0, 0.0));
}

// ---------- TC-UNIT-MASK-004: luminance (AC-M01-04) ----------

/// Oklab → `Rec.2020` tuyến tính f32 (đầu vào N14).
fn rgb(lab: [f64; 3]) -> [f32; 3] {
    work().to_work(lab).map(|v| v as f32)
}

// TC-UNIT-MASK-004: thang xám 256 bậc Oklab L qua đúng đường đánh giá vùng
#[test]
fn luminance_range_on_grey_scale() {
    let ls: Vec<f64> = (0..256u32).map(|i| f64::from(i) / 255.0).collect();
    let img: Vec<[f32; 3]> = ls.iter().map(|&l| rgb([l, 0.0, 0.0])).collect();
    let s = Shape::Luminance {
        lo: 0.4,
        hi: 0.6,
        smooth: 0.2,
    };
    let m = geom(SRC, 1, DistortionModel::None);
    let a = eval_analytic(&s, region(0, 256, 1), &m, &img, &work()).expect("analytic");
    for (&l, &a) in ls.iter().zip(&a) {
        let want = (1.0 - ramp((l - 0.3) / 0.1)) * ramp((l - 0.6) / 0.1);
        assert!((f64::from(a) - want).abs() <= 1e-5, "L={l}: {a} vs {want}");
        if (0.401..=0.599).contains(&l) {
            assert_eq!(a, 1.0, "L={l}");
        } else if !(0.3..=0.7).contains(&l) {
            assert!(a <= 1e-6, "L={l}: {a}");
        }
    }
    assert!(a[..128].windows(2).all(|w| w[0] <= w[1]));
    assert!(a[128..].windows(2).all(|w| w[0] >= w[1]));
}

// TC-UNIT-MASK-004: smooth = 0 là cổng cứng gồm cả hai mút; L kẹp [0,1] cho HDR/âm
#[test]
fn luminance_hard_edges_and_clamp() {
    let f = luminance(0.25, 0.5, 0.0);
    assert_eq!([0.25, 0.4, 0.5].map(&f), [1.0; 3]);
    assert_eq!([0.0, 0.249, 0.501, 1.0].map(&f), [0.0; 4]);
    let top = luminance(0.8, 1.0, 0.2);
    assert_eq!(top(3.7), 1.0);
    let bottom = luminance(0.0, 0.1, 0.0);
    assert_eq!(bottom(-0.2), 1.0);
}

// ---------- TC-UNIT-MASK-005: color + eyedropper (AC-M01-05) ----------

fn lch(l: f64, c: f64, h_deg: f64) -> [f64; 3] {
    let (s, co) = h_deg.to_radians().sin_cos();
    [l, c * co, c * s]
}

// TC-UNIT-MASK-005: chọn theo màu, không theo sáng
#[test]
fn color_range_ignores_lightness() {
    const P: usize = 8; // cạnh patch
    let ls = [0.3, 0.4, 0.5, 0.65, 0.8];
    let patches: Vec<[f32; 3]> = [142.0, 55.0] // hàng xanh lá, hàng cam
        .iter()
        .flat_map(|&h| ls.map(|l| rgb(lch(l, 0.15, h))))
        .collect();
    let (w, h) = (P * 5, P * 2);
    let img: Vec<[f32; 3]> = (0..w * h)
        .map(|i| patches[i / w / P * 5 + i % w / P])
        .collect();
    let (wu, hu) = (w as u32, h as u32);
    let sample = sample_color(&work(), &img, wu, hu, [2 * 8 + 4, 4]);
    assert!((sample.l - 0.5).abs() < 1e-5, "{sample:?}");
    let m = geom(SRC, 1, DistortionModel::None);
    for smooth in [0.0f32, 0.2] {
        let s = Shape::Color {
            samples: vec![sample],
            range: 0.5,
            smooth,
        };
        let a = eval_analytic(&s, region(0, wu, hu), &m, &img, &work()).expect("analytic");
        let (green, orange) = a.split_at(w * P);
        assert!(green.iter().all(|&v| v >= 0.95));
        assert!(orange.iter().all(|&v| v <= 0.05));
    }
}

// TC-UNIT-MASK-005: đúng công thức d_i, r, s và lấy max trên các mẫu
#[test]
fn color_matches_reference_and_takes_best_sample() {
    let samples = [
        OklabSample {
            l: 0.5,
            a: 0.1,
            b: 0.0,
        },
        OklabSample {
            l: 0.7,
            a: -0.1,
            b: 0.05,
        },
    ];
    let (range, smooth) = (0.3f32, 0.4f32);
    let (r, s) = (0.30 * f64::from(range), 0.15 * f64::from(smooth) + 0.005);
    let f = color(&samples, range, smooth);
    let mut partial = 0;
    for i in 0..4000u32 {
        let k = |n: u32| f64::from(i * n % 101) / 101.0 - 0.5;
        let lab = [k(7) + 0.5, 0.5 * k(13), 0.5 * k(29)];
        let want = samples
            .iter()
            .map(|p| {
                let [dl, da, db] = [
                    0.25 * (lab[0] - f64::from(p.l)),
                    lab[1] - f64::from(p.a),
                    lab[2] - f64::from(p.b),
                ];
                ramp(((da * da + db * db + dl * dl).sqrt() - r) / s)
            })
            .fold(0.0, f64::max);
        let got = f64::from(f(lab));
        assert!((got - want).abs() <= 1e-6, "{lab:?}: {got} vs {want}");
        partial += u32::from(want > 0.01 && want < 0.99);
    }
    assert!(partial > 100, "quá ít ca ở sườn: {partial}");
}

// TC-UNIT-MASK-005: eyedropper = trung bình `RGB` tuyến tính 5×5, cửa sổ cắt ở mép ảnh
#[test]
fn eyedropper_averages_5x5() {
    let (w, h) = (16u32, 12u32);
    let ok = work();
    let img: Vec<[f32; 3]> = (0..w * h)
        .map(|i| [0.1 + 0.01 * (i % w) as f32, 0.2, 0.05 * (i / w) as f32])
        .collect();
    let check = |at: [u32; 2], mean: [f64; 3]| {
        let s = sample_color(&ok, &img, w, h, at);
        let want = ok.from_work(mean);
        for (g, w) in [s.l, s.a, s.b].into_iter().zip(want) {
            assert!((f64::from(g) - w).abs() < 1e-5, "{at:?}: {s:?} vs {want:?}");
        }
    };
    check([8, 6], [0.18, 0.2, 0.30]);
    check([0, 0], [0.11, 0.2, 0.05]); // cột/hàng 0..=2
    check([15, 11], [0.24, 0.2, 0.50]); // cột 13..=15, hàng 9..=11
}

// brush/ai không phải thành phần analytic
#[test]
fn raster_shapes_are_not_analytic() {
    let m = geom(SRC, 1, DistortionModel::None);
    let s = Shape::Brush {
        strokes: vec![],
        raster: None,
    };
    assert!(eval_analytic(&s, region(0, 4, 4), &m, &[], &work()).is_none());
}
