//! Curve space Π / Π⁻¹ and the shared perceptual luma — CPU reference
//! (SPEC-P06 REQ-P06-01/-02/-14, plan §2.3). Also used by P07, P08 and P09.

// f64 math narrowed to the pipeline's f32 is the intent here.
#![allow(clippy::cast_possible_truncation)]

use crate::drt::DrtV1;
use crate::primaries::{Vec3, mat_vec};
use crate::transfer::Transfer;

/// Rec.2020 luminance weights (plan §2.3).
const LUMA: Vec3 = [0.2627, 0.6780, 0.0593];
/// `pow` floor, the same as `drt_t` in WGSL.
const FLOOR: f64 = 1e-20;
/// Overshoot below this is rounding noise, not reported as a clamp.
const CLAMP_NOISE: f64 = 1e-6;

/// What [`decode`] needs besides `q`: the scale `s ≥ 1` and the negative
/// remainder `r ≤ 0` (inset space).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Residual {
    /// Highlight scale.
    pub s: f32,
    /// Negative part that bypasses the curve.
    pub r: [f32; 3],
}

/// NaN / ±Inf → 0.
fn finite(x: f32) -> f64 {
    if x.is_finite() { f64::from(x) } else { 0.0 }
}

/// DRT curve `T`.
fn t(d: &DrtV1, v: f64) -> f64 {
    let xc = v.max(FLOOR).powf(d.c);
    xc / (xc + d.k_pow_c())
}

/// `T⁻¹` on `[0, y_max]`.
fn t_inv(d: &DrtV1, y: f64) -> f64 {
    (d.k_pow_c() * y / (1.0 - y)).powf(1.0 / d.c)
}

/// sRGB OETF, extended odd.
fn e(y: f64) -> f64 {
    Transfer::Srgb.encode(y.abs()).copysign(y)
}

/// Inverse of [`e`].
fn e_inv(q: f64) -> f64 {
    Transfer::Srgb.decode(q.abs()).copysign(q)
}

/// Working Rec.2020 linear `x` → `q` (sRGB-encoded display). Non-finite → 0.
pub fn encode(drt: &DrtV1, x: [f32; 3]) -> ([f32; 3], Residual) {
    let v = mat_vec(&drt.m_in(), x.map(finite));
    let v_max = t_inv(drt, drt.y_max);
    let s = (v[0].max(v[1]).max(v[2]) / v_max).max(1.0);
    let v = v.map(|v| v / s);
    let y = mat_vec(&drt.m_in_inv(), v.map(|v| t(drt, v.max(0.0))));
    let res = Residual {
        s: s as f32,
        r: v.map(|v| v.min(0.0) as f32),
    };
    (y.map(|y| e(y) as f32), res)
}

/// `q'` → `x'`. The flag reports that `M_in · y'` had to be clamped to `[0, y_max]`.
pub fn decode(drt: &DrtV1, q: [f32; 3], res: Residual) -> ([f32; 3], bool) {
    let w = mat_vec(&drt.m_in(), q.map(|q| e_inv(finite(q))));
    let clamped = w
        .iter()
        .any(|&w| w < -CLAMP_NOISE || w > drt.y_max + CLAMP_NOISE);
    let v = [0, 1, 2].map(|i| t_inv(drt, w[i].clamp(0.0, drt.y_max)) + f64::from(res.r[i]));
    let x = mat_vec(&drt.m_in_inv(), v);
    (x.map(|x| (f64::from(res.s) * x) as f32), clamped)
}

/// Perceptual brightness `E(min(T(clamp(Y, 0, v_max)), y_max))`.
pub fn perceptual_luma(drt: &DrtV1, x: [f32; 3]) -> f32 {
    let x = x.map(finite);
    let y: f64 = (0..3).map(|i| LUMA[i] * x[i]).sum();
    e(t(drt, y.clamp(0.0, t_inv(drt, drt.y_max))).min(drt.y_max)) as f32
}

