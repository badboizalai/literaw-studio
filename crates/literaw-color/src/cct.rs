//! Planckian locus, CCT ↔ CIE xy, and CIE 1960 Duv (SPEC-P04 plan §3.3, SPEC-P05 plan §2).
//!
//! Shared by SPEC-P04 (DNG camera model neutral↔xy) and SPEC-P05 (white balance temp/tint).
//!
//! The Planckian locus is computed directly from Planck's radiation law (`c2 = 1.4388e-2 m·K`,
//! CIE 15:2018 / ITS-90) integrated against the CIE 1931 2° standard observer (380–780 nm, 5 nm).
//! Inversion (`cct_duv_from_xy`) uses a precomputed mired-uniform locus table (Ohno 2014 style)
//! followed by bracketed root-finding on the exact CIE 1960 uv orthogonality condition.

use std::sync::OnceLock;

use crate::primaries::Xy;

/// Minimum supported correlated color temperature in Kelvin.
pub const MIN_CCT: f64 = 1667.0;
/// Maximum supported correlated color temperature in Kelvin.
pub const MAX_CCT: f64 = 100_000.0;

/// Second radiation constant c2 in µm·K (CIE 15:2018, ITS-90: 1.4388e-2 m·K).
const C2_UM_K: f64 = 14_388.0;
/// Default fallback temperature (D65-adjacent) for non-finite inputs.
const DEFAULT_CCT: f64 = 6504.0;
/// Number of mired-uniform samples in the coarse inversion table.
const TABLE_LEN: usize = 128;

