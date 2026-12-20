//! DRT v1 — output tone transform, CPU reference (SPEC-P05 REQ-P05-18, plan §7).
//! `F(x) = M_in⁻¹ · T(M_in · x)`; the GPU twin is `literaw-gpu/shaders/color/common.wgsl`.

// f64 math narrowed to the pipeline's f32 is the intent here.
#![allow(clippy::cast_possible_truncation)]

use crate::primaries::{Mat3, mat_vec};

/// Mixed into the cache keys of N18 / N09 / N06-RGB; bump when the formula changes.
pub const IMPL_VERSION: &str = "drt-v1.0";

/// Rec.2020 luminance weights of the inset (plan §7.1); they sum to 1, so greys stay grey.
const LUMA: [f64; 3] = [0.2627, 0.6780, 0.0593];

/// DRT v1 constant set.
#[derive(Debug, Clone, Copy)]
pub struct DrtV1 {
    /// Curve exponent.
    pub c: f64,
    /// Per-channel inset towards luminance.
    pub inset: [f64; 3],
    /// Fixed point of the curve.
    pub grey: f64,
    /// Upper clamp of the curve inverse.
    pub y_max: f64,
}

/// The only DRT v1 constants (no user parameters).
pub const DRT_V1: DrtV1 = DrtV1 {
    c: 1.4,
    inset: [0.12, 0.12, 0.12],
    grey: 0.1845,
    y_max: 1.0 - 1.0 / 1024.0,
};

impl DrtV1 {
    /// `k^c = g^(c−1)·(1 − g)`, which gives `T(g) = g`.
    pub fn k_pow_c(&self) -> f64 {
        self.grey.powf(self.c - 1.0) * (1.0 - self.grey)
    }

    /// Inset matrix (row-major): row c = `(1 − s_c)·e_c + s_c·wᵀ`.
    pub fn m_in(&self) -> Mat3 {
        let s = self.inset;
        [0, 1, 2].map(|r| [0, 1, 2].map(|c| s[r] * LUMA[c] + if r == c { 1.0 - s[r] } else { 0.0 }))
    }

    /// Outset = inverse of the inset.
    pub fn m_in_inv(&self) -> Mat3 {
        // Sherman–Morrison on `diag(1 − s) + s·wᵀ`.
        let u = self.inset.map(|s| s / (1.0 - s));
        let den = 1.0 + (0..3).map(|i| LUMA[i] * u[i]).sum::<f64>();
        [0, 1, 2].map(|r| {
            [0, 1, 2].map(|c| {
                let diag = if r == c { 1.0 } else { 0.0 };
                (diag - u[r] * LUMA[c] / den) / (1.0 - self.inset[c])
            })
        })
    }
}

/// Scene-linear Rec.2020 → display-linear Rec.2020. Negative / NaN after the inset ⇒ 0.
pub fn forward(x: [f32; 3], d: &DrtV1) -> [f32; 3] {
    let k_c = d.k_pow_c();
    // `1 / (1 + k^c·x^−c)` is T(x) without the ∞/∞ case; `max` also maps NaN to 0.
    let t = mat_vec(&d.m_in(), x.map(f64::from)).map(|v| 1.0 / (1.0 + k_c * v.max(0.0).powf(-d.c)));
    mat_vec(&d.m_in_inv(), t).map(|v| v as f32)
}

/// Analytic inverse of [`forward`]; `M_in · y` is clamped to `[0, y_max]` as in the WGSL.
pub fn inverse(y: [f32; 3], d: &DrtV1) -> [f32; 3] {
    let k = d.k_pow_c().powf(1.0 / d.c);
    let u = mat_vec(&d.m_in(), y.map(f64::from)).map(|v| {
        let v = v.max(0.0).min(d.y_max);
        k * (v / (1.0 - v)).powf(1.0 / d.c)
    });
    mat_vec(&d.m_in_inv(), u).map(|v| v as f32)
}

/// The 128-byte `DrtParams` uniform: `m_in`, `m_in_inv` (3 padded columns each),
/// `(c, k^c, 1/c, k)`, `(grey, y_max, version, 0)`.
///
/// `bytemuck::cast` it into `literaw_core::nodes::wb::DrtParamsGpu` (this crate
/// cannot name that type: core depends on colour).
pub fn gpu_params(d: &DrtV1) -> [f32; 32] {
    let k_c = d.k_pow_c();
    let mut p = [0.0; 32];
    for (at, m) in [(0, d.m_in()), (12, d.m_in_inv())] {
        for col in 0..3 {
            for row in 0..3 {
                p[at + col * 4 + row] = m[row][col] as f32;
            }
        }
    }
    let curve = [d.c, k_c, 1.0 / d.c, k_c.powf(1.0 / d.c)];
    p[24..28].copy_from_slice(&curve.map(|v| v as f32));
    p[28..].copy_from_slice(&[d.grey as f32, d.y_max as f32, 1.0, 0.0]);
    p
}

