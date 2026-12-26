//! SYN-WB: 12 illuminants × Duv {−0.01, 0, +0.01} lighting one scene, seen by the non-Luther
//! virtual camera of SPEC-P04 (golden-manifest; input of the auto-WB gate).
//!
//! The CIE daylight basis S0/S1/S2 (10 nm) and fluorescent F2/F11 (5 nm) tables are CIE 15
//! data typed by hand; `illuminant_chromaticities_match_cie` checks them against the
//! published white points.

// Image sizes are tiny compared with f64/f32 precision.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use cc_synth::camera::{FittedDngMatrices, VirtualCamera, fit_dng_matrices};
use cc_synth::spectral::{
    CIE_1931_2DEG, ILLUM_D65, N_BANDS, WAVELENGTHS_NM, colorchecker_24, planck_spd,
    reflectance_to_xyz,
};
use literaw_color::ColorError;
use literaw_color::cct::{cct_duv_from_xy, xy_from_cct_duv};
use literaw_color::primaries::{Vec3, mat_inv, mat_vec, xyz_to_xy};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};

pub const WIDTH: usize = 120;
pub const HEIGHT: usize = 120;
/// Rows of the skin region: 40 % of the frame.
const SKIN_ROWS: usize = 48;
const CELL: usize = 20;
/// Height of each of the 4 non-skin patch rows (`48 + 4 * 18 = 120`, even for Bayer 2×2).
const ROW_H: usize = 18;
/// Level of the flat 90 % reflector on the brightest channel.
const EXPOSURE: f64 = 0.75;