/// CIE 1931 2° Standard Colorimetric Observer CMFs (x̄, ȳ, z̄) from 380 nm to 780 nm in 5 nm steps.
const CIE_1931_CMF_5NM: [[f64; 3]; 81] = [
    [0.001368, 0.000039, 0.006450], // 380 nm
    [0.002236, 0.000064, 0.010550], // 385 nm
    [0.004243, 0.000120, 0.020050], // 390 nm
    [0.007650, 0.000217, 0.036210], // 395 nm
    [0.014310, 0.000396, 0.067850], // 400 nm
    [0.023190, 0.000640, 0.110200], // 405 nm
    [0.043510, 0.001210, 0.207400], // 410 nm
    [0.077630, 0.002180, 0.371300], // 415 nm
    [0.134380, 0.004000, 0.645600], // 420 nm
    [0.214770, 0.007300, 1.039050], // 425 nm
    [0.283900, 0.011600, 1.385600], // 430 nm
    [0.328500, 0.016840, 1.622960], // 435 nm
    [0.348280, 0.023000, 1.747060], // 440 nm
    [0.348060, 0.029800, 1.782600], // 445 nm
    [0.336200, 0.038000, 1.772110], // 450 nm
    [0.318700, 0.048000, 1.744100], // 455 nm
    [0.290800, 0.060000, 1.669200], // 460 nm
    [0.251100, 0.073900, 1.528100], // 465 nm
    [0.195360, 0.090980, 1.287640], // 470 nm
    [0.142100, 0.112600, 1.041900], // 475 nm
    [0.095640, 0.139020, 0.812950], // 480 nm
    [0.057950, 0.169300, 0.616200], // 485 nm
    [0.032010, 0.208020, 0.465180], // 490 nm
    [0.014700, 0.258600, 0.353300], // 495 nm
    [0.004900, 0.323000, 0.272000], // 500 nm
    [0.002400, 0.407300, 0.212300], // 505 nm
    [0.009300, 0.503000, 0.158200], // 510 nm
    [0.029100, 0.608200, 0.111700], // 515 nm
    [0.063270, 0.710000, 0.078250], // 520 nm
    [0.109600, 0.793200, 0.057250], // 525 nm
    [0.165500, 0.862000, 0.042160], // 530 nm
    [0.225750, 0.914850, 0.029840], // 535 nm
    [0.290400, 0.954000, 0.020300], // 540 nm
    [0.359700, 0.980300, 0.013400], // 545 nm
    [0.433450, 0.994950, 0.008750], // 550 nm
    [0.512050, 1.000000, 0.005750], // 555 nm
    [0.594500, 0.995000, 0.003900], // 560 nm
    [0.678400, 0.978600, 0.002750], // 565 nm
    [0.762100, 0.952000, 0.002100], // 570 nm
    [0.842500, 0.915400, 0.001800], // 575 nm
    [0.916300, 0.870000, 0.001650], // 580 nm
    [0.978600, 0.816300, 0.001400], // 585 nm
    [1.026300, 0.757000, 0.001100], // 590 nm
    [1.056700, 0.694900, 0.001000], // 595 nm
    [1.062200, 0.631000, 0.000800], // 600 nm
    [1.045600, 0.566800, 0.000600], // 605 nm
    [1.002600, 0.503000, 0.000340], // 610 nm
    [0.938400, 0.441200, 0.000240], // 615 nm
    [0.854450, 0.381000, 0.000190], // 620 nm
    [0.751400, 0.321000, 0.000100], // 625 nm
    [0.642400, 0.265000, 0.000050], // 630 nm
    [0.541900, 0.217000, 0.000030], // 635 nm
    [0.447900, 0.175000, 0.000020], // 640 nm
    [0.360800, 0.138200, 0.000010], // 645 nm
    [0.283500, 0.107000, 0.000000], // 650 nm
    [0.218700, 0.081600, 0.000000], // 655 nm
    [0.164900, 0.061000, 0.000000], // 660 nm
    [0.121200, 0.044580, 0.000000], // 665 nm
    [0.087400, 0.032000, 0.000000], // 670 nm
    [0.063600, 0.023200, 0.000000], // 675 nm
    [0.046770, 0.017000, 0.000000], // 680 nm
    [0.032900, 0.011920, 0.000000], // 685 nm
    [0.022700, 0.008210, 0.000000], // 690 nm
    [0.015840, 0.005723, 0.000000], // 695 nm
    [0.011359, 0.004102, 0.000000], // 700 nm
    [0.008111, 0.002929, 0.000000], // 705 nm
    [0.005790, 0.002091, 0.000000], // 710 nm
    [0.004109, 0.001484, 0.000000], // 715 nm
    [0.002899, 0.001047, 0.000000], // 720 nm
    [0.002049, 0.000740, 0.000000], // 725 nm
    [0.001440, 0.000520, 0.000000], // 730 nm
    [0.001000, 0.000361, 0.000000], // 735 nm
    [0.000690, 0.000249, 0.000000], // 740 nm
    [0.000476, 0.000172, 0.000000], // 745 nm
    [0.000332, 0.000120, 0.000000], // 750 nm
    [0.000235, 0.000085, 0.000000], // 755 nm
    [0.000166, 0.000060, 0.000000], // 760 nm
    [0.000117, 0.000042, 0.000000], // 765 nm
    [0.000083, 0.000030, 0.000000], // 770 nm
    [0.000059, 0.000021, 0.000000], // 775 nm
    [0.000042, 0.000015, 0.000000], // 780 nm
];

fn clamp_cct(t_k: f64) -> f64 {
    if t_k.is_nan() {
        DEFAULT_CCT
    } else {
        t_k.clamp(MIN_CCT, MAX_CCT)
    }
}

