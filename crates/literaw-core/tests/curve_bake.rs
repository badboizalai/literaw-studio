//! SPEC-P06 — Fade, hợp thành, bake 3×4096, `lut_lookup` (REQ-P06-06/-07/-10).

use literaw_core::nodes::curve::pchip::Pchip;
use literaw_core::nodes::curve::{CURVE_CONSTS, CurveResolved, LUT_SIZE, lut_lookup};
use literaw_core::params::{Curve, CurvePoints};
use proptest::prelude::*;

fn resolve(c: &Curve) -> CurveResolved {
    CurveResolved::from_params(c, &CURVE_CONSTS)
}

fn pts255(p: &[(u8, u8)]) -> CurvePoints {
    p.iter()
        .map(|&(x, y)| [f32::from(x) / 255.0, f32::from(y) / 255.0])
        .collect()
}

// TC-UNIT-CRV-004
#[test]
fn fade_lifts_black_keeps_white() {
    let c = resolve(&Curve {
        lift_blacks: 25,
        ..Curve::default()
    });
    assert!(!c.is_identity());
    let lut = c.bake();
    for ch in 0..3 {
        assert!((lut_lookup(&lut[..], ch, 0.0) - 0.05).abs() <= 1e-6);
        assert!((lut_lookup(&lut[..], ch, 1.0) - 1.0).abs() <= 1e-6);
    }
}

// TC-UNIT-CRV-004
#[test]
fn preset_vn_kem_01_is_non_decreasing() {
    let c = resolve(&Curve {
        rgb: pts255(&[(0, 15), (64, 70), (192, 200), (255, 250)]),
        ..Curve::default()
    });
    let lut = c.bake();
    assert!((f64::from(lut[0]) - 15.0 / 255.0).abs() <= 1e-6);
    for ch in lut.chunks_exact(LUT_SIZE) {
        assert!(ch.windows(2).all(|w| w[1] >= w[0]));
    }
}

// TC-UNIT-CRV-004: L_c = C_c ∘ F ∘ C_rgb ∘ P (Q-P06-05).
#[test]
fn composition_order() {
    let mut p = Curve {
        rgb: vec![[0.0, 0.0], [0.5, 0.7], [1.0, 1.0]],
        b: vec![[0.0, 0.1], [0.3, 0.2], [1.0, 0.9]],
        lift_blacks: 50,
        ..Curve::default()
    };
    p.parametric.shadows = 100;
    let c = resolve(&p);
    let rgb = Pchip::new(&p.rgb).unwrap();
    let blue = Pchip::new(&p.b).unwrap();
    let b = c.fade_b;
    for q in [0.0, 0.125, 0.4, 0.9, 1.0] {
        let f = b + (1.0 - b) * rgb.eval(c.parametric.eval(q));
        assert!((c.eval_channel(0, q) - f).abs() <= 1e-12);
        assert!((c.eval_channel(2, q) - blue.eval(f)).abs() <= 1e-12);
    }
}

// TC-UNIT-CRV-004 (REQ-P06-10)
#[test]
fn identity_and_extrapolation() {
    let c = resolve(&Curve::default());
    assert!(c.is_identity());
    let lut = c.bake();
    for q in [-0.1_f32, 0.0, 0.3, 1.0, 1.1] {
        for ch in 0..3 {
            assert!((lut_lookup(&lut[..], ch, q) - q).abs() <= 1e-6, "q={q}");
        }
    }
}

/// Điểm ngẫu nhiên: x cách nhau ≥ 0,01 như editor (plan §2.7); rỗng = đồng nhất.
fn arb_points() -> impl Strategy<Value = CurvePoints> {
    let pts = prop::collection::btree_map(0u8..=100, 0.0f32..=1.0, 2..=16).prop_map(|m| {
        m.into_iter()
            .map(|(x, y)| [f32::from(x) / 100.0, y])
            .collect::<CurvePoints>()
    });
    prop_oneof![1 => Just(CurvePoints::new()), 3 => pts]
}

prop_compose! {
    fn arb_curve()(
        rgb in arb_points(), r in arb_points(), g in arb_points(), b in arb_points(),
        a in prop::array::uniform4(-100i16..=100),
        s in (5u8..=30, 35u8..=65, 70u8..=95),
        lift_blacks in 0i16..=100,
    ) -> Curve {
        let mut c = Curve { rgb, r, g, b, lift_blacks, ..Curve::default() };
        let p = &mut c.parametric;
        [p.highlights, p.lights, p.darks, p.shadows] = a;
        p.splits = [s.0, s.1, s.2].map(|v| f32::from(v) / 100.0);
        c
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    // TC-UNIT-CURVE-006
    #[test]
    fn bake_matches_direct(
        p in arb_curve(),
        qs in prop::collection::vec(0.0f32..=1.0, 100),
    ) {
        let c = resolve(&p);
        let lut = c.bake();
        for ch in 0..3 {
            let l = &lut[ch * LUT_SIZE..][..LUT_SIZE];
            for (i, &v) in l.iter().enumerate() {
                let q = f64::from(u16::try_from(i).unwrap()) / 4095.0;
                prop_assert!((f64::from(v) - c.eval_channel(ch, q)).abs() <= 1e-5);
            }
            for &q in &qs {
                let got = f64::from(lut_lookup(&lut[..], ch, q));
                let err = (got - c.eval_channel(ch, f64::from(q))).abs();
                prop_assert!(err <= 2e-4, "ch={ch} q={q} err={err}");
            }
            // Ngoại suy liên tục tại 0 và 1, theo hệ số góc đoạn cuối.
            for (edge, out, n) in [(0.0_f32, -0.1_f32, 0), (1.0, 1.1, LUT_SIZE - 2)] {
                let step = lut_lookup(&lut[..], ch, out) - lut_lookup(&lut[..], ch, edge);
                let want = (l[n + 1] - l[n]) * 4095.0 * (out - edge);
                prop_assert!((step - want).abs() <= 1e-3 * want.abs().max(1e-3));
            }
        }
    }
}
