//! `ColorData` from LibRaw's `color` struct: black/white levels, as-shot WB, `cam_xyz` and the
//! DNG tags (SPEC-P01 REQ-P01-02, plan §2 step 7).

use literaw_raw_sys as sys;

use crate::cfa::Cfa;
use crate::source::RawError;

/// Color description of one decoded file.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorData {
    /// Black level per CFA position of the active area: `period²` values, row-major.
    pub black_per_cfa: Vec<f32>,
    pub white: f32,
    /// `[R, G, B]` multipliers with G = 1.
    pub wb_as_shot: [f32; 3],
    /// XYZ(D65) → camera (LibRaw `cam_xyz`); all zero when unknown.
    pub cam_xyz: [[f32; 3]; 3],
    /// `Some` only for DNG files.
    pub dng: Option<DngColor>,
    /// DNG `BaselineExposure`, 0.0 when absent.
    pub baseline_exposure_ev: f32,
}

/// DNG color tags; index 0/1 is calibration set 1/2.
#[derive(Debug, Clone, PartialEq)]
pub struct DngColor {
    /// EXIF `LightSource` (17 = Standard A, 21 = D65); 0 = unknown.
    pub illuminants: [u16; 2],
    pub color_matrix: [Option<[[f32; 3]; 3]>; 2],
    pub forward_matrix: [Option<[[f32; 3]; 3]>; 2],
    pub as_shot_neutral: Option<[f32; 3]>,
}

impl ColorData {
    /// Converts LibRaw's color data after `unpack`. `color` is a `libraw_COLOR`-style lookup in
    /// active-area coordinates (0..=3, G2 = 3), as for [`Cfa::from_layout`].
    ///
    /// # Errors
    /// [`RawError::Corrupt`] when the white level is not finite and positive, the black pattern is
    /// out of bounds or does not repeat with the CFA period, or any black level is non-finite or
    /// greater than or equal to the white level.
    pub fn from_libraw(
        c: &sys::libraw_colordata_t,
        is_dng: bool,
        cfa: &Cfa,
        color: impl Fn(u32, u32) -> i32,
    ) -> Result<Self, RawError> {
        let white = c
            .linear_max
            .iter()
            .copied()
            .filter(|&v| v > 0)
            .min()
            .unwrap_or(c.maximum);
        #[allow(clippy::cast_precision_loss)] // sensor levels are far below 2^24
        let white = white as f32;
        let black_per_cfa = black_per_cfa(c, cfa, color)?;
        validate_levels(&black_per_cfa, white)?;
        let exposure = c.dng_levels.baseline_exposure;
        let cam_xyz = [c.cam_xyz[0], c.cam_xyz[1], c.cam_xyz[2]];
        Ok(Self {
            black_per_cfa,
            white,
            wb_as_shot: green_normalized(&c.cam_mul)
                .or_else(|| green_normalized(&c.pre_mul))
                .unwrap_or([1.0; 3]),
            cam_xyz: matrix(cam_xyz).unwrap_or_default(),
            dng: is_dng.then(|| dng_color(c)),
            // LibRaw leaves -999 when the tag is absent.
            baseline_exposure_ev: if is_dng && exposure.is_finite() && exposure > -999.0 {
                exposure
            } else {
                0.0
            },
        })
    }
}

fn validate_levels(black_per_cfa: &[f32], white: f32) -> Result<(), RawError> {
    if !white.is_finite() || white <= 0.0 {
        return Err(corrupt("white level"));
    }
    if black_per_cfa.is_empty()
        || !black_per_cfa
            .iter()
            .all(|&b| b.is_finite() && b < white && (white - b).is_finite())
    {
        return Err(corrupt("black level"));
    }
    Ok(())
}

fn corrupt(reason: &'static str) -> RawError {
    RawError::Corrupt {
        reason,
        partial: false,
    }
}

