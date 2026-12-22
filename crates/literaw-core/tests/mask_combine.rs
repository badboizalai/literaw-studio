//! SPEC-M01 T-M01-03 — đại số kết hợp và chuỗi contrast → smooth → feather → invert → opacity.
#![allow(clippy::expect_used, clippy::cast_precision_loss, clippy::float_cmp)] // tests only
use literaw_core::mask::combine::{combine, combine_components};
use literaw_core::mask::feather::{FeatherPlan, blur, resample, sigma_l};
use literaw_core::mask::refine::{EdgeAwareSmoother, JointBilateral, contrast, run_chain};
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::mask::CombineOp::{Add, Intersect, Subtract};
use literaw_core::params::mask::{Component, Mask};
use proptest::prelude::*;
use serde_json::json;

const P99_MAX: f32 = 2.0 / 255.0;

fn unit() -> impl Strategy<Value = f32> {
    prop_oneof![8 => 0.0f32..=1.0, 1 => Just(0.0f32), 1 => Just(1.0f32)]
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-6
}

fn component(op: &str, invert: bool, opacity: u8) -> Component {
    serde_json::from_value(json!({
        "cid": "c1", "op": op, "type": "linear", "p0": [0, 0], "p1": [1, 1],
        "invert": invert, "opacity": opacity
    }))
    .expect("component json")
}

/// Mask chỉ mang tham số của chuỗi (hình gốc không dùng ở đây).
fn mask(contrast: f32, smooth: f32, feather: u8, invert: bool, opacity: u8) -> Mask {
    serde_json::from_value(json!({
        "id": "m1", "type": "linear", "p0": [0, 0], "p1": [1, 1],
        "refine": {"contrast": contrast, "smooth": smooth},
        "feather": feather, "invert": invert, "opacity": opacity
    }))
    .expect("mask json")
}

// ---------- TC-UNIT-MASK-009: đại số (AC-M01-08) ----------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-MASK-009
    #[test]
    fn combine_algebra(a in unit(), b in unit(), c in unit()) {
        for op in [Add, Subtract, Intersect] {
            prop_assert!((0.0..=1.0).contains(&combine(op, a, b)));
        }
        for op in [Add, Intersect] {
            prop_assert!(near(combine(op, a, b), combine(op, b, a)));
            prop_assert!(near(
                combine(op, combine(op, a, b), c),
                combine(op, a, combine(op, b, c))
            ));
        }
        prop_assert!(near(combine(Subtract, a, b), combine(Intersect, a, 1.0 - b)));
        prop_assert!(near(combine(Add, a, 0.0), a));
        prop_assert!(near(combine(Intersect, a, 1.0), a));
        prop_assert!(combine(Add, a, b) >= a.max(b) - 1e-6);
    }
}

// TC-UNIT-MASK-009: invert rồi opacity trên từng thành phần, áp trái → phải từ thành phần gốc
#[test]
fn components_fold_left_to_right() {
    let add = component("add", false, 50);
    let sub = component("subtract", true, 100);
    let mut a = [0.2f32, 1.0];
    combine_components(&mut a, &[(&add, &[0.8, 0.0]), (&sub, &[0.25, 1.0])]);
    // add: b = 0,4 → 0,2 + 0,4 − 0,08 = 0,52; subtract: b = 0,75 → 0,52·0,25 = 0,13
    assert!(near(a[0], 0.13), "{}", a[0]);
    assert!(near(a[1], 1.0), "{}", a[1]);

    // invert trước opacity: (1 − 0,25)·0,4 = 0,3, không phải 1 − 0,1
    let mut b = [1.0f32];
    combine_components(&mut b, &[(&component("intersect", true, 40), &[0.25])]);
    assert!(near(b[0], 0.3), "{}", b[0]);
}

// ---------- TC-UNIT-MASK-010: contrast/feather/invert/opacity (AC-M01-09) ----------

