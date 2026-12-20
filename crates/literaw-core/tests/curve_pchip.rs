//! SPEC-P06 — PCHIP (REQ-P06-03) và kiểm tra `curve.*` (REQ-P06-04).

#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use literaw_core::nodes::curve::pchip::{CurveError, Pchip, check_points};
use literaw_core::params::{CurvePoints, DevelopParams, ParamError};
use proptest::prelude::*;

fn pchip(pts: &[[f32; 2]]) -> Pchip {
    Pchip::new(&pts.to_vec()).unwrap()
}

/// 2..=16 điểm, x tăng nghiêm ngặt (lưới 1e-6), y bất kỳ trong [0, 1].
fn points() -> impl Strategy<Value = CurvePoints> {
    (
        proptest::collection::btree_set(0u32..=1_000_000, 2..=16),
        proptest::collection::vec(0.0f32..=1.0, 16),
    )
        .prop_map(|(xs, ys)| {
            xs.into_iter()
                .zip(ys)
                .map(|(x, y)| [x as f32 / 1e6, y])
                .collect()
        })
}

// TC-UNIT-CURVE-001
#[test]
fn diagonal_is_identity() {
    let f = pchip(&[[0.0, 0.0], [1.0, 1.0]]);
    for i in 0..=1000 {
        let x = f64::from(i) / 1000.0;
        assert!((f.eval(x) - x).abs() <= 1e-6, "f({x}) = {}", f.eval(x));
    }
    assert!(Pchip::new(&Vec::new()).is_none());
}

// TC-UNIT-CURVE-001 (plan §2.4: công thức nút trong và đầu mút 3 điểm)
#[test]
fn matches_hand_computed_slopes() {
    // h = 0,5/0,5; δ = 0,5/1,5 ⇒ d = [0, 0,75, 2] ⇒ f(0,25) = 0,078125; f(0,75) = 0,546875.
    let f = pchip(&[[0.0, 0.0], [0.5, 0.25], [1.0, 1.0]]);
    assert!((f.eval(0.25) - 0.078_125).abs() <= 1e-9);
    assert!((f.eval(0.75) - 0.546_875).abs() <= 1e-9);
}

// TC-UNIT-CURVE-003 (hằng ngoài [x_0, x_n])
#[test]
fn constant_outside_range_and_decreasing_allowed() {
    let f = pchip(&[[0.2, 0.9], [0.8, 0.1]]);
    for (x, y) in [(-1.0, 0.9), (0.0, 0.9), (0.9, 0.1), (2.0, 0.1)] {
        assert!((f.eval(x) - y).abs() <= 1e-6);
    }
    assert!(!f.is_non_decreasing_data());
    assert!(pchip(&[[0.0, 0.1], [1.0, 0.1]]).is_non_decreasing_data());
    assert!(f.eval(f64::NAN).is_nan());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-CURVE-002
    #[test]
    fn non_decreasing_data_gives_non_decreasing_curve(pts in points()) {
        let mut ys: Vec<f32> = pts.iter().map(|p| p[1]).collect();
        ys.sort_by(f32::total_cmp);
        let pts: CurvePoints = pts.iter().zip(ys).map(|(p, y)| [p[0], y]).collect();
        let f = pchip(&pts);
        prop_assert!(f.is_non_decreasing_data());
        let mut prev = f.eval(-0.1);
        for i in 0..=512 {
            let v = f.eval(f64::from(i) / 512.0);
            prop_assert!(v >= prev - 1e-9, "giảm tại {i}: {prev} -> {v}");
            prev = v;
        }
    }

    // TC-UNIT-CURVE-003
    #[test]
    fn passes_through_every_point(pts in points()) {
        let f = pchip(&pts);
        for [x, y] in pts {
            prop_assert!((f.eval(f64::from(x)) - f64::from(y)).abs() <= 1e-6);
        }
    }

    // TC-UNIT-CURVE-004
    #[test]
    fn no_overshoot(pts in points()) {
        let f = pchip(&pts);
        for w in pts.windows(2) {
            let (x0, x1) = (f64::from(w[0][0]), f64::from(w[1][0]));
            let lo = f64::from(w[0][1].min(w[1][1])) - 1e-9;
            let hi = f64::from(w[0][1].max(w[1][1])) + 1e-9;
            for i in 0..=64 {
                let v = f.eval(x0 + (x1 - x0) * f64::from(i) / 64.0);
                prop_assert!(v >= lo && v <= hi, "{v} ngoài [{lo}, {hi}]");
            }
        }
    }
}

