//! Profile construction helpers for the `moxcms` spike (matrix/TRC, v2, and mAB/mBA LUT).
#![forbid(unsafe_code)]

use literaw_color::{
    cat,
    primaries::{self, D50_XY, D65_XY, Primaries, mat_inv, mat_mul, mat_vec},
};
use moxcms::{
    ColorDateTime, ColorProfile, DataColorSpace, LocalizableString, LutMultidimensionalType,
    LutStore, LutWarehouse, Matrix3d, ProfileClass, ProfileText, RenderingIntent, ToneReprCurve,
    Vector3d, Xyzd,
};

/// Neutral copyright string owned by the project (REQ-P04-21).
pub const LITERAW_COPYRIGHT: &str = "Copyright LiteRAW Studio. Project-generated ICC profile.";

/// ICC PCS D50 white point in XYZ (`Xyzd`).
const D50_XYZD: Xyzd = Xyzd {
    x: 0.9642,
    y: 1.0,
    z: 0.8249,
};

/// Standard export / working targets evaluated in the spike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardSpace {
    Rec2020Linear,
    Srgb,
    DisplayP3,
    AdobeRgbCompat,
    Rec2020Gamma24,
}

impl StandardSpace {
    /// Human-readable neutral ICC description (REQ-P04-21, Q-P04-08).
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Rec2020Linear => "LiteRAW Rec.2020 Linear",
            Self::Srgb => "LiteRAW sRGB",
            Self::DisplayP3 => "LiteRAW Display P3",
            Self::AdobeRgbCompat => "LiteRAW AdobeRGB-compatible (1998)",
            Self::Rec2020Gamma24 => "LiteRAW Rec.2020 (gamma 2.4)",
        }
    }

    /// Primaries specification from `literaw-color`.
    #[must_use]
    pub const fn spec(self) -> Primaries {
        match self {
            Self::Rec2020Linear | Self::Rec2020Gamma24 => primaries::REC2020,
            Self::Srgb => primaries::SRGB,
            Self::DisplayP3 => primaries::DISPLAY_P3,
            Self::AdobeRgbCompat => primaries::ADOBE_RGB,
        }
    }

    /// Expected D50-adapted RGB→XYZ colorant matrix computed via `literaw-color` (f64).
    ///
    /// # Errors
    /// Returns `Err` if the primaries or Bradford CAT matrix is singular (unreachable for standard spaces).
    pub fn expected_d50_colorants(self) -> Result<[[f64; 3]; 3], String> {
        let rgb_to_xyz_d65 = self.spec().rgb_to_xyz().map_err(|e| e.to_string())?;
        let d65_to_d50 = cat::bradford_xy(D65_XY, D50_XY).map_err(|e| e.to_string())?;
        Ok(mat_mul(&d65_to_d50, &rgb_to_xyz_d65))
    }

    /// Decode an encoded channel value in `[0, 1]` to linear light using the space's EOTF.
    #[must_use]
    pub fn decode_channel(self, v: f64) -> f64 {
        let x = v.clamp(0.0, 1.0);
        match self {
            Self::Rec2020Linear => x,
            Self::Srgb | Self::DisplayP3 => {
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            }
            Self::AdobeRgbCompat => x.powf(563.0 / 256.0),
            Self::Rec2020Gamma24 => x.powf(2.4),
        }
    }

    /// Convert encoded RGB in this space to CIE XYZ (D50) using `literaw-color` matrices.
    ///
    /// # Errors
    /// Propagates matrix construction errors.
    pub fn encoded_rgb_to_xyz_d50(self, rgb: [f32; 3]) -> Result<[f64; 3], String> {
        let lin = [
            self.decode_channel(f64::from(rgb[0])),
            self.decode_channel(f64::from(rgb[1])),
            self.decode_channel(f64::from(rgb[2])),
        ];
        let m = self.expected_d50_colorants()?;
        Ok(mat_vec(&m, lin))
    }
}

