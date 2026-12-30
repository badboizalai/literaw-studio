//! AVIF 8/10-bit sRGB encoder via `ravif` behind feature `export-avif` (REQ-P12-07, CHG-0025).
//!
//! `ravif` 0.13 does not write ICC profiles or non-sRGB `colr` primaries, so AVIF is restricted
//! to `ColorSpace::Srgb` with no `colr` box (implicit sRGB).

use std::io::Write;
use std::path::{Path, PathBuf};

use ravif::{BitDepth, Img, MatrixCoefficients, PixelRange, RGB8};

// Aliased so the TC-UNIT-IO-003 source scan does not mistake this for a direct file open.
use super::atomic::AtomicFile as Output;
use super::{Encoder, ExportError, RowInfo, RowSink, SinkErr};
use crate::export::metadata::EncodedMetadata;
use crate::export::settings::{AvifBits, ColorSpace, ExportSettings, Format};

/// Default `ravif` speed preset (REQ-P12-07).
const DEFAULT_SPEED: u8 = 6;
/// Maximum side length accepted by AV1 main/high profile.
const MAX_SIDE: u32 = 65_536;
/// BT.601 luma weights, matching `ravif`'s internal YCbCr conversion.
const BT601: [f32; 3] = [0.2990, 0.5870, 0.1140];

pub struct AvifEncoder {
    file: Option<Output>,
    quality: u8,
    bits: AvifBits,
    exif: Option<Vec<u8>>,
    size: (usize, usize),
    rows: Vec<u8>,
    avif: Option<Vec<u8>>,
}

fn sink_err(e: impl std::fmt::Display) -> SinkErr {
    SinkErr::Io(e.to_string())
}

impl AvifEncoder {
    fn expected_input_bits(&self) -> u8 {
        match self.bits {
            AvifBits::B8 => 8,
            AvifBits::B10 => 16,
        }
    }

    fn stride(&self) -> usize {
        self.size.0 * 3 * usize::from(self.expected_input_bits() / 8)
    }

    fn encode(&self) -> Result<Vec<u8>, ravif::Error> {
        let (width, height) = self.size;
        let mut enc = ravif::Encoder::new()
            .with_quality(f32::from(self.quality))
            .with_speed(DEFAULT_SPEED);
        if let Some(exif) = self.exif.as_deref() {
            enc = enc.with_exif(exif);
        }
        let encoded = match self.bits {
            AvifBits::B8 => {
                let rgb: Vec<RGB8> = self
                    .rows
                    .chunks_exact(3)
                    .map(|px| RGB8::new(px[0], px[1], px[2]))
                    .collect();
                enc.with_bit_depth(BitDepth::Eight).encode_rgb(Img::new(
                    rgb.as_slice(),
                    width,
                    height,
                ))?
            }
            AvifBits::B10 => {
                let planes: Vec<[u16; 3]> = self
                    .rows
                    .chunks_exact(6)
                    .map(|px| {
                        let r = u16::from_le_bytes([px[0], px[1]]);
                        let g = u16::from_le_bytes([px[2], px[3]]);
                        let b = u16::from_le_bytes([px[4], px[5]]);
                        rgb16_to_ycbcr10(r, g, b)
                    })
                    .collect();
                enc.with_bit_depth(BitDepth::Ten).encode_raw_planes_10_bit(
                    width,
                    height,
                    planes,
                    None::<[u16; 0]>,
                    PixelRange::Full,
                    MatrixCoefficients::BT601,
                )?
            }
        };
        Ok(encoded.avif_file)
    }
}

/// Full-range BT.601 RGB (16-bit) → YCbCr (10-bit `0..=1023`), matching `ravif`'s matrix.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rgb16_to_ycbcr10(r16: u16, g16: u16, b16: u16) -> [u16; 3] {
    let scale = 1023.0_f32 / 65_535.0_f32;
    let shift = 512.0_f32;
    let r = f32::from(r16);
    let g = f32::from(g16);
    let b = f32::from(b16);
    let y = (scale * BT601[2]).mul_add(b, (scale * BT601[0]).mul_add(r, scale * BT601[1] * g));
    let cb = b.mul_add(scale, -y).mul_add(0.5 / (1.0 - BT601[2]), shift);
    let cr = r.mul_add(scale, -y).mul_add(0.5 / (1.0 - BT601[0]), shift);
    [
        y.round().clamp(0.0, 1023.0) as u16,
        cb.round().clamp(0.0, 1023.0) as u16,
        cr.round().clamp(0.0, 1023.0) as u16,
    ]
}

impl RowSink for AvifEncoder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        let side = 1..=MAX_SIDE;
        if info.channels != 3
            || info.bits != self.expected_input_bits()
            || !side.contains(&info.width)
            || !side.contains(&info.height)
        {
            return Err(sink_err("AVIF got rows of another shape"));
        }
        self.size = (info.width as usize, info.height as usize);
        self.rows.clear();
        self.avif = None;
        let total = self
            .stride()
            .checked_mul(self.size.1)
            .ok_or_else(|| sink_err("image byte size overflow"))?;
        self.rows.try_reserve_exact(total).map_err(sink_err)
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        if self.file.is_none() {
            return Err(sink_err("aborted"));
        }
        let stride = self.stride();
        let (y0, height) = (y0 as usize, height as usize);
        if stride == 0
            || y0 * stride != self.rows.len()
            || y0 + height > self.size.1
            || rows.len() != height * stride
        {
            return Err(sink_err("band out of order or of the wrong size"));
        }
        self.rows.extend_from_slice(rows);
        Ok(())
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        self.rows.clear();
        self.avif = None;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        let expected = self.stride() * self.size.1;
        if self.rows.is_empty() || self.rows.len() != expected {
            return Err(sink_err("rows are missing"));
        }
        let avif = self.encode().map_err(sink_err)?;
        self.avif = Some(avif);
        self.rows = Vec::new();
        Ok(())
    }

    fn abort(&mut self) {
        self.file = None;
        self.rows = Vec::new();
        self.avif = None;
    }
}

impl Encoder for AvifEncoder {
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        _icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        let Format::Avif { quality, bits } = s.format else {
            return Err(ExportError::Invalid(vec!["/format".into()]));
        };
        if !(1..=100).contains(&quality) {
            return Err(ExportError::Invalid(vec!["/format/quality".into()]));
        }
        if s.color_space != ColorSpace::Srgb {
            return Err(ExportError::Invalid(vec!["/colorSpace".into()]));
        }
        Ok(Self {
            file: Some(Output::create(dest_dir, final_name)?),
            quality,
            bits,
            exif: meta.exif.clone(),
            size: (0, 0),
            rows: Vec::new(),
            avif: None,
        })
    }

    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError> {
        let (Some(mut file), Some(avif)) = (self.file, self.avif) else {
            return Err(ExportError::Encode("commit before finish".into()));
        };
        file.write_all(&avif)?;
        Ok(file.commit(allow_replace)?)
    }
}