#[cfg(test)]
mod tests {
    // Exact bit layout and small-integer → f32 casts are the point of these tests.
    #![allow(clippy::float_cmp, clippy::cast_precision_loss)]

    use super::*;
    use crate::transfer::Transfer;

    const Y_MAX: f32 = 1.0 - 1.0 / 1024.0;

    fn grid33() -> impl Iterator<Item = [f32; 3]> {
        let v = |i: u32| i as f32 / 32.0 * Y_MAX;
        (0..33 * 33 * 33).map(move |n| [v(n % 33), v(n / 33 % 33), v(n / 1089)])
    }

    fn assert_close(a: [f32; 3], b: [f32; 3], tol: f32) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < tol, "{a:?} != {b:?}");
        }
    }

    // TC-UNIT-TONE-003: round-trip on the 33³ grid, both directions
    #[test]
    fn round_trip_33_cubed() {
        for p in grid33() {
            assert_close(forward(inverse(p, &DRT_V1), &DRT_V1), p, 1e-5);
            assert_close(inverse(forward(p, &DRT_V1), &DRT_V1), p, 1e-5);
        }
    }

    // TC-UNIT-TONE-003: F(grey) = grey; grey ramp is monotonic, neutral and in [0, 1)
    #[test]
    fn grey_fixed_point_and_ramp() {
        let g = DRT_V1.grey as f32;
        assert_close(forward([g; 3], &DRT_V1), [g; 3], 1e-6);
        let mut prev = -1.0;
        for i in 0..=24 * 64 {
            let x = (-16.0 + i as f32 / 64.0).exp2();
            let y = forward([x; 3], &DRT_V1);
            assert_close(y, [y[0]; 3], 1e-6);
            assert!(y[0] > prev && y[0] >= 0.0 && y[0] < 1.0, "x={x} y={y:?}");
            prev = y[0];
        }
    }

    // TC-UNIT-TONE-003: plan §7.1 reference values, sRGB 8-bit ± 1 LSB
    #[test]
    fn reference_table() {
        let table = [
            (-6.0, 2.0),
            (-4.0, 15.0),
            (-2.0, 50.0),
            (0.0, 119.0),
            (1.0, 165.0),
            (2.0, 205.0),
            (3.0, 232.0),
            (4.0, 245.0),
            (6.0, 254.0),
        ];
        for (ev, want) in table {
            let x = (DRT_V1.grey * f64::exp2(ev)) as f32;
            let y = f64::from(forward([x; 3], &DRT_V1)[0]);
            let got = (Transfer::Srgb.encode(y) * 255.0).round();
            assert!((got - want).abs() <= 1.0, "{ev} EV: {got} != {want}");
        }
    }

    // TC-UNIT-TONE-003: no NaN/Inf on negative, zero, NaN and 2¹⁶ input
    #[test]
    fn stress_inputs_stay_finite() {
        let v = [-1.0, -1e-6, 0.0, 1.0, 65536.0, f32::NAN];
        for r in v {
            for g in v {
                for b in v {
                    let x = [r, g, b];
                    let out = [forward(x, &DRT_V1), inverse(x, &DRT_V1)];
                    assert!(out.iter().flatten().all(|c| c.is_finite()), "{x:?} {out:?}");
                }
            }
        }
    }

    // TC-UNIT-TONE-003: uniform layout — column-major mat3x3 with vec4 columns
    #[test]
    fn gpu_params_layout() {
        let p = gpu_params(&DRT_V1);
        let (m, inv) = (DRT_V1.m_in(), DRT_V1.m_in_inv());
        for col in 0..3 {
            for row in 0..3 {
                assert_eq!(p[col * 4 + row], m[row][col] as f32);
                assert_eq!(p[12 + col * 4 + row], inv[row][col] as f32);
            }
            assert_eq!((p[col * 4 + 3], p[12 + col * 4 + 3]), (0.0, 0.0));
        }
        let k_c = DRT_V1.k_pow_c();
        let curve = [
            1.4,
            k_c as f32,
            (1.0 / 1.4) as f32,
            k_c.powf(1.0 / 1.4) as f32,
        ];
        assert_eq!(p[24..28], curve);
        assert_eq!(p[28..32], [0.1845, Y_MAX, 1.0, 0.0]);
    }
}