/// Evaluate Planckian CIE 1960 `(u, v)` and its derivative `(du/dβ, dv/dβ)` at `β = 1/T`.
fn planck_uv_deriv(beta: f64) -> (f64, f64, f64, f64) {
    let (mut sum_x, mut sum_y, mut sum_z) = (0.0, 0.0, 0.0);
    let (mut dx, mut dy, mut dz) = (0.0, 0.0, 0.0);

    for (i, &[xb, yb, zb]) in CIE_1931_CMF_5NM.iter().enumerate() {
        let lam_um = 0.380 + f64::from(u32::try_from(i).unwrap_or(0)) * 0.005;
        let c2_over_lam = C2_UM_K / lam_um;
        let em1 = (c2_over_lam * beta).exp_m1();
        let lam_inv5 = lam_um.powi(-5);
        let spd = lam_inv5 / em1;
        let dspd = -spd * c2_over_lam * (1.0 + 1.0 / em1);

        sum_x += spd * xb;
        sum_y += spd * yb;
        sum_z += spd * zb;
        dx += dspd * xb;
        dy += dspd * yb;
        dz += dspd * zb;
    }

    let denom = sum_x + 15.0 * sum_y + 3.0 * sum_z;
    let d_denom = dx + 15.0 * dy + 3.0 * dz;
    let u = 4.0 * sum_x / denom;
    let v = 6.0 * sum_y / denom;
    let du = (4.0 * dx - u * d_denom) / denom;
    let dv = (6.0 * dy - v * d_denom) / denom;
    (u, v, du, dv)
}

/// CIE 1960 `(u, v)` → CIE 1931 `xy`.
fn uv_to_xy(u: f64, v: f64) -> Xy {
    let denom = 2.0 * u - 8.0 * v + 4.0;
    if !denom.is_finite() || denom.abs() < 1e-15 {
        return planck_xy(DEFAULT_CCT);
    }
    Xy::new(3.0 * u / denom, 2.0 * v / denom)
}

/// CIE 1931 `xy` → CIE 1960 `(u, v)`. Returns `None` if degenerate/non-finite.
fn xy_to_uv(xy: Xy) -> Option<(f64, f64)> {
    if !xy.x.is_finite() || !xy.y.is_finite() {
        return None;
    }
    let denom = -2.0 * xy.x + 12.0 * xy.y + 3.0;
    if !denom.is_finite() || denom.abs() < 1e-15 {
        return None;
    }
    Some((4.0 * xy.x / denom, 6.0 * xy.y / denom))
}

/// Unit normal `(n_u, n_v)` perpendicular to the Planckian locus pointing **above** it (green).
/// Since `du/dβ > 0` and `dv/dβ > 0` as `β = 1/T` increases, rotating `+90°` gives `(-dv, +du)`
/// with `n_u < 0` and `n_v > 0`.
fn unit_normal_above(du: f64, dv: f64) -> (f64, f64) {
    let len = du.hypot(dv);
    (-dv / len, du / len)
}

/// Coarse mired-uniform Planckian locus table `(beta, u, v)`.
fn locus_table() -> &'static [(f64, f64, f64); TABLE_LEN] {
    static TABLE: OnceLock<[(f64, f64, f64); TABLE_LEN]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let beta_min = 1.0 / MAX_CCT;
        let beta_max = 1.0 / MIN_CCT;
        let denom = f64::from(u32::try_from(TABLE_LEN - 1).unwrap_or(1));
        std::array::from_fn(|i| {
            let frac = f64::from(u32::try_from(i).unwrap_or(0)) / denom;
            let beta = beta_min + (beta_max - beta_min) * frac;
            let (u, v, _, _) = planck_uv_deriv(beta);
            (beta, u, v)
        })
    })
}

/// Chromaticity on the CIE 15:2018 Planckian locus at `t_k` (clamped to `[1667, 100_000]` K).
pub fn planck_xy(t_k: f64) -> Xy {
    let beta = 1.0 / clamp_cct(t_k);
    let (u, v, _, _) = planck_uv_deriv(beta);
    uv_to_xy(u, v)
}

/// Chromaticity at correlated color temperature `t_k` (K) and signed CIE 1960 `duv`
/// (positive = above locus / greener; negative = below locus / magenta).
pub fn xy_from_cct_duv(t_k: f64, duv: f64) -> Xy {
    let beta = 1.0 / clamp_cct(t_k);
    let duv = if duv.is_finite() { duv } else { 0.0 };
    let (u0, v0, du, dv) = planck_uv_deriv(beta);
    let (nu, nv) = unit_normal_above(du, dv);
    uv_to_xy(u0 + duv * nu, v0 + duv * nv)
}