/// Độ phủ của nửa trái `x < edge` (px L0) trên lưới level `k`.
fn half_plane(w0: usize, h0: usize, edge: f32, k: u8) -> Plane {
    let s = 1usize << k;
    Plane::from_fn(w0.div_ceil(s), h0.div_ceil(s), |x, _| {
        ((edge - (x * s) as f32) / s as f32).clamp(0.0, 1.0)
    })
}

/// Trung bình 2×2, cạnh lẻ lặp biên (REQ-P11-01).
fn box_down(p: &Plane, levels: u8) -> Plane {
    (0..levels).fold(p.clone(), |p, _| {
        Plane::from_fn(p.w.div_ceil(2), p.h.div_ceil(2), |x, y| {
            let (x0, y0) = (2 * x, 2 * y);
            let (x1, y1) = ((x0 + 1).min(p.w - 1), (y0 + 1).min(p.h - 1));
            (p.at(x0, y0) + p.at(x1, y0) + p.at(x0, y1) + p.at(x1, y1)) / 4.0
        })
    })
}

/// Khoảng cách giữa hai điểm cắt 90 % và 10 % của hàng đầu (α giảm theo x).
fn width_10_90(row: &[f32]) -> f32 {
    let cross = |t: f32| {
        let i = row.iter().position(|&v| v < t).expect("crossing");
        (i - 1) as f32 + (row[i - 1] - t) / (row[i - 1] - row[i])
    };
    cross(0.1) - cross(0.9)
}

/// Chạy cả chuỗi trên cạnh cứng `W × 16`, trả hàng đầu ở L0.
fn edge_row(m: &Mask, w: usize) -> Vec<f32> {
    let plan = FeatherPlan::new(m.feather, u32::try_from(w).expect("w"), 0);
    let src = half_plane(w, 16, (w / 2) as f32, plan.level);
    let out = run_chain(&src, &[], m, &NoSmooth, &plan, 0, [0, 0, w, 1]);
    out.data
}

struct NoSmooth;
impl EdgeAwareSmoother for NoSmooth {
    fn smooth(&self, _: &mut [f32], _: &[[f32; 3]], _: u32, _: u32, _: f32) {
        panic!("smooth = 0 must not call the smoother");
    }
}

// TC-UNIT-MASK-010: độ rộng 10–90 % = 2,563σ ± 5 % ở mọi nhánh (tại chỗ và level thô)
#[test]
fn feather_width_matches_sigma() {
    const W: usize = 6000;
    for f in [15u8, 20, 25, 50, 75, 100] {
        let sigma = 0.02 * (f32::from(f) / 100.0).powi(2) * W as f32;
        assert!((sigma_l(f) * W as f32 - sigma).abs() < 1e-3);
        let got = width_10_90(&edge_row(&mask(0.0, 0.0, f, false, 100), W));
        let want = 2.563 * sigma;
        assert!((got / want - 1.0).abs() <= 0.05, "f={f}: {got} vs {want}");
    }
}

// TC-UNIT-MASK-010: feather = 0 giữ nguyên cạnh cứng; độ rộng tăng nghiêm ngặt theo feather
#[test]
fn feather_zero_is_identity_and_width_is_monotonic() {
    let hard = edge_row(&mask(0.0, 0.0, 0, false, 100), 4000);
    assert!(
        hard.iter()
            .enumerate()
            .all(|(x, &v)| v == if x < 2000 { 1.0 } else { 0.0 })
    );
    let widths: Vec<f32> = (10..=100)
        .step_by(5)
        .map(|f| width_10_90(&edge_row(&mask(0.0, 0.0, f, false, 100), 4000)))
        .collect();
    assert!(widths.windows(2).all(|w| w[0] < w[1]), "{widths:?}");
}

// TC-UNIT-MASK-010: level làm việc — thô nhất còn σ_k ≥ 4 px, độc lập level render; σ nhỏ ⇒ tại chỗ
#[test]
fn feather_plan_picks_level() {
    for o_long in [1024u32, 4000, 6000, 9504] {
        for f in 0..=100u8 {
            let s0 = sigma_l(f) * o_long as f32;
            for r in 0..=4u8 {
                let p = FeatherPlan::new(f, o_long, r);
                assert!((p.sigma_px * f32::from(1u16 << p.level) - s0).abs() <= 1e-3);
                if s0 >= 4.0 {
                    assert!((4.0..8.0).contains(&p.sigma_px), "{p:?}");
                    assert_eq!(p, FeatherPlan::new(f, o_long, 0));
                } else {
                    assert_eq!(p.level, r);
                    assert!(p.halo() <= 12);
                }
            }
        }
    }
}

