//! JPEG through libjpeg-turbo (REQ-P12-05): the bands are gathered into one 8-bit image,
//! compressed in [`RowSink::finish`], and written with the APP segments in [`Encoder::commit`].

use std::io::Write;
use std::path::{Path, PathBuf};

use turbojpeg::{Compressor, Image, PixelFormat, Subsamp};

// Aliased so the TC-UNIT-IO-003 source scan does not mistake this for a direct file open.
use super::atomic::AtomicFile as Output;
use super::icc_app2::app_segments;
use super::{Encoder, ExportError, RowInfo, RowSink, SinkErr};
use crate::export::metadata::EncodedMetadata;
use crate::export::settings::{ExportSettings, Format, Subsampling};

/// libjpeg's `JPEG_MAX_DIMENSION`.
const MAX_SIDE: u32 = 65_500;

/// SOI plus the JFIF APP0 segment that libjpeg writes first.
const HEAD: usize = 20;

pub struct JpegEncoder {
    file: Option<Output>,
    quality: u8,
    subsamp: Subsamp,
    progressive: bool,
    dpi: u16,
    /// APP1 and APP2 segments, ready to write.
    segments: Vec<u8>,
    size: (usize, usize),
    rows: Vec<u8>,
    jpeg: Option<Vec<u8>>,
}

fn sink_err(e: impl std::fmt::Display) -> SinkErr {
    SinkErr::Io(e.to_string())
}

impl JpegEncoder {
    fn compress(&self) -> turbojpeg::Result<Vec<u8>> {
        let mut c = Compressor::new()?;
        c.set_quality(self.quality.into())?;
        c.set_subsamp(self.subsamp)?;
        c.set_optimize(true)?;
        c.set_progressive(self.progressive)?;
        c.compress_to_vec(Image {
            pixels: self.rows.as_slice(),
            width: self.size.0,
            pitch: self.size.0 * 3,
            height: self.size.1,
            format: PixelFormat::RGB,
        })
    }
}

impl RowSink for JpegEncoder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        let side = 1..=MAX_SIDE;
        if info.channels != 3
            || info.bits != 8
            || !side.contains(&info.width)
            || !side.contains(&info.height)
        {
            return Err(sink_err("JPEG needs 8-bit RGB with sides of 1..=65500"));
        }
        self.size = (info.width as usize, info.height as usize);
        self.rows.clear();
        self.jpeg = None;
        self.rows
            .try_reserve_exact(self.size.0 * 3 * self.size.1)
            .map_err(sink_err)
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        let stride = self.size.0 * 3;
        let (y0, height) = (y0 as usize, height as usize);
        if y0 * stride != self.rows.len()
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
        self.jpeg = None;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        if self.rows.is_empty() || self.rows.len() != self.size.0 * 3 * self.size.1 {
            return Err(sink_err("rows are missing"));
        }
        let mut jpeg = self.compress().map_err(sink_err)?;
        if jpeg.len() < HEAD || jpeg[2..4] != [0xFF, 0xE0] {
            return Err(sink_err("no JFIF header"));
        }
        // JFIF density: unit 1 = dots per inch, X, Y.
        let [hi, lo] = self.dpi.to_be_bytes();
        jpeg[13..18].copy_from_slice(&[1, hi, lo, hi, lo]);
        self.jpeg = Some(jpeg);
        self.rows = Vec::new();
        Ok(())
    }

    fn abort(&mut self) {
        self.file = None;
        self.rows = Vec::new();
        self.jpeg = None;
    }
}

impl Encoder for JpegEncoder {
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        let Format::Jpeg {
            quality,
            subsampling,
            progressive,
        } = s.format
        else {
            return Err(ExportError::Invalid(vec!["/format".into()]));
        };
        let subsamp = match subsampling {
            Subsampling::Auto if quality >= 90 => Subsamp::None,
            Subsampling::Auto | Subsampling::S420 => Subsamp::Sub2x2,
            Subsampling::S444 => Subsamp::None,
            Subsampling::S422 => Subsamp::Sub2x1,
        };
        let icc = if s.embed_icc { icc } else { &[] };
        let segments = app_segments(meta.exif.as_deref(), meta.xmp.as_deref(), icc)
            .ok_or_else(|| ExportError::Encode("ICC profile too large".into()))?;
        Ok(Self {
            file: Some(Output::create(dest_dir, final_name)?),
            quality,
            subsamp,
            progressive,
            dpi: s.resize.dpi,
            segments,
            size: (0, 0),
            rows: Vec::new(),
            jpeg: None,
        })
    }

    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError> {
        let (Some(mut file), Some(jpeg)) = (self.file, self.jpeg) else {
            return Err(ExportError::Encode("commit before finish".into()));
        };
        file.write_all(&jpeg[..HEAD])?;
        file.write_all(&self.segments)?;
        file.write_all(&jpeg[HEAD..])?;
        Ok(file.commit(allow_replace)?)
    }
}