#[rustfmt::skip]
const S0: [f64; N_BANDS] = [
    63.4, 65.8, 94.8, 104.8, 105.9, 96.8, 113.9, 125.6, 125.5, 121.3, 121.3, 113.5, 113.1, 110.8,
    106.5, 108.8, 105.3, 104.4, 100.0, 96.0, 95.1, 89.1, 90.5, 90.3, 88.4, 84.0, 85.1, 81.9, 82.6,
    84.9, 81.3, 71.9, 74.3, 76.4, 63.3, 71.7,
];
#[rustfmt::skip]
const S1: [f64; N_BANDS] = [
    38.5, 35.0, 43.4, 46.3, 43.9, 37.1, 36.7, 35.9, 32.6, 27.9, 24.3, 20.1, 16.2, 13.2, 8.6, 6.1,
    4.2, 1.9, 0.0, -1.6, -3.5, -3.5, -5.8, -7.2, -8.6, -9.5, -10.9, -10.7, -12.0, -14.0, -13.6,
    -12.0, -13.3, -12.9, -10.6, -11.6,
];
#[rustfmt::skip]
const S2: [f64; N_BANDS] = [
    3.0, 1.2, -1.1, -0.5, -0.7, -1.2, -2.6, -2.9, -2.8, -2.6, -2.6, -1.8, -1.5, -1.3, -1.2, -1.0,
    -0.5, -0.3, 0.0, 0.2, 0.5, 2.1, 3.2, 4.1, 4.7, 5.1, 6.7, 7.3, 8.6, 9.8, 10.2, 8.3, 9.6, 8.5,
    7.0, 7.6,
];
#[rustfmt::skip]
const F2_5NM: [f64; 71] = [
    1.18, 1.48, 1.84, 2.15, 3.44, 15.69, 3.85, 3.74, 4.19, 4.62, 5.06, 34.98, 11.81, 6.27, 6.63,
    6.93, 7.19, 7.40, 7.54, 7.62, 7.65, 7.62, 7.62, 7.45, 7.28, 7.15, 7.05, 7.04, 7.16, 7.47,
    8.04, 8.88, 10.01, 24.88, 16.64, 14.59, 16.16, 17.56, 18.62, 21.47, 22.79, 19.29, 18.66,
    17.73, 16.54, 15.21, 13.80, 12.36, 10.95, 9.65, 8.40, 7.32, 6.31, 5.43, 4.68, 4.02, 3.45,
    2.96, 2.55, 2.19, 1.89, 1.64, 1.53, 1.27, 1.10, 0.99, 0.88, 0.76, 0.68, 0.61, 0.56,
];
#[rustfmt::skip]
const F11_5NM: [f64; 71] = [
    0.91, 0.63, 0.46, 0.37, 1.29, 12.68, 1.59, 1.79, 2.46, 3.33, 4.49, 33.94, 12.13, 6.95, 7.19,
    7.12, 6.72, 6.13, 5.46, 4.79, 5.66, 14.29, 14.96, 8.97, 4.72, 2.33, 1.47, 1.10, 0.89, 0.83,
    1.18, 4.90, 39.59, 72.84, 32.61, 7.52, 2.83, 1.96, 1.67, 4.43, 11.28, 14.76, 12.73, 9.74,
    7.33, 9.72, 55.27, 42.58, 13.18, 13.16, 12.26, 5.11, 2.07, 2.34, 3.58, 3.01, 2.48, 2.14, 1.54,
    1.33, 1.46, 1.94, 2.00, 1.20, 1.35, 4.10, 5.58, 2.51, 0.57, 0.27, 0.23,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Illuminant {
    Blackbody(u16),
    D50,
    D65,
    D75,
    F2,
    F11,
}

impl Illuminant {
    pub const ALL: [Self; 12] = [
        Self::Blackbody(2500),
        Self::Blackbody(3200),
        Self::Blackbody(4000),
        Self::Blackbody(5000),
        Self::Blackbody(6500),
        Self::Blackbody(8000),
        Self::Blackbody(10000),
        Self::D50,
        Self::D65,
        Self::D75,
        Self::F2,
        Self::F11,
    ];

    fn base_spd(self) -> [f64; N_BANDS] {
        match self {
            Self::Blackbody(t) => planck_spd(f64::from(t)),
            Self::D50 => daylight_spd(5003.0),
            Self::D65 => ILLUM_D65,
            Self::D75 => daylight_spd(7504.0),
            Self::F2 => band_10nm(&F2_5NM),
            Self::F11 => band_10nm(&F11_5NM),
        }
    }

    /// Spectrum moved by `duv` (CIE 1960) from the illuminant's own chromaticity, same
    /// luminance: `S·(1 + Σ kⱼ·bⱼ)` with three broad bands `bⱼ`, solved linearly.
    ///
    /// # Errors
    /// [`ColorError`] if the 3×3 system is singular.
    pub fn spd(self, duv: f64) -> Result<[f64; N_BANDS], ColorError> {
        let base = self.base_spd();
        if duv == 0.0 {
            return Ok(base);
        }
        let xyz = integrate(&base);
        let (cct, own_duv) = cct_duv_from_xy(xyz_to_xy(xyz)?);
        let at = |d: f64| xy_from_cct_duv(cct, d).to_xyz();
        let (from, to) = (at(own_duv)?, at(own_duv + duv)?);
        let delta: Vec3 = std::array::from_fn(|c| (to[c] - from[c]) * xyz[1]);
        let band = |mu: f64| -> [f64; N_BANDS] {
            std::array::from_fn(|i| (-0.5 * ((WAVELENGTHS_NM[i] - mu) / 45.0).powi(2)).exp())
        };
        let bands = [band(450.0), band(540.0), band(610.0)];
        let columns = bands.map(|b| integrate(&std::array::from_fn(|i| base[i] * b[i])));
        let m = std::array::from_fn(|row| std::array::from_fn(|col| columns[col][row]));
        let k = mat_vec(&mat_inv(&m)?, delta);
        Ok(std::array::from_fn(|i| {
            base[i] * (1.0 + (0..3).map(|j| k[j] * bands[j][i]).sum::<f64>())
        }))
    }

    /// CIE XYZ of the (offset) illuminant, `Y = 1`.
    ///
    /// # Errors
    /// See [`Illuminant::spd`].
    pub fn white_xyz(self, duv: f64) -> Result<Vec3, ColorError> {
        Ok(reflectance_to_xyz(&[1.0; N_BANDS], &self.spd(duv)?))
    }
}

fn integrate(spd: &[f64; N_BANDS]) -> Vec3 {
    let mut xyz = [0.0; 3];
    for (s, cmf) in spd.iter().zip(&CIE_1931_2DEG) {
        for c in 0..3 {
            xyz[c] += s * cmf[c];
        }
    }
    xyz
}

/// CIE daylight of correlated colour temperature `t` (4000–25000 K).
fn daylight_spd(t: f64) -> [f64; N_BANDS] {
    let x = if t <= 7000.0 {
        -4.607e9 / t.powi(3) + 2.9678e6 / t.powi(2) + 0.09911e3 / t + 0.244_063
    } else {
        -2.0064e9 / t.powi(3) + 1.9018e6 / t.powi(2) + 0.24748e3 / t + 0.237_04
    };
    let y = -3.0 * x * x + 2.87 * x - 0.275;
    let m = 0.0241 + 0.2562 * x - 0.7341 * y;
    let m1 = (-1.3515 - 1.7703 * x + 5.9114 * y) / m;
    let m2 = (0.03 - 31.4424 * x + 30.0717 * y) / m;
    std::array::from_fn(|i| S0[i] + m1 * S1[i] + m2 * S2[i])
}

/// 5 nm → 10 nm with a triangular (¼ ½ ¼) bandpass, so mercury lines keep their energy.
fn band_10nm(fine: &[f64; 71]) -> [f64; N_BANDS] {
    std::array::from_fn(|i| {
        let j = 2 * i;
        let left = fine[j.saturating_sub(1)];
        let right = fine[(j + 1).min(70)];
        0.25 * left + 0.5 * fine[j] + 0.25 * right
    })
}

/// Reflectance of pixel `(x, y)`; `skin` is the light-skin patch.
fn scene(patches: &[[f64; N_BANDS]; 24], x: usize, y: usize) -> [f64; N_BANDS] {
    if y < SKIN_ROWS {
        patches[1]
    } else if y < HEIGHT - ROW_H {
        // 6 × 2 of the colour patches (indices 0–11), then 0–5 greys (18–23).
        let (col, row) = (x / CELL, (y - SKIN_ROWS) / ROW_H);
        patches[if row < 2 { row * 6 + col } else { 18 + col }]
    } else {
        match x / CELL {
            0 | 1 => [0.18; N_BANDS],
            // Saturated: blue, green, red (patches 13–15).
            c @ 2..=4 => patches[10 + c],
            // Clipped: 4× the flat 90 % reflector.
            _ => [3.6; N_BANDS],
        }
    }
}

#[derive(Debug, Clone)]
pub struct WbCase {
    pub illuminant: Illuminant,
    pub duv: f64,
    /// Camera response to a flat reflector, `G = 1`: what a correct AWB must neutralise.
    pub neutral: [f64; 3],
    /// RGGB mosaic in camera space, clipped to [0, 1].
    pub mosaic: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct WbSet {
    pub width: usize,
    pub height: usize,
    pub skin_mask: Vec<bool>,
    /// DNG tags of the virtual camera, shared by all cases.
    pub dng: FittedDngMatrices,
    pub cases: Vec<WbCase>,
}

/// All 36 cases. `seed` drives a 1 % reflectance texture.
///
/// # Errors
/// [`ColorError`] if an illuminant offset or the DNG matrix fit is singular.
pub fn syn_wb(seed: u64) -> Result<WbSet, ColorError> {
    let cam = VirtualCamera::NonLutherGauss;
    let patches = colorchecker_24();
    let dng = fit_dng_matrices(cam, &patches)?;
    let reflectances: [[f64; N_BANDS]; 24] = std::array::from_fn(|i| patches[i].reflectance);
    let mut u = crate::uniform(seed);
    let shade: Vec<f64> = (0..WIDTH * HEIGHT).map(|_| 0.99 + 0.02 * u()).collect();
    let mut cases = Vec::with_capacity(36);
    for illuminant in Illuminant::ALL {
        for duv in [-0.01, 0.0, 0.01] {
            let spd = illuminant.spd(duv)?;
            let white = cam.response(&[1.0; N_BANDS], &spd);
            let gain = EXPOSURE / (0.9 * white[0].max(white[1]).max(white[2]));
            let rgb: Vec<[f32; 3]> = shade
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    let refl = scene(&reflectances, i % WIDTH, i / WIDTH);
                    cam.response(&refl, &spd)
                        .map(|v| (v * gain * k).min(1.0) as f32)
                })
                .collect();
            cases.push(WbCase {
                illuminant,
                duv,
                neutral: white.map(|v| v / white[1]),
                mosaic: remosaic(&rgb, WIDTH, HEIGHT, Pattern::Rggb),
            });
        }
    }
    Ok(WbSet {
        width: WIDTH,
        height: HEIGHT,
        skin_mask: (0..WIDTH * HEIGHT).map(|i| i / WIDTH < SKIN_ROWS).collect(),
        dng,
        cases,
    })
}