fn disc(w: usize, h: usize) -> Plane {
    let (cx, cy, r) = (w as f32 * 0.47, h as f32 * 0.52, h as f32 * 0.31);
    Plane::from_fn(w, h, |x, y| {
        let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
        f32::from(u8::from(d < r))
    })
}

fn p99(a: &Plane, b: &Plane) -> f32 {
    assert_eq!((a.w, a.h), (b.w, b.h));
    let mut d: Vec<f32> = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(a, b)| (a - b).abs())
        .collect();
    d.sort_by(f32::total_cmp);
    d[(d.len() - 1) * 99 / 100]
}

// TC-UNIT-MASK-010: level k + bicubic so với Gauss trực tiếp ở L0, |Δα| p99 ≤ 2/255
#[test]
fn coarse_feather_matches_l0() {
    let (w, h) = (1024usize, 683usize);
    let l0 = disc(w, h);
    for (f, k) in [(70u8, 1u8), (100, 2)] {
        let plan = FeatherPlan::new(f, 1024, 0);
        assert_eq!(plan.level, k);
        let coarse = blur(&box_down(&l0, k), plan.sigma_px);
        let got = resample(&coarse, k, 0, [0, 0, w, h]);
        let d = p99(&got, &blur(&l0, sigma_l(f) * 1024.0));
        assert!(d <= P99_MAX, "f={f}: p99 {d}");
    }
}

// TC-UNIT-MASK-010: preview L1/L2/L3 so với export L0 thu nhỏ, cả chuỗi, |Δα| p99 ≤ 2/255
#[test]
fn preview_matches_export() {
    let (w, h) = (3000usize, 1000usize);
    let l0 = disc(w, h);
    let check = &|f: u8| {
        let m = mask(0.0, 0.0, f, true, 80);
        let render = |r: u8| {
            let plan = FeatherPlan::new(f, 3000, r);
            let (rw, rh) = (w.div_ceil(1 << r), h.div_ceil(1 << r));
            let src = box_down(&l0, plan.level);
            run_chain(&src, &[], &m, &NoSmooth, &plan, r, [0, 0, rw, rh])
        };
        let export = render(0);
        for r in 1..=3u8 {
            let d = p99(&render(r), &box_down(&export, r));
            assert!(d <= P99_MAX, "f={f} L{r}: p99 {d}");
        }
    };
    std::thread::scope(|s| {
        for f in [0u8, 25, 30, 50, 100] {
            s.spawn(move || check(f));
        }
    });
}

// TC-UNIT-MASK-010: contrast = 1 thu hẹp dải 10–90 % ≥ 3×, giữ điểm 0,5, c = 0 là đồng nhất
#[test]
fn contrast_narrows_transition() {
    let ramp: Vec<f32> = (0..=1000).map(|i| 1.0 - i as f32 / 1000.0).collect();
    let hard: Vec<f32> = ramp.iter().map(|&a| contrast(a, 1.0)).collect();
    assert!(width_10_90(&ramp) >= 3.0 * width_10_90(&hard));
    assert!(near(contrast(0.5, 1.0), 0.5));
    assert!(ramp.iter().all(|&a| near(contrast(a, 0.0), a)));
}

