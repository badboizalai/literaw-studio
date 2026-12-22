//! SPEC-P06 — Parametric curve (REQ-P06-05, AC-P06-04).

use literaw_core::nodes::curve::CURVE_CONSTS;
use literaw_core::nodes::curve::parametric::ParametricCurve;
use proptest::prelude::*;

const DEFAULT_SPLITS: [f32; 3] = [0.25, 0.5, 0.75];

fn build(a: [i16; 4], splits: [f32; 3]) -> ParametricCurve {
    let [highlights, lights, darks, shadows] = a;
    ParametricCurve::new(highlights, lights, darks, shadows, splits, &CURVE_CONSTS)
}

fn check_shape(p: &ParametricCurve) -> Result<(), TestCaseError> {
    prop_assert!(p.eval(0.0).abs() <= 1e-12);
    prop_assert!((p.eval(1.0) - 1.0).abs() <= 1e-12);
    let mut prev = p.eval(0.0);
    for i in 1..4096 {
        let y = p.eval(f64::from(i) / 4095.0);
        prop_assert!(y > prev, "i = {i}: {y} <= {prev}");
        prev = y;
    }
    Ok(())
}

/// Dải split của P02 (`/curve/parametric/splits`), tăng nghiêm ngặt.
fn splits() -> impl Strategy<Value = [f32; 3]> {
    (0.05f32..=0.45, 0.30f32..=0.70, 0.55f32..=0.95)
        .prop_filter("tăng nghiêm ngặt", |&(a, b, c)| a < b && b < c)
        .prop_map(|(a, b, c)| [a, b, c])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-CRV-003
    #[test]
    fn endpoints_fixed_and_strictly_increasing(
        a in proptest::array::uniform4(-100i16..=100),
        s in splits(),
    ) {
        check_shape(&build(a, s))?;
    }
}

// TC-UNIT-CRV-003: điểm chia sát nhau nhất mà f32 biểu diễn được (vùng rộng 1 ulp).
#[test]
fn one_ulp_regions_stay_monotone() {
    let s = [0.45f32, 0.45f32.next_up(), 0.55];
    for a in [[100, -100, 100, -100], [-100, 100, -100, 100]] {
        check_shape(&build(a, s)).unwrap_or_else(|e| panic!("{e}"));
    }
}

// TC-UNIT-CRV-003
#[test]
fn all_zero_is_identity() {
    let p = build([0; 4], [0.1, 0.6, 0.9]);
    for i in 0..=4095 {
        let q = f64::from(i) / 4095.0;
        assert!((p.eval(q) - q).abs() <= 1e-6);
    }
}

// TC-UNIT-CRV-003
#[test]
fn shadows_full_lifts_first_region_centre() {
    let p = build([0, 0, 0, 100], DEFAULT_SPLITS);
    assert!((p.eval(0.125) - 0.175).abs() <= 1e-4, "{}", p.eval(0.125));
}