/// Invert CIE `xy` to `(cct_k, duv)` in `[MIN_CCT, MAX_CCT]` K, with CIE 1960 `duv`
/// (positive = above locus / greener).
pub fn cct_duv_from_xy(xy: Xy) -> (f64, f64) {
    let Some((u, v)) = xy_to_uv(xy) else {
        return (DEFAULT_CCT, 0.0);
    };

    let table = locus_table();
    let mut best_idx = 0usize;
    let mut best_d2 = f64::INFINITY;
    for (i, &(_, tu, tv)) in table.iter().enumerate() {
        let d2 = (u - tu).mul_add(u - tu, (v - tv) * (v - tv));
        if d2 < best_d2 {
            best_d2 = d2;
            best_idx = i;
        }
    }

    let mut lo = table[best_idx.saturating_sub(1)].0;
    let mut hi = table[(best_idx + 1).min(TABLE_LEN - 1)].0;

    // Derivative of 0.5 * ((u_P(β) - u)^2 + (v_P(β) - v)^2) with respect to β.
    let grad = |beta: f64| {
        let (pu, pv, du, dv) = planck_uv_deriv(beta);
        (pu - u).mul_add(du, (pv - v) * dv)
    };

    let glo = grad(lo);
    let ghi = grad(hi);
    let beta = if glo >= 0.0 {
        lo
    } else if ghi <= 0.0 {
        hi
    } else {
        for _ in 0..52 {
            let mid = 0.5 * (lo + hi);
            if (hi - lo) < 1e-14 {
                break;
            }
            if grad(mid) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };

    let (u0, v0, du, dv) = planck_uv_deriv(beta);
    let (nu, nv) = unit_normal_above(du, dv);
    let diff_u = u - u0;
    let diff_v = v - v0;
    let dist = diff_u.hypot(diff_v);
    let duv = if diff_u.mul_add(nu, diff_v * nv) < 0.0 {
        -dist
    } else {
        dist
    };
    ((1.0 / beta).clamp(MIN_CCT, MAX_CCT), duv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primaries::{D50_XY, D65_XY};

    // TC-UNIT-COLOR-025: planck_xy matches CIE 15:2018 (±1e-4) at key temperatures
    #[test]
    fn planck_xy_matches_cie_15_2018_table() {
        // CIE 15:2018 Planckian locus (CIE 1931 2° observer, c2 = 1.4388e-2 m·K).
        let cases = [
            (2000.0, 0.52669, 0.41331),
            (2856.0, 0.44754, 0.40744),
            (4000.0, 0.38045, 0.37676),
            (5000.0, 0.34510, 0.35162),
            (6504.0, 0.31347, 0.32360),
            (10_000.0, 0.28065, 0.28835),
        ];
        for (t_k, exp_x, exp_y) in cases {
            let got = planck_xy(t_k);
            assert!(
                (got.x - exp_x).abs() <= 1e-4 && (got.y - exp_y).abs() <= 1e-4,
                "T={t_k} K: got ({:.6}, {:.6}), expected ({exp_x:.5}, {exp_y:.5})",
                got.x,
                got.y
            );
        }
    }

    // TC-UNIT-COLOR-025: round-trip CCT ≤ 1 K across 2000–20000 K and Duv ∈ [-0.05, +0.05]
    #[test]
    fn round_trip_cct_duv_within_1k() {
        let duvs = [-0.05, -0.02, -0.005, 0.0, 0.005, 0.02, 0.05];
        for step in 0..=72 {
            let t_k = 2000.0 + f64::from(step) * 250.0; // 2000..=20000 K
            let on_locus = planck_xy(t_k);
            let zero_duv = xy_from_cct_duv(t_k, 0.0);
            assert!(
                (on_locus.x - zero_duv.x).abs() < 1e-12 && (on_locus.y - zero_duv.y).abs() < 1e-12,
                "duv=0 mismatch at T={t_k}"
            );
            for duv in duvs {
                let xy = xy_from_cct_duv(t_k, duv);
                let (t_out, duv_out) = cct_duv_from_xy(xy);
                assert!(
                    (t_out - t_k).abs() <= 1.0,
                    "T={t_k}, duv={duv}: round-trip T={t_out} (err={})",
                    (t_out - t_k).abs()
                );
                assert!(
                    (duv_out - duv).abs() <= 1e-5,
                    "T={t_k}, duv={duv}: round-trip duv={duv_out} (err={})",
                    (duv_out - duv).abs()
                );
            }
        }
    }

    // TC-UNIT-COLOR-025: Duv sign convention — positive = above locus (green), negative = magenta
    #[test]
    fn duv_sign_positive_is_green_above_locus() {
        // CIE D65 and D50 lie above the Planckian locus (Duv ≈ +0.0032).
        let (t65, duv65) = cct_duv_from_xy(D65_XY);
        assert!((t65 - 6505.0).abs() < 5.0, "D65 CCT={t65}");
        assert!(duv65 > 0.0025 && duv65 < 0.0040, "D65 Duv={duv65}");

        let (t50, duv50) = cct_duv_from_xy(D50_XY);
        assert!((t50 - 5002.0).abs() < 5.0, "D50 CCT={t50}");
        assert!(duv50 > 0.0025 && duv50 < 0.0040, "D50 Duv={duv50}");

        // Perturbing y upward (greener) from Planck 5500 K yields Duv > 0; downward yields Duv < 0.
        let p = planck_xy(5500.0);
        let (_, duv_green) = cct_duv_from_xy(Xy::new(p.x, p.y + 0.01));
        let (_, duv_magenta) = cct_duv_from_xy(Xy::new(p.x, p.y - 0.01));
        assert!(duv_green > 0.0, "expected positive Duv, got {duv_green}");
        assert!(
            duv_magenta < 0.0,
            "expected negative Duv, got {duv_magenta}"
        );

        // Forward direction matches: positive Duv moves y upward (greener).
        let xy_pos = xy_from_cct_duv(5500.0, 0.02);
        let xy_neg = xy_from_cct_duv(5500.0, -0.02);
        assert!(xy_pos.y > p.y && xy_neg.y < p.y);
    }

    // TC-UNIT-COLOR-025: boundary clamping [1667, 100000] K, monotonicity, non-finite safety
    #[test]
    fn boundary_clamping_and_monotonicity() {
        let lo = planck_xy(MIN_CCT);
        let below = planck_xy(500.0);
        assert_eq!(lo, below);

        let hi = planck_xy(MAX_CCT);
        let above = planck_xy(500_000.0);
        assert_eq!(hi, above);

        // Monotonic decrease of x and y with increasing temperature.
        let mut prev = planck_xy(MIN_CCT);
        for t in [
            2000.0, 2856.0, 4000.0, 5500.0, 6504.0, 10_000.0, 25_000.0, MAX_CCT,
        ] {
            let cur = planck_xy(t);
            assert!(cur.x < prev.x, "x not decreasing at T={t}");
            assert!(cur.y < prev.y || t <= 2200.0, "y not decreasing at T={t}");
            prev = cur;
        }

        // Non-finite inputs must never panic or return NaN/Inf.
        for bad_t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let xy = planck_xy(bad_t);
            assert!(xy.x.is_finite() && xy.y.is_finite());
            let xy2 = xy_from_cct_duv(bad_t, f64::NAN);
            assert!(xy2.x.is_finite() && xy2.y.is_finite());
        }
        for bad_xy in [
            Xy::new(f64::NAN, 0.3),
            Xy::new(0.3, f64::INFINITY),
            Xy::new(1.5, 0.0), // -2x + 12y + 3 == 0
        ] {
            let (t, d) = cct_duv_from_xy(bad_xy);
            assert!(t.is_finite() && (MIN_CCT..=MAX_CCT).contains(&t));
            assert!(d.is_finite());
        }
    }
}