fn srgb_parametric_trc() -> ToneReprCurve {
    // ICC parametricCurveType func 3: Y = (aX + b)^g for X >= d, else cX
    ToneReprCurve::Parametric(vec![2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045])
}

fn gamma_parametric_trc(gamma: f32) -> ToneReprCurve {
    ToneReprCurve::Parametric(vec![gamma])
}

/// Build a project-generated ICC v4 profile via `moxcms` for a standard space.
///
/// # Errors
/// Returns an error if colorant computation fails.
pub fn build_moxcms_standard(space: StandardSpace) -> Result<ColorProfile, String> {
    let mut profile = ColorProfile::default();
    profile.profile_class = ProfileClass::DisplayDevice;
    profile.color_space = DataColorSpace::Rgb;
    profile.pcs = DataColorSpace::Xyz;
    profile.rendering_intent = RenderingIntent::RelativeColorimetric;
    profile.creation_date_time = ColorDateTime::default();

    let m = space.expected_d50_colorants()?;
    profile.red_colorant = Xyzd::new(m[0][0], m[1][0], m[2][0]);
    profile.green_colorant = Xyzd::new(m[0][1], m[1][1], m[2][1]);
    profile.blue_colorant = Xyzd::new(m[0][2], m[1][2], m[2][2]);

    let chad = cat::bradford_xy(D65_XY, D50_XY).map_err(|e| e.to_string())?;
    profile.chromatic_adaptation = Some(Matrix3d { v: chad });
    profile.white_point = D50_XYZD;
    profile.media_white_point = Some(D50_XYZD);

    let trc = match space {
        StandardSpace::Rec2020Linear => gamma_parametric_trc(1.0),
        StandardSpace::Srgb | StandardSpace::DisplayP3 => srgb_parametric_trc(),
        StandardSpace::AdobeRgbCompat => gamma_parametric_trc(563.0 / 256.0),
        StandardSpace::Rec2020Gamma24 => gamma_parametric_trc(2.4),
    };
    profile.red_trc = Some(trc.clone());
    profile.green_trc = Some(trc.clone());
    profile.blue_trc = Some(trc);

    profile.description = Some(ProfileText::Localizable(vec![LocalizableString::new(
        "en".to_owned(),
        "US".to_owned(),
        space.description().to_owned(),
    )]));
    profile.copyright = Some(ProfileText::Localizable(vec![LocalizableString::new(
        "en".to_owned(),
        "US".to_owned(),
        LITERAW_COPYRIGHT.to_owned(),
    )]));

    Ok(profile)
}

/// Build an ICC v2.4 sRGB-like matrix-shaper profile via `lcms2` to verify `moxcms` v2 decoding.
///
/// # Errors
/// Returns an error if `lcms2` fails to create or serialize the profile.
pub fn build_lcms2_v2_srgb_bytes() -> Result<Vec<u8>, String> {
    let mut profile = lcms2::Profile::new_srgb();
    profile.set_version(2.4);
    profile.icc().map_err(|e| format!("lcms2 v2 encode: {e}"))
}

