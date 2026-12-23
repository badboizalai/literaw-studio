//! Oklab / OkLCh (Ottosson 2020, <https://bottosson.github.io/posts/oklab/>), plan §3.7.
//!
//! The published `M1`/`M2` act on linear sRGB. The working space is linear Rec.2020, so
//! `M1' = M1 · M_R2020→sRGB` (both D65) is built once in [`OklabWork::new`].

use crate::ColorError;
use crate::primaries::{Mat3, REC2020, SRGB, Vec3, mat_inv, mat_mul, mat_vec};

/// Ottosson `M1`: linear sRGB → LMS.
const M1: Mat3 = [
    [0.4122214708, 0.5363325363, 0.0514459929],
    [0.2119034982, 0.6806995451, 0.1073969566],
    [0.0883024619, 0.2817188376, 0.6299787005],
];
/// Ottosson `M2`: LMS' (cube-rooted) → Lab.
pub(crate) const M2: Mat3 = [
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
];

/// Odd cube root: `sign(x)·|x|^(1/3)` (REQ-P04-19; finite for negative input).
pub fn cbrt_signed(x: f64) -> f64 {
    x.cbrt()
}

/// Oklab ↔ linear-sRGB conversion (the exact published matrices).
pub fn oklab_from_linear_srgb(rgb: Vec3) -> Vec3 {
    lab_from(&M1, rgb)
}

/// Inverse of [`oklab_from_linear_srgb`].
pub fn linear_srgb_from_oklab(lab: Vec3) -> Result<Vec3, ColorError> {
    Ok(rgb_from(&mat_inv(&M1)?, &mat_inv(&M2)?, lab))
}

fn lab_from(m1: &Mat3, rgb: Vec3) -> Vec3 {
    let lms = mat_vec(m1, rgb);
    mat_vec(&M2, lms.map(cbrt_signed))
}

fn rgb_from(m1_inv: &Mat3, m2_inv: &Mat3, lab: Vec3) -> Vec3 {
    let lms = mat_vec(m2_inv, lab);
    mat_vec(m1_inv, lms.map(|v| v * v * v))
}

/// Oklab for the linear Rec.2020 working space (`M1' = M1·M_R2020→sRGB`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OklabWork {
    pub(crate) m1: Mat3,
    pub(crate) m1_inv: Mat3,
    pub(crate) m2_inv: Mat3,
}

impl OklabWork {
    /// Build the working-space matrices.
    pub fn new() -> Result<Self, ColorError> {
        let to_srgb = mat_mul(&SRGB.xyz_to_rgb()?, &REC2020.rgb_to_xyz()?);
        let m1 = mat_mul(&M1, &to_srgb);
        Ok(Self {
            m1,
            m1_inv: mat_inv(&m1)?,
            m2_inv: mat_inv(&M2)?,
        })
    }

    /// Linear Rec.2020 → Oklab `[L, a, b]`.
    pub fn from_work(&self, rgb: Vec3) -> Vec3 {
        lab_from(&self.m1, rgb)
    }

    /// Oklab → linear Rec.2020.
    pub fn to_work(&self, lab: Vec3) -> Vec3 {
        rgb_from(&self.m1_inv, &self.m2_inv, lab)
    }

    /// Linear Rec.2020 → OkLCh `[L, C, h]` (h in radians, `atan2(b, a)`).
    pub fn lch_from_work(&self, rgb: Vec3) -> Vec3 {
        lch_from_lab(self.from_work(rgb))
    }

    /// OkLCh → linear Rec.2020.
    pub fn work_from_lch(&self, lch: Vec3) -> Vec3 {
        self.to_work(lab_from_lch(lch))
    }
}

/// `[L, a, b]` → `[L, C, h]`.
pub fn lch_from_lab(lab: Vec3) -> Vec3 {
    [lab[0], lab[1].hypot(lab[2]), lab[2].atan2(lab[1])]
}

/// `[L, C, h]` → `[L, a, b]`.
pub fn lab_from_lch(lch: Vec3) -> Vec3 {
    [lch[0], lch[1] * lch[2].cos(), lch[1] * lch[2].sin()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3, tol: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
    }

    // TC-UNIT-COLOR-022 (part): reference values from Ottosson's Oklab post
    // (https://bottosson.github.io/posts/oklab/, "Oklab" test values, linear sRGB input):
    // red (1,0,0) -> (0.627955, 0.224863, 0.125846); green (0,1,0) -> (0.866440, -0.233888, 0.179498);
    // blue (0,0,1) -> (0.452014, -0.032457, -0.311528); white -> (1,0,0).
    #[test]
    fn oklab_reference_primaries() {
        let cases = [
            ([1.0, 0.0, 0.0], [0.627955, 0.224863, 0.125846]),
            ([0.0, 1.0, 0.0], [0.866440, -0.233888, 0.179498]),
            ([0.0, 0.0, 1.0], [0.452014, -0.032457, -0.311528]),
            ([1.0, 1.0, 1.0], [1.0, 0.0, 0.0]),
        ];
        for (rgb, want) in cases {
            let got = oklab_from_linear_srgb(rgb);
            assert!(close(got, want, 2e-6), "{rgb:?}: {got:?} != {want:?}");
        }
    }

    // TC-UNIT-COLOR-022: round-trip incl. negative (cbrt odd) and HDR values.
    #[test]
    fn oklab_round_trip_with_negative_lms() {
        let ok = OklabWork::new().unwrap();
        for rgb in [
            [0.18, 0.18, 0.18],
            [-0.05, 0.2, 0.4],
            [-0.3, -0.1, 0.0],
            [1000.0, 0.0, 65536.0],
            [0.0, 0.0, 0.0],
        ] {
            let lab = ok.from_work(rgb);
            assert!(lab.iter().all(|v| v.is_finite()));
            let back = ok.to_work(lab);
            let tol = 1e-9 * rgb.iter().fold(1.0_f64, |m, v| m.max(v.abs()));
            assert!(close(back, rgb, tol), "{rgb:?} -> {back:?}");
            let back = ok.work_from_lch(ok.lch_from_work(rgb));
            assert!(close(back, rgb, tol * 10.0), "lch {rgb:?} -> {back:?}");
        }
    }

    // TC-UNIT-COLOR-011: 1e5 pseudo-random in-gamut samples (deterministic LCG), round-trip error
    // far below ΔE 1e-3 (Oklab units; 1 ΔE00 ≈ 0.01 in Oklab L).
    #[test]
    fn oklab_round_trip_100k_samples() {
        let ok = OklabWork::new().unwrap();
        let mut s: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            f64::from((s >> 32) as u32) / 4294967296.0
        };
        for _ in 0..100_000 {
            let rgb = [next(), next(), next()];
            let back = ok.to_work(ok.from_work(rgb));
            assert!(close(back, rgb, 1e-10), "{rgb:?} -> {back:?}");
        }
    }

    #[test]
    fn work_white_is_neutral() {
        let ok = OklabWork::new().unwrap();
        let lab = ok.from_work([1.0, 1.0, 1.0]);
        assert!(close(lab, [1.0, 0.0, 0.0], 5e-4), "{lab:?}");
        assert!(ok.lch_from_work([0.2, 0.2, 0.2])[1] < 5e-4);
    }
}
