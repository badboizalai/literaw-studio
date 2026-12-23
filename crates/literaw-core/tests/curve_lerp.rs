//! SPEC-P06 — Amount `lerp_points` (REQ-P06-11, AC-P06-09, plan §2.8).

#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use literaw_core::nodes::curve::lerp::lerp_points;
use literaw_core::params::CurvePoints;

const IDENTITY: &[[f32; 2]] = &[];
const PRESET: &[[f32; 2]] = &[
    [0.0, 0.0],
    [0.25, 0.15],
    [0.5, 0.5],
    [0.75, 0.9],
    [1.0, 1.0],
];

fn eval_pts(pts: &CurvePoints, x: f64) -> f64 {
    // Đồng nhất khi rỗng; mẫu thử dùng nội suy tuyến tính trên các điểm đã biết.
    if pts.is_empty() {
        return x;
    }
    let f = |p: &[f32; 2]| f64::from(p[0]);
    for w in pts.windows(2) {
        let (x0, x1) = (f(&w[0]), f(&w[1]));
        if x >= x0 && x <= x1 {
            let t = (x - x0) / (x1 - x0);
            return f64::from(w[0][1]) * (1.0 - t) + f64::from(w[1][1]) * t;
        }
    }
    x
}

fn to_vec(pts: &[[f32; 2]]) -> CurvePoints {
    pts.to_vec()
}

// TC-UNIT-CRV-005
#[test]
fn t_zero_returns_a() {
    let a = to_vec(IDENTITY);
    let b = to_vec(PRESET);
    // t = 0 ⇒ C_A = đồng nhất ⇒ kết quả rỗng.
    assert!(lerp_points(&a, &b, 0.0).is_empty());
    let a2 = to_vec(PRESET);
    let out = lerp_points(&a2, &b, 0.0);
    for p in &out {
        assert!((f64::from(p[1]) - eval_pts(&a2, f64::from(p[0]))).abs() <= 1e-6);
    }
}

// TC-UNIT-CRV-005
#[test]
fn t_one_returns_b() {
    let a = to_vec(IDENTITY);
    let b = to_vec(PRESET);
    let out = lerp_points(&a, &b, 1.0);
    for x in [0.0, 0.1, 0.25, 0.4, 0.5, 0.8, 1.0] {
        let got = eval_pts(&out, x);
        let want = eval_pts(&b, x);
        assert!((got - want).abs() <= 1e-6, "x={x} got={got} want={want}");
    }
}

// TC-UNIT-CRV-005
#[test]
fn t_half_is_pointwise_average() {
    let a = to_vec(IDENTITY);
    let b = to_vec(PRESET);
    let out = lerp_points(&a, &b, 0.5);
    for x in [0.0, 0.2, 0.5, 0.9, 1.0] {
        let got = eval_pts(&out, x);
        let want = 0.5 * x + 0.5 * eval_pts(&b, x);
        assert!((got - want).abs() <= 1e-6, "x={x} got={got} want={want}");
    }
}

// TC-UNIT-CRV-005
#[test]
fn t_two_is_clamped_and_monotone() {
    let a = to_vec(PRESET);
    let b = to_vec(&[[0.0, 0.0], [0.5, 0.9], [1.0, 1.0]]);
    let out = lerp_points(&a, &b, 2.0);
    assert!(out.len() <= 16);
    let mut prev = f32::MIN;
    for p in &out {
        assert!((0.0..=1.0).contains(&p[1]), "y out of range: {p:?}");
        assert!(p[1] >= prev, "not monotone: {out:?}");
        prev = p[1];
    }
}

// TC-UNIT-CRV-005
#[test]
fn union_capped_at_sixteen_points() {
    let xs_a: Vec<[f32; 2]> = (0..10)
        .map(|i| [i as f32 / 10.0, i as f32 / 10.0])
        .collect();
    let xs_b: Vec<[f32; 2]> = (0..10).map(|i| [(i as f32 + 0.5) / 10.0, 0.5]).collect();
    let out = lerp_points(&xs_a, &xs_b, 0.5);
    assert!(out.len() <= 16);
}