/// `black + cblack[color] + cblack[6..]` repeated `cblack[4]` rows × `cblack[5]` columns.
fn black_per_cfa(
    c: &sys::libraw_colordata_t,
    cfa: &Cfa,
    color: impl Fn(u32, u32) -> i32,
) -> Result<Vec<f32>, RawError> {
    let bad = || corrupt("black pattern");
    let (rows, cols) = (c.cblack[4], c.cblack[5]);
    let len = rows.checked_mul(cols).ok_or_else(bad)? as usize;
    let pattern = c.cblack[6..].get(..len).ok_or_else(bad)?;
    let (rows, cols) = if len == 0 { (1, 1) } else { (rows, cols) };
    let period = u32::try_from(cfa.period()).map_err(|_| bad())?;
    let mut out = Vec::new();
    // Visit every alignment of the pattern against the CFA tile; both sizes are bounded above.
    for r in 0..period * rows {
        for col in 0..period * cols {
            let channel = usize::try_from(color(r, col))
                .ok()
                .filter(|&i| i < 4)
                .ok_or_else(bad)?;
            let repeat = pattern
                .get(((r % rows) * cols + col % cols) as usize)
                .copied()
                .unwrap_or(0);
            let sum = u64::from(c.black) + u64::from(c.cblack[channel]) + u64::from(repeat);
            #[allow(clippy::cast_precision_loss)]
            let value = sum as f32;
            // First visits of each cell happen in row-major order; later ones must agree.
            let cell = ((r % period) * period + col % period) as usize;
            if cell == out.len() {
                out.push(value);
            } else if out.get(cell) != Some(&value) {
                return Err(bad());
            }
        }
    }
    Ok(out)
}

fn green_normalized(mul: &[f32; 4]) -> Option<[f32; 3]> {
    let rgb = [mul[0], mul[1], mul[2]];
    let wb = rgb.map(|v| v / rgb[1]);
    rgb.iter()
        .chain(&wb)
        .all(|v| v.is_finite() && *v > 0.0)
        .then_some(wb)
}

/// `None` for an absent (all zero) or non-finite matrix.
fn matrix(m: [[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let cells = m.as_flattened();
    (cells.iter().all(|v| v.is_finite()) && cells.iter().any(|&v| v != 0.0)).then_some(m)
}

fn dng_color(c: &sys::libraw_colordata_t) -> DngColor {
    let sets = &c.dng_color;
    let neutral = &c.dng_levels.asshotneutral;
    let neutral = [neutral[0], neutral[1], neutral[2]];
    DngColor {
        // LibRaw leaves `LIBRAW_WBI_None` (0xFFFF) when the tag is absent.
        illuminants: std::array::from_fn(|i| match sets[i].illuminant {
            u16::MAX => 0,
            v => v,
        }),
        color_matrix: std::array::from_fn(|i| {
            let m = &sets[i].colormatrix;
            matrix([m[0], m[1], m[2]])
        }),
        forward_matrix: std::array::from_fn(|i| {
            matrix(sets[i].forwardmatrix.map(|row| [row[0], row[1], row[2]]))
        }),
        as_shot_neutral: neutral
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
            .then_some(neutral),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_levels_rejects_non_finite_and_invalid_ranges() {
        assert!(validate_levels(&[0.0, 512.0, 512.0, 513.0], 16383.0).is_ok());

        for bad_white in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                matches!(
                    validate_levels(&[0.0; 4], bad_white),
                    Err(RawError::Corrupt { .. })
                ),
                "white = {bad_white}"
            );
        }

        assert!(matches!(
            validate_levels(&[], 16383.0),
            Err(RawError::Corrupt { .. })
        ));

        for bad_black in [16383.0, 16384.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                matches!(
                    validate_levels(&[0.0, bad_black, 0.0, 0.0], 16383.0),
                    Err(RawError::Corrupt { .. })
                ),
                "black = {bad_black}"
            );
        }

        assert!(matches!(
            validate_levels(&[-f32::MAX, 0.0, 0.0, 0.0], f32::MAX),
            Err(RawError::Corrupt { .. })
        ));
    }
}