/// Synthesize a realistic ICC v4 LUT-based display profile (mAB + mBA tags, 17³ CLUT)
/// modeling a wide-gamut calibrated monitor (Display P3 base + per-channel nonlinear TRC).
///
/// Both `moxcms` and `lcms2` read the resulting ICC bytes directly.
///
/// # Errors
/// Returns an error if encoding fails.
#[allow(clippy::too_many_lines)]
pub fn build_synthetic_lut_monitor_icc() -> Result<Vec<u8>, String> {
    const N: usize = 17;
    // ICC v4 mAB/mBA XYZ PCS uses u1Fixed15Number (0x8000 = 1.0, 0xFFFF = 65535/32768).
    const PCS_XYZ_SCALE: f64 = 65535.0 / 32768.0;

    let p3_to_xyz_d50 = StandardSpace::DisplayP3.expected_d50_colorants()?;
    let xyz_d50_to_p3 = mat_inv(&p3_to_xyz_d50).map_err(|e| e.to_string())?;

    let monitor_to_linear = |r: f64, g: f64, b: f64| -> [f64; 3] {
        [
            r.clamp(0.0, 1.0).powf(2.2),
            g.clamp(0.0, 1.0).powf(2.15),
            b.clamp(0.0, 1.0).powf(2.25),
        ]
    };

    let linear_to_monitor = |lr: f64, lg: f64, lb: f64| -> [f64; 3] {
        [
            lr.clamp(0.0, 1.0).powf(1.0 / 2.2),
            lg.clamp(0.0, 1.0).powf(1.0 / 2.15),
            lb.clamp(0.0, 1.0).powf(1.0 / 2.25),
        ]
    };

    let to_u16 = |x: f64| -> u16 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let v = (x.clamp(0.0, 1.0) * 65535.0).round() as u16;
        v
    };

    // A2B1 (mAB): Device RGB [0..1] -> PCS XYZ D50 (encoded in u1Fixed15)
    let mut a2b_clut = Vec::with_capacity(N * N * N * 3);
    for ir in 0..N {
        #[allow(clippy::cast_precision_loss)]
        let r = ir as f64 / (N - 1) as f64;
        for ig in 0..N {
            #[allow(clippy::cast_precision_loss)]
            let g = ig as f64 / (N - 1) as f64;
            for ib in 0..N {
                #[allow(clippy::cast_precision_loss)]
                let b = ib as f64 / (N - 1) as f64;
                let lin = monitor_to_linear(r, g, b);
                let xyz = mat_vec(&p3_to_xyz_d50, lin);
                a2b_clut.push(to_u16(xyz[0] / PCS_XYZ_SCALE));
                a2b_clut.push(to_u16(xyz[1] / PCS_XYZ_SCALE));
                a2b_clut.push(to_u16(xyz[2] / PCS_XYZ_SCALE));
            }
        }
    }

    // B2A1 (mBA): PCS XYZ D50 (u1Fixed15) -> Device RGB [0..1]
    let mut b2a_clut = Vec::with_capacity(N * N * N * 3);
    for ix in 0..N {
        #[allow(clippy::cast_precision_loss)]
        let x = (ix as f64 / (N - 1) as f64) * PCS_XYZ_SCALE;
        for iy in 0..N {
            #[allow(clippy::cast_precision_loss)]
            let y = (iy as f64 / (N - 1) as f64) * PCS_XYZ_SCALE;
            for iz in 0..N {
                #[allow(clippy::cast_precision_loss)]
                let z = (iz as f64 / (N - 1) as f64) * PCS_XYZ_SCALE;
                let lin = mat_vec(&xyz_d50_to_p3, [x, y, z]);
                let dev = linear_to_monitor(lin[0], lin[1], lin[2]);
                b2a_clut.push(to_u16(dev[0]));
                b2a_clut.push(to_u16(dev[1]));
                b2a_clut.push(to_u16(dev[2]));
            }
        }
    }

    let identity_trc = ToneReprCurve::Lut(vec![]); // empty curv = identity in ICC
    let identity_3 = vec![identity_trc.clone(), identity_trc.clone(), identity_trc];
    let mut grid_points = [0u8; 16];
    #[allow(clippy::cast_possible_truncation)]
    {
        grid_points[0] = N as u8;
        grid_points[1] = N as u8;
        grid_points[2] = N as u8;
    }

    let a2b = LutWarehouse::Multidimensional(LutMultidimensionalType {
        num_input_channels: 3,
        num_output_channels: 3,
        grid_points,
        clut: Some(LutStore::Store16(a2b_clut)),
        a_curves: identity_3.clone(),
        b_curves: identity_3.clone(),
        m_curves: vec![],
        matrix: Matrix3d::IDENTITY,
        bias: Vector3d::default(),
    });

    let b2a = LutWarehouse::Multidimensional(LutMultidimensionalType {
        num_input_channels: 3,
        num_output_channels: 3,
        grid_points,
        clut: Some(LutStore::Store16(b2a_clut)),
        a_curves: identity_3.clone(),
        b_curves: identity_3,
        m_curves: vec![],
        matrix: Matrix3d::IDENTITY,
        bias: Vector3d::default(),
    });

    let mut profile = ColorProfile::default();
    profile.profile_class = ProfileClass::DisplayDevice;
    profile.color_space = DataColorSpace::Rgb;
    profile.pcs = DataColorSpace::Xyz;
    profile.rendering_intent = RenderingIntent::RelativeColorimetric;
    profile.white_point = D50_XYZD;
    profile.media_white_point = Some(D50_XYZD);
    profile.chromatic_adaptation = Some(Matrix3d {
        v: cat::bradford_xy(D65_XY, D50_XY).map_err(|e| e.to_string())?,
    });
    profile.lut_a_to_b_colorimetric = Some(a2b);
    profile.lut_b_to_a_colorimetric = Some(b2a);
    profile.description = Some(ProfileText::Localizable(vec![LocalizableString::new(
        "en".to_owned(),
        "US".to_owned(),
        "LiteRAW Synthetic Monitor LUT (mAB/mBA)".to_owned(),
    )]));
    profile.copyright = Some(ProfileText::Localizable(vec![LocalizableString::new(
        "en".to_owned(),
        "US".to_owned(),
        LITERAW_COPYRIGHT.to_owned(),
    )]));

    profile
        .encode()
        .map_err(|e| format!("moxcms LUT encode: {e}"))
}

