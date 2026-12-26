//! N06-RGB (SPEC-P04 §3.9). Decoded display RGB → scene-linear Rec.2020.

use bytemuck::{Pod, Zeroable};
use literaw_color::ColorError;
use literaw_color::cat::bradford_xy;
use literaw_color::drt::{DRT_V1, inverse};
use literaw_color::icc::decode_rgb;
use literaw_color::primaries::{ADOBE_RGB, DISPLAY_P3, PROPHOTO, REC2020, SRGB, mat_mul};
use literaw_color::transfer::Transfer;

pub const WGSL: &str = concat!(
    include_str!("../../../literaw-gpu/shaders/color/common.wgsl"),
    include_str!("../../../literaw-gpu/shaders/color/transfer.wgsl"),
    include_str!("../../../literaw-gpu/shaders/color/rgb_input.wgsl"),
);

/// Known source encodings for the analytic path. Use linear Rec.2020 when
/// uploading pixels already converted by the CPU ICC transform.
#[derive(Clone, Copy, Debug)]
pub enum RgbEncoding {
    LinearRec2020,
    Srgb,
    DisplayP3,
    AdobeRgb,
    ProPhoto,
}

#[derive(Clone, Copy, Debug)]
pub enum RgbSource<'a> {
    Standard(RgbEncoding),
    Icc(&'a [u8]),
    /// H.273 color primaries and transfer characteristics of decoded RGB.
    Cicp([u8; 2]),
}

impl<'a> RgbSource<'a> {
    /// Embedded ICC is authoritative. With neither tag, assume sRGB.
    #[must_use]
    pub fn from_metadata(icc: Option<&'a [u8]>, cicp: Option<[u8; 2]>) -> Self {
        if let Some(icc) = icc {
            Self::Icc(icc)
        } else if let Some(cicp) = cicp {
            Self::Cicp(cicp)
        } else {
            Self::Standard(RgbEncoding::Srgb)
        }
    }
}

/// GPU uniform at binding 1. Binding 0 uses `literaw_color::drt::gpu_params`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RgbInputParamsGpu {
    /// Three padded columns.
    to_work: [[f32; 4]; 3],
    transfer: u32,
    pad: [u32; 3],
}

impl RgbEncoding {
    /// Matrix and transfer for the decoded source, shared by the CPU and GPU paths.
    ///
    /// # Errors
    /// Returns a color error if the space's primaries cannot form a matrix.
    #[allow(clippy::cast_possible_truncation)]
    pub fn gpu_params(self) -> Result<RgbInputParamsGpu, ColorError> {
        let (primaries, transfer) = match self {
            Self::LinearRec2020 => (REC2020, 0),
            Self::Srgb => (SRGB, 1),
            Self::DisplayP3 => (DISPLAY_P3, 1),
            Self::AdobeRgb => (ADOBE_RGB, 2),
            Self::ProPhoto => (PROPHOTO, 3),
        };
        let matrix = mat_mul(
            &REC2020.xyz_to_rgb()?,
            &mat_mul(
                &bradford_xy(primaries.white, REC2020.white)?,
                &primaries.rgb_to_xyz()?,
            ),
        );
        Ok(RgbInputParamsGpu {
            to_work: [0, 1, 2].map(|col| {
                [
                    matrix[0][col] as f32,
                    matrix[1][col] as f32,
                    matrix[2][col] as f32,
                    0.0,
                ]
            }),
            transfer,
            pad: [0; 3],
        })
    }
}

/// Convert normalized, decoded RGB into scene-linear working pixels.
///
/// # Errors
/// Returns a color error for an unreadable or unsupported color profile.
#[allow(clippy::cast_possible_truncation)]
pub fn rgb_to_working(
    samples: &[[f32; 3]],
    source: RgbSource<'_>,
) -> Result<Vec<[f32; 3]>, ColorError> {
    let mut linear = match source {
        RgbSource::Icc(icc) => decode_rgb(samples, Some(icc), None)?,
        RgbSource::Cicp(cicp) => decode_rgb(samples, None, Some(cicp))?,
        RgbSource::Standard(RgbEncoding::LinearRec2020) => samples.to_vec(),
        RgbSource::Standard(encoding) => {
            let params = encoding.gpu_params()?;
            let transfer = match encoding {
                RgbEncoding::AdobeRgb => Transfer::AdobeRgb,
                RgbEncoding::ProPhoto => Transfer::ProPhoto,
                _ => Transfer::Srgb,
            };
            let [red_column, green_column, blue_column] = params.to_work;
            samples
                .iter()
                .map(|sample| {
                    let [red, green, blue] = sample.map(|v| transfer.decode(f64::from(v)) as f32);
                    [0, 1, 2].map(|i| {
                        red_column[i] * red + green_column[i] * green + blue_column[i] * blue
                    })
                })
                .collect()
        }
    };
    for rgb in &mut linear {
        *rgb = inverse(rgb.map(|v| v.min(DRT_V1.y_max as f32)), &DRT_V1);
    }
    Ok(linear)
}
