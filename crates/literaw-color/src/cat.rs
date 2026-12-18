//! Bradford chromatic adaptation (SPEC-P04 plan §3.2).

use crate::ColorError;
use crate::primaries::{Mat3, Vec3, Xy, mat_inv, mat_mul, mat_vec};

/// Bradford cone-response matrix (published constant, plan §3.2).
pub const BRADFORD: Mat3 = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

/// `CAT(s→d) = M_B⁻¹ · diag(ρ_d/ρ_s) · M_B` with `ρ = M_B · XYZ_white`.
pub fn bradford(src_white: Vec3, dst_white: Vec3) -> Result<Mat3, ColorError> {
    let rs = mat_vec(&BRADFORD, src_white);
    let rd = mat_vec(&BRADFORD, dst_white);
    if rs.contains(&0.0) {
        return Err(ColorError::InvalidChromaticity);
    }
    let d: Mat3 = [
        [rd[0] / rs[0], 0.0, 0.0],
        [0.0, rd[1] / rs[1], 0.0],
        [0.0, 0.0, rd[2] / rs[2]],
    ];
    Ok(mat_mul(&mat_inv(&BRADFORD)?, &mat_mul(&d, &BRADFORD)))
}

/// Bradford adaptation between two xy white points.
pub fn bradford_xy(src: Xy, dst: Xy) -> Result<Mat3, ColorError> {
    bradford(src.to_xyz()?, dst.to_xyz()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primaries::{D50_XY, D65_XY};

    fn lab(xyz: Vec3, w: Vec3) -> [f64; 3] {
        let f = |t: f64| {
            if t > 216.0 / 24389.0 {
                t.cbrt()
            } else {
                (24389.0 / 27.0 * t + 16.0) / 116.0
            }
        };
        let (fx, fy, fz) = (f(xyz[0] / w[0]), f(xyz[1] / w[1]), f(xyz[2] / w[2]));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    }

    // TC-UNIT-COLOR-006
    #[test]
    fn d65_d50_d65_round_trip() {
        let w65 = D65_XY.to_xyz().unwrap();
        let fwd = bradford_xy(D65_XY, D50_XY).unwrap();
        let back = bradford_xy(D50_XY, D65_XY).unwrap();
        let samples = [[0.2, 0.3, 0.4], [0.9, 0.8, 0.1], [0.05, 0.02, 0.5], w65];
        for s in samples {
            let r = mat_vec(&back, mat_vec(&fwd, s));
            let (a, b) = (lab(s, w65), lab(r, w65));
            // ΔE*ab bound far below the 0.01 requirement (round-trip is exact up to fp error).
            let de = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
            assert!(de < 1e-6, "dE {de}");
        }
    }

    // TC-UNIT-COLOR-006
    #[test]
    fn maps_white_to_white() {
        let w65 = D65_XY.to_xyz().unwrap();
        let w50 = D50_XY.to_xyz().unwrap();
        let out = mat_vec(&bradford(w65, w50).unwrap(), w65);
        for i in 0..3 {
            assert!((out[i] - w50[i]).abs() < 1e-12);
        }
        assert!(bradford([0.0; 3], w50).is_err());
    }
}
