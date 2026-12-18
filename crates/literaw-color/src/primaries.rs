//! Chromaticity primaries → RGB↔XYZ matrices (SPEC-P04 plan §3.1).
//!
//! All matrices are *computed* from primaries + white point in f64; no hand-copied constants.

use crate::ColorError;

/// Row-major 3×3 matrix.
pub type Mat3 = [[f64; 3]; 3];
/// 3-vector.
pub type Vec3 = [f64; 3];

/// CIE xy chromaticity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xy {
    /// x coordinate.
    pub x: f64,
    /// y coordinate.
    pub y: f64,
}

impl Xy {
    /// Construct a chromaticity.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// xy → XYZ with Y = 1: `(x/y, 1, (1−x−y)/y)`. Errors if `y == 0`.
    pub fn to_xyz(self) -> Result<Vec3, ColorError> {
        if self.y == 0.0 {
            return Err(ColorError::InvalidChromaticity);
        }
        Ok([self.x / self.y, 1.0, (1.0 - self.x - self.y) / self.y])
    }
}

/// XYZ → xy. Errors if `X+Y+Z == 0`.
pub fn xyz_to_xy(xyz: Vec3) -> Result<Xy, ColorError> {
    let s = xyz[0] + xyz[1] + xyz[2];
    if s == 0.0 {
        return Err(ColorError::InvalidChromaticity);
    }
    Ok(Xy::new(xyz[0] / s, xyz[1] / s))
}

/// D65 white point.
pub const D65_XY: Xy = Xy::new(0.3127, 0.3290);
/// D50 white point.
pub const D50_XY: Xy = Xy::new(0.3457, 0.3585);

/// A set of RGB primaries plus white point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Primaries {
    /// Red.
    pub r: Xy,
    /// Green.
    pub g: Xy,
    /// Blue.
    pub b: Xy,
    /// White point.
    pub white: Xy,
}

/// Rec.2020 (working space), D65.
pub const REC2020: Primaries = Primaries {
    r: Xy::new(0.708, 0.292),
    g: Xy::new(0.170, 0.797),
    b: Xy::new(0.131, 0.046),
    white: D65_XY,
};
/// sRGB / Rec.709, D65.
pub const SRGB: Primaries = Primaries {
    r: Xy::new(0.640, 0.330),
    g: Xy::new(0.300, 0.600),
    b: Xy::new(0.150, 0.060),
    white: D65_XY,
};
/// Display P3, D65.
pub const DISPLAY_P3: Primaries = Primaries {
    r: Xy::new(0.680, 0.320),
    g: Xy::new(0.265, 0.690),
    b: Xy::new(0.150, 0.060),
    white: D65_XY,
};
/// AdobeRGB (1998)-compatible, D65.
pub const ADOBE_RGB: Primaries = Primaries {
    r: Xy::new(0.640, 0.330),
    g: Xy::new(0.210, 0.710),
    b: Xy::new(0.150, 0.060),
    white: D65_XY,
};
/// ProPhoto/ROMM (DCP HSM, internal only), D50.
pub const PROPHOTO: Primaries = Primaries {
    r: Xy::new(0.7347, 0.2653),
    g: Xy::new(0.1596, 0.8404),
    b: Xy::new(0.0366, 0.0001),
    white: D50_XY,
};

/// `a · b`.
pub fn mat_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut o = [[0.0; 3]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

/// `m · v`.
pub fn mat_vec(m: &Mat3, v: Vec3) -> Vec3 {
    [0, 1, 2].map(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

/// Matrix inverse via adjugate; errors if singular.
pub fn mat_inv(m: &Mat3) -> Result<Mat3, ColorError> {
    let c = |r: usize, k: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (k1, k2) = ((k + 1) % 3, (k + 2) % 3);
        m[r1][k1] * m[r2][k2] - m[r1][k2] * m[r2][k1]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    if !det.is_finite() || det.abs() < 1e-300 {
        return Err(ColorError::SingularMatrix);
    }
    let mut o = [[0.0; 3]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            // inverse = cofactor^T / det
            *v = c(j, i) / det;
        }
    }
    Ok(o)
}

impl Primaries {
    /// `M_RGB→XYZ = P · diag(S)`, `S = P⁻¹ · W_XYZ` (plan §3.1).
    pub fn rgb_to_xyz(&self) -> Result<Mat3, ColorError> {
        let cols = [self.r.to_xyz()?, self.g.to_xyz()?, self.b.to_xyz()?];
        let p: Mat3 = [0, 1, 2].map(|i| [cols[0][i], cols[1][i], cols[2][i]]);
        let s = mat_vec(&mat_inv(&p)?, self.white.to_xyz()?);
        Ok([0, 1, 2].map(|i| [p[i][0] * s[0], p[i][1] * s[1], p[i][2] * s[2]]))
    }

    /// Inverse of [`Self::rgb_to_xyz`].
    pub fn xyz_to_rgb(&self) -> Result<Mat3, ColorError> {
        mat_inv(&self.rgb_to_xyz()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &Mat3, b: &Mat3, tol: f64) -> bool {
        (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() <= tol))
    }

    // TC-UNIT-COLOR-004 (Rec.2020 replaces ProPhoto: D65 white -> (1,1,1))
    #[test]
    fn d65_white_maps_to_one_in_rec2020() {
        let w = D65_XY.to_xyz().unwrap();
        let m = REC2020.xyz_to_rgb().unwrap();
        for c in mat_vec(&m, w) {
            assert!((c - 1.0).abs() < 1e-9, "{c}");
        }
    }

    // TC-UNIT-COLOR-004 / REQ-P04-02: match published matrices (<= 1e-6)
    #[test]
    fn matrices_match_published() {
        // ITU-R BT.2020 derived matrix.
        let r2020: Mat3 = [
            [0.636958, 0.144617, 0.168881],
            [0.262700, 0.677998, 0.059302],
            [0.000000, 0.028073, 1.060985],
        ];
        assert!(close(&REC2020.rgb_to_xyz().unwrap(), &r2020, 1e-6));
        // IEC 61966-2-1 primaries with D65 (0.3127, 0.3290).
        let srgb: Mat3 = [
            [0.4123908, 0.3575843, 0.1804808],
            [0.2126390, 0.7151687, 0.0721923],
            [0.0193308, 0.1191948, 0.9505322],
        ];
        assert!(close(&SRGB.rgb_to_xyz().unwrap(), &srgb, 1e-6));
    }

    // TC-UNIT-COLOR-005
    #[test]
    fn m_times_inverse_is_identity() {
        let id: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for p in [REC2020, SRGB, DISPLAY_P3, ADOBE_RGB, PROPHOTO] {
            let m = p.rgb_to_xyz().unwrap();
            let i = mat_mul(&m, &p.xyz_to_rgb().unwrap());
            assert!(close(&i, &id, 1e-9));
        }
    }

    // TC-UNIT-COLOR-005
    #[test]
    fn singular_matrix_errors() {
        assert_eq!(mat_inv(&[[0.0; 3]; 3]), Err(ColorError::SingularMatrix));
    }

    #[test]
    fn xy_xyz_round_trip() {
        let xy = xyz_to_xy(D50_XY.to_xyz().unwrap()).unwrap();
        assert!((xy.x - D50_XY.x).abs() < 1e-12 && (xy.y - D50_XY.y).abs() < 1e-12);
        assert_eq!(
            Xy::new(0.3, 0.0).to_xyz(),
            Err(ColorError::InvalidChromaticity)
        );
        assert_eq!(xyz_to_xy([0.0; 3]), Err(ColorError::InvalidChromaticity));
    }
}