/// `Ψ⁻¹`: luminance for a perceptual brightness `p` (clamped to `[0, 1]`).
pub fn perceptual_luma_inv(drt: &DrtV1, p: f32) -> f32 {
    t_inv(drt, e_inv(finite(p).clamp(0.0, 1.0)).min(drt.y_max)) as f32
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp, clippy::cast_precision_loss)]

    use super::*;
    use crate::drt::DRT_V1;

    /// `-2⁻⁴`, `0`, then 31 log-spaced steps over `2⁻¹⁶…2¹⁶`.
    fn axis() -> Vec<f32> {
        let log = (0..31).map(|i| (-16.0 + i as f32 * 32.0 / 30.0).exp2());
        [-0.0625, 0.0].into_iter().chain(log).collect()
    }

    /// Error of Π then Π⁻¹ relative to the largest channel of `x`.
    fn round_trip_error(x: [f32; 3]) -> f32 {
        let (q, res) = encode(&DRT_V1, x);
        let (back, _) = decode(&DRT_V1, q, res);
        let scale = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let err = (0..3).fold(0.0f32, |m, i| m.max((back[i] - x[i]).abs()));
        if scale == 0.0 { err } else { err / scale }
    }

    /// CHG-0026: 1e-5 while `max_c (M_in·x)_c <= 16`, 1e-4 above (f32 rounding of `q` near `v_max`).
    fn tolerance(x: [f32; 3]) -> f32 {
        let v = mat_vec(&DRT_V1.m_in(), x.map(finite));
        if v[0].max(v[1]).max(v[2]) <= 16.0 {
            1e-5
        } else {
            1e-4
        }
    }

    // TC-UNIT-CRV-001: identity round-trip on the 33³ log-spaced grid
    #[test]
    fn round_trip_33_cubed() {
        let a = axis();
        assert_eq!(a.len(), 33);
        let mut worst = (0.0, [0.0; 3]);
        let mut over = 0;
        for &r in &a {
            for &g in &a {
                for &b in &a {
                    let err = round_trip_error([r, g, b]) / tolerance([r, g, b]);
                    over += u32::from(err > 1.0);
                    if err > worst.0 || err.is_nan() {
                        worst = (err, [r, g, b]);
                    }
                }
            }
        }
        assert!(worst.0 <= 1.0, "{over} over; worst (err/tol) {worst:?}");
    }

    // TC-UNIT-CRV-001: identity round-trip on the grey ramp
    #[test]
    fn grey_ramp() {
        let mut worst = (0.0, 0.0);
        for i in 0..=32 * 64 {
            let x = (-16.0 + i as f32 / 64.0).exp2();
            let err = round_trip_error([x; 3]) / tolerance([x; 3]);
            if err > worst.0 {
                worst = (err, x);
            }
        }
        assert!(worst.0 <= 1.0, "grey ramp worst (err/tol) {worst:?}");
    }

    // TC-UNIT-CRV-001: fixed grey value, s > 1 recovery
    #[test]
    fn grey_value_and_scale() {
        let (q, res) = encode(&DRT_V1, [0.1845; 3]);
        assert!(q.iter().all(|q| (q - 0.4667).abs() <= 1e-4), "{q:?}");
        assert_eq!(res.r, [0.0; 3]);
        let (_, res) = encode(&DRT_V1, [1000.0, 10.0, 1.0]);
        assert!(res.s > 1.0);
        assert!(round_trip_error([1000.0, 10.0, 1.0]) <= tolerance([1000.0, 10.0, 1.0]));
    }

    // TC-UNIT-CRV-001: NaN / ±Inf act as 0 and everything stays finite (REQ-P06-14)
    #[test]
    fn non_finite_inputs() {
        let v = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -65536.0,
            1_048_576.0,
        ];
        for a in v {
            for b in v {
                let x = [a, b, 0.5];
                let zeroed = x.map(|c| if c.is_finite() { c } else { 0.0 });
                let (q, res) = encode(&DRT_V1, x);
                assert_eq!((q, res), encode(&DRT_V1, zeroed));
                let (back, _) = decode(&DRT_V1, q, res);
                let (bad, _) = decode(&DRT_V1, x, res);
                let luma = [perceptual_luma(&DRT_V1, x), perceptual_luma_inv(&DRT_V1, a)];
                let mut all = q.iter().chain(&back).chain(&bad).chain(&luma);
                assert!(all.all(|c| c.is_finite()), "{x:?}");
            }
        }
    }

    // TC-UNIT-CRV-001: out-of-range curve output is clamped and flagged
    #[test]
    fn decode_flags_clamp() {
        let (q, res) = encode(&DRT_V1, [0.1845; 3]);
        assert!(!decode(&DRT_V1, q, res).1);
        assert!(decode(&DRT_V1, [1.2; 3], res).1);
        assert!(decode(&DRT_V1, [-0.2; 3], res).1);
    }

    // TC-UNIT-CRV-001: perceptual_luma ↔ perceptual_luma_inv
    #[test]
    fn luma_round_trip() {
        let top = perceptual_luma(&DRT_V1, [1e6; 3]);
        for i in 0..=4096 {
            let p = i as f32 / 4096.0;
            let y = perceptual_luma_inv(&DRT_V1, p);
            let back = perceptual_luma(&DRT_V1, [y; 3]);
            assert!((back - p.min(top)).abs() <= 1e-5, "p={p} back={back}");
        }
        let g = perceptual_luma(&DRT_V1, [0.1845; 3]);
        assert!((g - 0.4667).abs() <= 1e-4, "{g}");
    }
}
