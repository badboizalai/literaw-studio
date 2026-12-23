//! SPEC-P06 — `curve_sample` core (REQ-P06-12, AC-P06-10): 4 × 257 samples match the bake.

#![allow(clippy::cast_precision_loss, clippy::field_reassign_with_default)] // test-only fixtures

use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, lut_lookup};
use literaw_core::params::{Curve, validate_curve};

fn resolve(c: &Curve) -> CurveResolved {
    CurveResolved::from_params(c, &CURVE_CONSTS)
}

fn moderate_rgb() -> Curve {
    let mut c = Curve {
        lift_blacks: 30,
        ..Curve::default()
    };
    c.rgb = vec![[0.0, 0.0], [0.25, 0.15], [0.7, 0.85], [1.0, 1.0]];
    c.parametric.highlights = -40;
    c.parametric.shadows = 25;
    c
}

fn with_channels() -> Curve {
    let mut c = Curve {
        lift_blacks: 10,
        ..Curve::default()
    };
    c.r = vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]];
    c.g = vec![[0.0, 0.05], [0.5, 0.45], [1.0, 1.0]];
    c.b = vec![[0.0, 0.0], [0.4, 0.5], [1.0, 0.95]];
    c
}

// TC-UNIT-CRV-006
#[test]
fn rgb_samples_match_bake_within_1e6() {
    let c = moderate_rgb();
    let lut = resolve(&c).bake();
    let s = resolve(&c).sample_257();
    assert_eq!(s.rgb.len(), 257);
    for i in 0..257 {
        let q = i as f32 / 256.0;
        // With no per-channel curves, bake channel 0 is exactly F ∘ C_rgb ∘ P.
        assert!(
            (s.rgb[i] - lut_lookup(&lut[..], 0, q)).abs() <= 1e-6,
            "i={i}"
        );
    }
}

// TC-UNIT-CRV-006
#[test]
fn channel_samples_match_bake_within_1e6() {
    let c = with_channels();
    let lut = resolve(&c).bake();
    let s = resolve(&c).sample_257();
    for i in 0..257 {
        let q = i as f32 / 256.0;
        assert!(
            (s.r[i] - lut_lookup(&lut[..], 0, q)).abs() <= 1e-6,
            "r i={i}"
        );
        assert!(
            (s.g[i] - lut_lookup(&lut[..], 1, q)).abs() <= 1e-6,
            "g i={i}"
        );
        assert!(
            (s.b[i] - lut_lookup(&lut[..], 2, q)).abs() <= 1e-6,
            "b i={i}"
        );
    }
}

// TC-UNIT-CRV-006 — invalid curve ⇒ error (mapped to E_INVALID_ARG at the IPC boundary)
#[test]
fn validate_curve_rejects_bad_input() {
    assert!(validate_curve(&moderate_rgb()).is_ok());
    let mut nan = Curve::default();
    nan.rgb = vec![[0.0, 0.0], [f32::NAN, 0.5], [1.0, 1.0]];
    assert!(validate_curve(&nan).is_err());
    let mut unsorted = Curve::default();
    unsorted.r = vec![[0.0, 0.0], [0.6, 0.5], [0.4, 0.9]];
    assert!(validate_curve(&unsorted).is_err());
    let mut lift = Curve::default();
    lift.lift_blacks = 101;
    assert!(validate_curve(&lift).is_err());
}