fn diag(n: usize) -> CurvePoints {
    (0..n).map(|i| [i as f32 / 20.0, i as f32 / 20.0]).collect()
}

fn constraint(path: &str, rule: &'static str) -> ParamError {
    ParamError::Constraint {
        path: path.into(),
        rule,
    }
}

// TC-UNIT-CURVE-005
#[test]
fn check_points_limits() {
    assert_eq!(check_points(&Vec::new()), Ok(()));
    assert_eq!(check_points(&diag(16)), Ok(()));
    assert_eq!(
        check_points(&diag(17)),
        Err((16, CurveError::TooManyPoints))
    );
    assert_eq!(
        check_points(&vec![[0.5, 0.5]]),
        Err((0, CurveError::SinglePoint))
    );
    assert_eq!(
        check_points(&vec![[0.0, 0.0], [0.5, 0.1], [0.5, 0.9]]),
        Err((2, CurveError::NotStrictlyIncreasing))
    );
    assert_eq!(
        check_points(&vec![[0.0, 0.0], [1.0, 1.2]]),
        Err((1, CurveError::OutOfRange))
    );
    assert_eq!(
        check_points(&vec![[f32::NAN, 0.0], [1.0, 1.0]]),
        Err((0, CurveError::NonFinite))
    );
}

fn validate_rgb(pts: CurvePoints) -> Result<(), ParamError> {
    let mut p = DevelopParams::default();
    p.curve.rgb = pts;
    p.validate()
}

// TC-UNIT-CRV-002 (ParamError ⇒ E_INVALID_ARG ở IPC, SPEC-F04)
#[test]
fn validate_reports_json_pointer() {
    assert_eq!(
        validate_rgb(diag(17)),
        Err(constraint("/curve/rgb", "max_items"))
    );
    assert_eq!(
        validate_rgb(vec![[0.5, 0.5]]),
        Err(constraint("/curve/rgb", "single_point"))
    );
    assert_eq!(
        validate_rgb(vec![[0.5, 0.1], [0.5, 0.9]]),
        Err(constraint("/curve/rgb", "strictly_increasing"))
    );
    assert_eq!(
        validate_rgb(vec![[0.0, 0.0], [1.0, 1.2]]),
        Err(ParamError::Range {
            path: "/curve/rgb/1/1".into(),
            min: 0.0,
            max: 1.0
        })
    );
    assert_eq!(
        validate_rgb(vec![[0.0, 0.0], [f32::NAN, 1.0]]),
        Err(ParamError::NonFinite {
            path: "/curve/rgb/1/0".into()
        })
    );
    // y giảm hợp lệ (Q-P06-02).
    assert_eq!(validate_rgb(vec![[0.0, 1.0], [1.0, 0.0]]), Ok(()));

    let mut p = DevelopParams::default();
    p.curve.b = vec![[0.0, 0.0]];
    assert_eq!(p.validate(), Err(constraint("/curve/b", "single_point")));

    for splits in [[0.4, 0.35, 0.75], [0.4, 0.4, 0.75], [0.25, 0.6, 0.6]] {
        let mut p = DevelopParams::default();
        p.curve.parametric.splits = splits;
        assert_eq!(
            p.validate(),
            Err(constraint(
                "/curve/parametric/splits",
                "strictly_increasing"
            )),
            "{splits:?}"
        );
    }
}