/// Extract a profile's major.minor ICC version from its 128-byte header (bytes 8..10).
#[must_use]
pub fn header_icc_version(bytes: &[u8]) -> Option<(u8, u8)> {
    if bytes.len() < 128 {
        return None;
    }
    let major = bytes[8];
    let minor = bytes[9] >> 4;
    Some((major, minor))
}

/// Verify an encoded ICC profile's colorants against `literaw-color` expected D50 XYZ (≤ `tol`).
///
/// # Errors
/// Returns an error if parsing fails or any colorant deviates > `tol`.
pub fn verify_encoded_colorants(
    bytes: &[u8],
    space: StandardSpace,
    tol: f64,
) -> Result<f64, String> {
    let parsed =
        ColorProfile::new_from_slice(bytes).map_err(|e| format!("moxcms re-parse failed: {e}"))?;
    let expected = space.expected_d50_colorants()?;
    let actual = [
        [
            parsed.red_colorant.x,
            parsed.green_colorant.x,
            parsed.blue_colorant.x,
        ],
        [
            parsed.red_colorant.y,
            parsed.green_colorant.y,
            parsed.blue_colorant.y,
        ],
        [
            parsed.red_colorant.z,
            parsed.green_colorant.z,
            parsed.blue_colorant.z,
        ],
    ];
    let mut max_err = 0.0_f64;
    for r in 0..3 {
        for c in 0..3 {
            max_err = max_err.max((actual[r][c] - expected[r][c]).abs());
        }
    }
    if max_err > tol {
        return Err(format!(
            "colorant max error {max_err:.6} exceeds tolerance {tol}"
        ));
    }
    Ok(max_err)
}

/// Read the 4-byte tag type signature (e.g. `b"mAB "`, `b"mBA "`) for a tag inside an ICC profile.
#[must_use]
pub fn tag_type_signature(bytes: &[u8], tag_sig: &[u8; 4]) -> Option<[u8; 4]> {
    if bytes.len() < 132 {
        return None;
    }
    let count = u32::from_be_bytes([bytes[128], bytes[129], bytes[130], bytes[131]]) as usize;
    for i in 0..count {
        let off = 132 + i * 12;
        if off + 12 > bytes.len() {
            break;
        }
        if &bytes[off..off + 4] == tag_sig {
            let data_off = u32::from_be_bytes([
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ]) as usize;
            if data_off + 4 <= bytes.len() {
                return Some([
                    bytes[data_off],
                    bytes[data_off + 1],
                    bytes[data_off + 2],
                    bytes[data_off + 3],
                ]);
            }
        }
    }
    None
}
