//! Colour measurement (SPEC-P04 REQ-P04-16, plan §3.10): CIEDE2000 and MT-0.

use crate::ColorError;
use crate::cat::bradford_xy;
use crate::drt::{self, DRT_V1};
use crate::primaries::{D50_XY, D65_XY, Mat3, REC2020, Vec3, mat_mul, mat_vec};

/// CIEDE2000 (Sharma, Wu, Dalal 2005, kL = kC = kH = 1). Inputs are CIE Lab `[L, a, b]`.
#[allow(clippy::many_single_char_names)] // names follow the paper's notation
pub fn delta_e_2000(lab1: Vec3, lab2: Vec3) -> f64 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;
    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let cbar7 = (0.5 * (c1 + c2)).powi(7);
    let g = 0.5 * (1.0 - (cbar7 / (cbar7 + 25.0_f64.powi(7))).sqrt());
    let (ap1, ap2) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (cp1, cp2) = (ap1.hypot(b1), ap2.hypot(b2));
    let hue = |b: f64, ap: f64| {
        if b == 0.0 && ap == 0.0 {
            0.0
        } else {
            b.atan2(ap).to_degrees().rem_euclid(360.0)
        }
    };
    let (hp1, hp2) = (hue(b1, ap1), hue(b2, ap2));

    let dl = l2 - l1;
    let dc = cp2 - cp1;
    let dh_deg = if cp1 * cp2 == 0.0 {
        0.0
    } else {
        let d = hp2 - hp1;
        if d > 180.0 {
            d - 360.0
        } else if d < -180.0 {
            d + 360.0
        } else {
            d
        }
    };
    let dh = 2.0 * (cp1 * cp2).sqrt() * (dh_deg.to_radians() / 2.0).sin();

    let lbar = 0.5 * (l1 + l2);
    let cbar = 0.5 * (cp1 + cp2);
    let hbar = if cp1 * cp2 == 0.0 {
        hp1 + hp2
    } else if (hp1 - hp2).abs() <= 180.0 {
        0.5 * (hp1 + hp2)
    } else if hp1 + hp2 < 360.0 {
        0.5 * (hp1 + hp2 + 360.0)
    } else {
        0.5 * (hp1 + hp2 - 360.0)
    };
    let t = 1.0 - 0.17 * (hbar - 30.0).to_radians().cos()
        + 0.24 * (2.0 * hbar).to_radians().cos()
        + 0.32 * (3.0 * hbar + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hbar - 63.0).to_radians().cos();
    let d_theta = 30.0 * (-((hbar - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (cbar.powi(7) / (cbar.powi(7) + 25.0_f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lbar - 50.0).powi(2) / (20.0 + (lbar - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cbar;
    let sh = 1.0 + 0.015 * cbar * t;
    let rt = -(2.0 * d_theta).to_radians().sin() * rc;

    let (x, y, z) = (dl / sl, dc / sc, dh / sh);
    (x * x + y * y + z * z + rt * y * z).sqrt()
}

/// XYZ → CIE Lab with the given white (`Y_n = 1` for scene measurement).
/// Uses the CIE linear branch below ε, so negative XYZ stays finite.
pub fn xyz_to_lab(xyz: Vec3, white: Vec3) -> Vec3 {
    const EPS: f64 = 216.0 / 24389.0;
    const KAPPA: f64 = 24389.0 / 27.0;
    let f = |t: f64| {
        if t > EPS {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (
        f(xyz[0] / white[0]),
        f(xyz[1] / white[1]),
        f(xyz[2] / white[2]),
    );
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// MT-0 scene measurement: `Lab_D50( CAT(D65→D50) · M_R2020→XYZ · (k·x) )`, `Y_n = 1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mt0 {
    to_xyz_d50: Mat3,
    white_d50: Vec3,
}

impl Mt0 {
    /// Build the working → XYZ D50 matrix.
    pub fn new() -> Result<Self, ColorError> {
        let m = mat_mul(&bradford_xy(D65_XY, D50_XY)?, &REC2020.rgb_to_xyz()?);
        Ok(Self {
            to_xyz_d50: m,
            white_d50: D50_XY.to_xyz()?,
        })
    }

    /// Lab D50 of a linear Rec.2020 working value scaled by exposure factor `k`.
    pub fn lab(&self, x_work: [f32; 3], k: f32) -> Vec3 {
        self.lab_display(x_work.map(|c| f64::from(c) * f64::from(k)))
    }

    /// MT-1: `Lab_D50( CAT · M_R2020→XYZ · DRT_v1(x) )`, no sRGB clip.
    pub fn mt1(&self, x_work: [f32; 3]) -> Vec3 {
        self.lab_display(drt::forward(x_work, &DRT_V1).map(f64::from))
    }

    /// MT-1cam: camera-native × `wb_as_shot`, then `cam_to_work`, then MT-1.
    #[allow(clippy::cast_possible_truncation)] // f32 pixel pipeline, as in drt.rs
    pub fn mt1_cam(&self, rgb_cam: [f32; 3], wb_as_shot: [f32; 3], cam_to_work: &Mat3) -> Vec3 {
        let cam = std::array::from_fn(|i| f64::from(rgb_cam[i] * wb_as_shot[i]));
        let work = mat_vec(cam_to_work, cam).map(|c| c as f32);
        self.mt1(work)
    }

    fn lab_display(&self, v: Vec3) -> Vec3 {
        xyz_to_lab(mat_vec(&self.to_xyz_d50, v), self.white_d50)
    }
}

/// ΔE2000 distribution over pixel pairs (`image_stats`). `count == 0` means no pixel was compared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeStats {
    pub mean: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
    pub count: usize,
}

/// ΔE2000 stats over `a[i]` vs `b[i]`, only where `mask[i]` is true (all pixels when `None`).
/// Percentiles are nearest-rank.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)] // pixel counts ≪ 2^52
pub fn image_stats(a: &[Vec3], b: &[Vec3], mask: Option<&[bool]>) -> DeStats {
    let mut d: Vec<f64> = a
        .iter()
        .zip(b)
        .enumerate()
        .filter(|(i, _)| mask.is_none_or(|m| m[*i]))
        .map(|(_, (p, q))| delta_e_2000(*p, *q))
        .collect();
    d.sort_by(f64::total_cmp);
    let n = d.len();
    if n == 0 {
        return DeStats {
            mean: 0.0,
            p95: 0.0,
            p99: 0.0,
            max: 0.0,
            count: 0,
        };
    }
    let pct = |p: f64| d[((p * n as f64).ceil() as usize).clamp(1, n) - 1];
    DeStats {
        mean: d.iter().sum::<f64>() / n as f64,
        p95: pct(0.95),
        p99: pct(0.99),
        max: d[n - 1],
        count: n,
    }
}

/// Least-squares exposure factor `k` so that `k·y_measured ≈ y_ref` (grey patches 19–24).
pub fn fit_exposure(y_measured: &[f64], y_ref: &[f64]) -> Option<f64> {
    let num: f64 = y_measured.iter().zip(y_ref).map(|(m, r)| m * r).sum();
    let den: f64 = y_measured.iter().zip(y_ref).map(|(m, _)| m * m).sum();
    (den > 0.0).then(|| num / den)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sharma, Wu, Dalal (2005), "The CIEDE2000 Color-Difference Formula: Implementation
    /// Notes, Supplementary Test Data, and Mathematical Observations", Color Res. Appl. 30(1),
    /// Table 1 (34 pairs): `(L1, a1, b1, L2, a2, b2, ΔE00)`.
    /// Data: <https://hajim.rochester.edu/ece/sites/gsharma/ciede2000/dataNprograms/ciede2000testdata.txt>.
    #[rustfmt::skip]
    const SHARMA: [[f64; 7]; 34] = [
        [50.0, 2.6772, -79.7751, 50.0, 0.0, -82.7485, 2.0425],
        [50.0, 3.1571, -77.2803, 50.0, 0.0, -82.7485, 2.8615],
        [50.0, 2.8361, -74.0200, 50.0, 0.0, -82.7485, 3.4412],
        [50.0, -1.3802, -84.2814, 50.0, 0.0, -82.7485, 1.0000],
        [50.0, -1.1848, -84.8006, 50.0, 0.0, -82.7485, 1.0000],
        [50.0, -0.9009, -85.5211, 50.0, 0.0, -82.7485, 1.0000],
        [50.0, 0.0, 0.0, 50.0, -1.0, 2.0, 2.3669],
        [50.0, -1.0, 2.0, 50.0, 0.0, 0.0, 2.3669],
        [50.0, 2.49, -0.0010, 50.0, -2.49, 0.0009, 7.1792],
        [50.0, 2.49, -0.0010, 50.0, -2.49, 0.0010, 7.1792],
        [50.0, 2.49, -0.0010, 50.0, -2.49, 0.0011, 7.2195],
        [50.0, 2.49, -0.0010, 50.0, -2.49, 0.0012, 7.2195],
        [50.0, -0.0010, 2.49, 50.0, 0.0009, -2.49, 4.8045],
        [50.0, -0.0010, 2.49, 50.0, 0.0010, -2.49, 4.8045],
        [50.0, -0.0010, 2.49, 50.0, 0.0011, -2.49, 4.7461],
        [50.0, 2.5, 0.0, 50.0, 0.0, -2.5, 4.3065],
        [50.0, 2.5, 0.0, 73.0, 25.0, -18.0, 27.1492],
        [50.0, 2.5, 0.0, 61.0, -5.0, 29.0, 22.8977],
        [50.0, 2.5, 0.0, 56.0, -27.0, -3.0, 31.9030],
        [50.0, 2.5, 0.0, 58.0, 24.0, 15.0, 19.4535],
        [50.0, 2.5, 0.0, 50.0, 3.1736, 0.5854, 1.0000],
        [50.0, 2.5, 0.0, 50.0, 3.2972, 0.0, 1.0000],
        [50.0, 2.5, 0.0, 50.0, 1.8634, 0.5757, 1.0000],
        [50.0, 2.5, 0.0, 50.0, 3.2592, 0.3350, 1.0000],
        [60.2574, -34.0099, 36.2677, 60.4626, -34.1751, 39.4387, 1.2644],
        [63.0109, -31.0961, -5.8663, 62.8187, -29.7946, -4.0864, 1.2630],
        [61.2901, 3.7196, -5.3901, 61.4292, 2.2480, -4.9620, 1.8731],
        [35.0831, -44.1164, 3.7933, 35.0232, -40.0716, 1.5901, 1.8645],
        [22.7233, 20.0904, -46.6940, 23.0331, 14.9730, -42.5619, 2.0373],
        [36.4612, 47.8580, 18.3852, 36.2715, 50.5065, 21.2231, 1.4146],
        [90.8027, -2.0831, 1.4410, 91.1528, -1.6435, 0.0447, 1.4441],
        [90.9257, -0.5406, -0.9208, 88.6381, -0.8985, -0.7239, 1.5381],
        [6.7747, -0.2908, -2.4247, 5.8714, -0.0985, -2.2286, 0.6377],
        [2.0776, 0.0795, -1.1350, 0.9033, -0.0636, -0.5514, 0.9082],
    ];

    // TC-UNIT-COLOR-010
    #[test]
    fn delta_e_2000_sharma_34_pairs() {
        for (i, r) in SHARMA.iter().enumerate() {
            let got = delta_e_2000([r[0], r[1], r[2]], [r[3], r[4], r[5]]);
            assert!(
                (got - r[6]).abs() < 1e-4,
                "pair {}: {got} != {}",
                i + 1,
                r[6]
            );
            let rev = delta_e_2000([r[3], r[4], r[5]], [r[0], r[1], r[2]]);
            assert!((rev - r[6]).abs() < 1e-4, "pair {} reversed: {rev}", i + 1);
        }
    }

    // TC-UNIT-COLOR-011 (part): MT-0 of D65 white at k=1 is Lab D50 (100, 0, 0);
    // 18 % grey (Y = 0.18) has L* = 49.496 (CIE 1976 L* definition).
    #[test]
    fn mt0_white_and_grey() {
        let m = Mt0::new().unwrap();
        let w = m.lab([1.0, 1.0, 1.0], 1.0);
        assert!(
            (w[0] - 100.0).abs() < 1e-3 && w[1].abs() < 1e-2 && w[2].abs() < 1e-2,
            "{w:?}"
        );
        let g = m.lab([0.18, 0.18, 0.18], 1.0);
        assert!(
            (g[0] - 49.496).abs() < 1e-2 && g[1].abs() < 1e-2 && g[2].abs() < 1e-2,
            "{g:?}"
        );
        // exposure factor scales linearly in XYZ
        let g2 = m.lab([0.09, 0.09, 0.09], 2.0);
        assert!(delta_e_2000(g, g2) < 1e-6);
    }

    // TC-UNIT-COLOR-011 (part): exposure fit recovers a known k.
    #[test]
    fn fit_exposure_recovers_k() {
        let reference = [0.9, 0.59, 0.36, 0.19, 0.09, 0.03];
        let measured = reference.map(|r| r / 2.5);
        let k = fit_exposure(&measured, &reference).unwrap();
        assert!((k - 2.5).abs() < 1e-12);
        assert!(fit_exposure(&[0.0], &[1.0]).is_none());
    }

    // TC-UNIT-COLOR-012: finite for 0, small negative and HDR input.
    #[test]
    fn mt0_finite_for_extreme_inputs() {
        let m = Mt0::new().unwrap();
        for v in [
            [0.0, 0.0, 0.0],
            [-1e-4, 0.0, 1e-4],
            [-0.5, -0.5, -0.5],
            [16.0, 16.0, 16.0],
            [65536.0, 0.0, 0.0],
            [0.0, 0.0, 65536.0],
        ] {
            let lab = m.lab(v, 1.0);
            assert!(lab.iter().all(|c| c.is_finite()), "{v:?} -> {lab:?}");
            let lab = m.mt1(v);
            assert!(lab.iter().all(|c| c.is_finite()), "mt1 {v:?} -> {lab:?}");
        }
    }

    // TC-UNIT-COLOR-022 (MT-1): neutral 0.18 through DRT v1 → L* 49.5 ± 1.5, a*/b* ≈ 0.
    #[test]
    fn mt1_grey_018_is_l_49_5() {
        let m = Mt0::new().unwrap();
        let lab = m.mt1([0.18; 3]);
        assert!(
            (lab[0] - 49.5).abs() < 1.5 && lab[1].abs() < 1e-2 && lab[2].abs() < 1e-2,
            "{lab:?}"
        );
    }

    // TC-UNIT-COLOR-022 (MT-1cam): identity WB and camera matrix reduce to MT-1.
    #[test]
    fn mt1_cam_identity_equals_mt1() {
        let m = Mt0::new().unwrap();
        let id: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let v = [0.2, 0.3, 0.1];
        let a = m.mt1_cam(v, [1.0; 3], &id);
        assert!(delta_e_2000(a, m.mt1(v)) < 1e-6);
    }

    // TC-UNIT-COLOR-022 (stats self-test): percentiles and mean match a directly computed ΔE list.
    #[test]
    fn image_stats_self_test() {
        let a: Vec<Vec3> = (0..100).map(|_| [50.0, 0.0, 0.0]).collect();
        let b: Vec<Vec3> = (0..100)
            .map(|i| [50.0 + f64::from(i) * 0.1, 0.0, 0.0])
            .collect();
        let mut want: Vec<f64> = a
            .iter()
            .zip(&b)
            .map(|(p, q)| delta_e_2000(*p, *q))
            .collect();
        want.sort_by(f64::total_cmp);
        let s = image_stats(&a, &b, None);
        assert_eq!(s.count, 100);
        assert!((s.p95 - want[94]).abs() < 1e-12 && (s.p99 - want[98]).abs() < 1e-12);
        assert!((s.max - want[99]).abs() < 1e-12);
        assert!((s.mean - want.iter().sum::<f64>() / 100.0).abs() < 1e-12);
    }

    #[test]
    fn image_stats_mask_and_empty() {
        let a = [[50.0, 0.0, 0.0], [50.0, 0.0, 0.0]];
        let b = [[60.0, 0.0, 0.0], [50.0, 0.0, 0.0]];
        let s = image_stats(&a, &b, Some(&[false, true]));
        assert_eq!(s.count, 1);
        assert!(s.max < 1e-12);
        assert_eq!(image_stats(&a, &b, Some(&[false; 2])).count, 0);
    }
}