// TC-UNIT-MASK-010: thứ tự cố định contrast → feather → invert → opacity (REQ-M01-11)
#[test]
fn chain_order_is_fixed() {
    const W: usize = 4000;
    // contrast chạy trước feather nên không làm hẹp dải feather của cạnh cứng
    let soft = width_10_90(&edge_row(&mask(0.0, 0.0, 50, false, 100), W));
    let both = width_10_90(&edge_row(&mask(1.0, 0.0, 50, false, 100), W));
    assert!((soft - both).abs() < 1e-3);
    // invert trước opacity: trong mask 0, ngoài mask 0,4
    let inv = edge_row(&mask(0.0, 0.0, 50, true, 40), W);
    assert!(near(inv[0], 0.0) && near(inv[W - 1], 0.4));
    // invert = 1 − α
    let a = edge_row(&mask(0.0, 0.0, 50, false, 100), W);
    let b = edge_row(&mask(0.0, 0.0, 50, true, 100), W);
    assert!(a.iter().zip(&b).all(|(a, b)| near(a + b, 1.0)));
}

// ---------- Joint bilateral (REQ-M01-11, Q6) ----------

const RED: [f32; 3] = [0.63, 0.22, 0.13];
const BLUE: [f32; 3] = [0.45, -0.03, -0.31];

// TC-UNIT-MASK-010: làm mượt trong vùng cùng màu, không lan qua biên của guide
#[test]
fn joint_bilateral_keeps_guide_edges() {
    let (w, h) = (64usize, 16usize);
    let jb = JointBilateral::at_level(4000, 0); // σ_s = 4 px khi strength = 1
    let step = Plane::from_fn(w, h, |x, _| f32::from(u8::from(x < 32)));
    let edge: Vec<[f32; 3]> = (0..w * h)
        .map(|i| if i % w < 32 { RED } else { BLUE })
        .collect();
    let flat = vec![RED; w * h];
    let run = |src: &Plane, guide: &[[f32; 3]], strength: f32| {
        let mut a = src.data.clone();
        jb.smooth(&mut a, guide, 64, 16, strength);
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
        a
    };
    let max_diff = |a: &[f32], b: &[f32]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max)
    };
    assert!(max_diff(&run(&step, &edge, 1.0), &step.data) <= 1e-3);
    assert!(max_diff(&run(&step, &flat, 1.0), &step.data) > 0.3);
    assert_eq!(run(&step, &flat, 0.0), step.data);
    assert_eq!(run(&step, &flat, 1e-30), step.data); // σ² tràn dưới về 0 không được sinh NaN
    // nhiễu ô bàn cờ trong vùng cùng màu bị san phẳng
    let noisy = Plane::from_fn(w, h, |x, y| 0.4 + 0.2 * ((x + y) % 2) as f32);
    let out = run(&noisy, &flat, 1.0);
    assert!(out.iter().all(|v| (v - 0.5).abs() < 0.02));
}

// TC-UNIT-MASK-010: tile có halo cho kết quả bit-identical với toàn khung (nhánh tại chỗ)
#[test]
fn tile_with_halo_matches_full_frame() {
    let (w, h) = (300usize, 200usize);
    let m = mask(0.2, 1.0, 35, false, 100);
    let plan = FeatherPlan::new(m.feather, 1000, 0);
    let jb = JointBilateral::at_level(1000, plan.level);
    let halo = (plan.halo() + jb.halo(m.refine.smooth)) as usize;
    let src = disc(w, h);
    let guide = Plane::from_fn(w, h, |x, y| {
        0.5 + 0.1 * ((x * 7 + y * 3) as f32 * 0.05).sin()
    });
    let lab = |p: &Plane| p.data.iter().map(|&l| [l, 0.0, 0.0]).collect::<Vec<_>>();
    let roi = [100usize, 60, 64, 64];
    let full = run_chain(&src, &lab(&guide), &m, &jb, &plan, 0, roi);
    let cut = |p: &Plane| p.crop(100 - halo, 60 - halo, 64 + 2 * halo, 64 + 2 * halo);
    let tile_roi = [halo, halo, 64, 64];
    let tile = run_chain(&cut(&src), &lab(&cut(&guide)), &m, &jb, &plan, 0, tile_roi);
    assert!(plan.sigma_px > 0.0 && halo > 0);
    assert!(
        full.data
            .iter()
            .zip(&tile.data)
            .all(|(a, b)| a.to_bits() == b.to_bits())
    );
}
