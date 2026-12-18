//! CIE Lab (D50) and CIEDE2000 (Sharma, Wu, Dalal 2005) for spike evaluation.
#![forbid(unsafe_code)]

use std::f64::consts::PI;

/// ICC PCS D50 reference white (SPEC-P04 plan §3.1).
pub const D50_WHITE: [f64; 3] = [0.9642, 1.0, 0.8249];

/// Convert CIE XYZ (D50, Y_white = 1.0) to CIE L*a*b*.
#[must_use]
pub fn xyz_d50_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    const EPSILON: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;

    let f = |t: f64| -> f64 {
        if t > EPSILON {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    };

    let fx = f(xyz[0] / D50_WHITE[0]);
    let fy = f(xyz[1] / D50_WHITE[1]);
    let fz = f(xyz[2] / D50_WHITE[2]);

    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIEDE2000 color difference (Sharma, Wu, Dalal 2005), k_L = k_C = k_H = 1.
#[must_use]
#[allow(clippy::similar_names)]
pub fn delta_e_2000(lab1: [f64; 3], lab2: [f64; 3]) -> f64 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;

    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + 25.0_f64.powi(7))).sqrt());

    let a1_p = (1.0 + g) * a1;
    let a2_p = (1.0 + g) * a2;
    let c1_p = a1_p.hypot(b1);
    let c2_p = a2_p.hypot(b2);

    let hue_deg = |a_p: f64, b: f64| -> f64 {
        if a_p == 0.0 && b == 0.0 {
            0.0
        } else {
            let deg = b.atan2(a_p).to_degrees();
            if deg < 0.0 { deg + 360.0 } else { deg }
        }
    };
    let h1_p = hue_deg(a1_p, b1);
    let h2_p = hue_deg(a2_p, b2);

    let dl_p = l2 - l1;
    let dc_p = c2_p - c1_p;

    let dh_p = if c1_p * c2_p == 0.0 {
        0.0
    } else {
        let diff = h2_p - h1_p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };
    let d_big_h_p = 2.0 * (c1_p * c2_p).sqrt() * (0.5 * dh_p * PI / 180.0).sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1_p + c2_p);
    let h_bar_p = if c1_p * c2_p == 0.0 {
        h1_p + h2_p
    } else if (h1_p - h2_p).abs() <= 180.0 {
        0.5 * (h1_p + h2_p)
    } else if h1_p + h2_p < 360.0 {
        0.5 * (h1_p + h2_p + 360.0)
    } else {
        0.5 * (h1_p + h2_p - 360.0)
    };

    let t = 1.0 - 0.17 * ((h_bar_p - 30.0) * PI / 180.0).cos()
        + 0.24 * ((2.0 * h_bar_p) * PI / 180.0).cos()
        + 0.32 * ((3.0 * h_bar_p + 6.0) * PI / 180.0).cos()
        - 0.20 * ((4.0 * h_bar_p - 63.0) * PI / 180.0).cos();

    let d_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + 25.0_f64.powi(7))).sqrt();

    let l_minus_50_sq = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_minus_50_sq) / (20.0 + l_minus_50_sq).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * d_theta * PI / 180.0).sin() * r_c;

    let term_l = dl_p / s_l;
    let term_c = dc_p / s_c;
    let term_h = d_big_h_p / s_h;

    (term_l * term_l + term_c * term_c + term_h * term_h + r_t * term_c * term_h)
        .max(0.0)
        .sqrt()
}

/// Summary statistics over a set of ΔE2000 samples.
#[derive(Debug, Clone, Copy)]
pub struct DeltaEStats {
    pub count: usize,
    pub mean: f64,
    pub p95: f64,
    pub max: f64,
}

impl DeltaEStats {
    /// Compute mean, p95, and max over a non-empty slice of ΔE values.
    #[must_use]
    pub fn from_samples(mut values: Vec<f64>) -> Self {
        if values.is_empty() {
            return Self {
                count: 0,
                mean: 0.0,
                p95: 0.0,
                max: 0.0,
            };
        }
        values.sort_by(f64::total_cmp);
        let count = values.len();
        #[allow(clippy::cast_precision_loss)]
        let mean = values.iter().sum::<f64>() / (count as f64);
        let p95_idx = ((count - 1) * 95) / 100;
        let p95 = values[p95_idx];
        let max = values[count - 1];
        Self {
            count,
            mean,
            p95,
            max,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spot-check against published Sharma, Wu, Dalal (2005) Table 1 pairs.
    #[test]
    fn sharma_2005_reference_pairs() {
        let cases: [([f64; 3], [f64; 3], f64); 5] = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 3.1571, -77.2803], [50.0, 0.0, -82.7485], 2.8615),
            ([50.0, 2.8361, -74.0200], [50.0, 0.0, -82.7485], 3.4412),
            ([50.0, -1.3802, -84.2814], [50.0, 0.0, -82.7485], 1.0000),
            (
                [2.0776, 0.0795, -1.1350],
                [0.9033, -0.0636, -0.5514],
                0.9082,
            ),
        ];
        for (a, b, expected) in cases {
            let got = delta_e_2000(a, b);
            assert!(
                (got - expected).abs() < 1e-4,
                "got {got}, expected {expected}"
            );
        }
    }
}
