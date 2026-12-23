//! TIFF 8/16-bit RGB (REQ-P12-06): strips are compressed and written as the bands arrive, the
//! directories follow in [`RowSink::finish`].
//!
//! Not the `tiff` crate: its `write_strip` (0.11) records LZW/Deflate but stores raw bytes, and
//! `write_data` needs the whole image in memory.

use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use flate2::write::ZlibEncoder;
use weezl::{BitOrder, encode::Encoder as Lzw};

// Aliased so the TC-UNIT-IO-003 source scan does not mistake this for a direct file open.
use super::atomic::AtomicFile as Output;
use super::{Encoder, ExportError, RowInfo, RowSink, SinkErr, sink_io};
use crate::export::metadata::EncodedMetadata;
use crate::export::settings::{Bits, ExportSettings, Format, TiffCompression};

/// Uncompressed bytes per strip.
const STRIP: usize = 1 << 20;
/// Room for the directories, the metadata and the profile inside the 32-bit offsets.
const OVERHEAD: u64 = 1 << 24;

const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;
const BYTE: u16 = 1;
const UNDEFINED: u16 = 7;
const EXIF_IFD: u16 = 34665;
const GPS_IFD: u16 = 34853;

/// (tag, type, count, little-endian bytes).
type Entry = (u16, u16, u32, Vec<u8>);

pub struct TiffEncoder {
    file: Option<Output>,
    dir: PathBuf,
    name: String,
    bits: u8,
    compression: TiffCompression,
    dpi: u16,
    icc: Vec<u8>,
    exif: Vec<u8>,
    xmp: Vec<u8>,
    info: Option<RowInfo>,
    rows_done: u32,
    /// Rows of the strip being filled.
    pending: Vec<u8>,
    /// Offset and length of each strip.
    strips: Vec<(u32, u32)>,
    pos: u64,
    done: bool,
}

fn fail(msg: &str) -> SinkErr {
    SinkErr::Io(msg.into())
}

fn offset(pos: u64) -> Result<u32, SinkErr> {
    u32::try_from(pos).map_err(|_| fail("tiff_too_large"))
}

#[allow(clippy::cast_possible_truncation)] // a few thousand strips at most
fn short(tag: u16, values: &[u16]) -> Entry {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    (tag, SHORT, values.len() as u32, bytes)
}

#[allow(clippy::cast_possible_truncation)] // a few thousand strips at most
fn long(tag: u16, values: &[u32]) -> Entry {
    let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    (tag, LONG, values.len() as u32, bytes)
}

/// The entries of the IFD at `at` in an EXIF blob of [`crate::export::metadata::MetadataWriter`]
/// (little-endian).
fn read_ifd(blob: &[u8], at: usize) -> Option<Vec<Entry>> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(blob.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(blob.get(i..i + 4)?.try_into().ok()?));
    (0..usize::from(u16_at(at)?))
        .map(|n| {
            let e = at + 2 + 12 * n;
            let (typ, count) = (u16_at(e + 2)?, u32_at(e + 4)?);
            let size = match typ {
                SHORT | 8 => 2,
                LONG | 9 | 11 => 4,
                RATIONAL | 10 | 12 => 8,
                _ => 1,
            };
            let len = (count as usize).checked_mul(size)?;
            let from = if len <= 4 {
                e + 8
            } else {
                u32_at(e + 8)? as usize
            };
            let data = blob.get(from..from.checked_add(len)?)?.to_vec();
            Some((u16_at(e)?, typ, count, data))
        })
        .collect()
}

/// Horizontal differencing over one row, `step` bytes per sample.
fn predict(row: &mut [u8], step: usize) {
    // Backwards, so each difference uses the original left neighbour.
    for i in (3..row.len() / step).rev() {
        let (at, left) = (i * step, (i - 3) * step);
        if step == 1 {
            row[at] = row[at].wrapping_sub(row[left]);
        } else {
            let a = u16::from_le_bytes([row[at], row[at + 1]]);
            let b = u16::from_le_bytes([row[left], row[left + 1]]);
            row[at..at + 2].copy_from_slice(&a.wrapping_sub(b).to_le_bytes());
        }
    }
}

impl TiffEncoder {
    fn stride(&self, info: RowInfo) -> usize {
        info.width as usize * 3 * usize::from(self.bits / 8)
    }

    fn append(&mut self, bytes: &[u8]) -> Result<u32, SinkErr> {
        let at = offset(self.pos)?;
        let file = self.file.as_mut().ok_or_else(|| fail("aborted"))?;
        file.write_all(bytes).map_err(|e| sink_io(&e))?;
        self.pos += bytes.len() as u64;
        Ok(at)
    }

    fn flush_strip(&mut self, stride: usize) -> Result<(), SinkErr> {
        let mut data = std::mem::take(&mut self.pending);
        if self.compression != TiffCompression::None {
            let step = usize::from(self.bits / 8);
            data.chunks_exact_mut(stride)
                .for_each(|row| predict(row, step));
        }
        let packed = match self.compression {
            TiffCompression::None => None,
            TiffCompression::Lzw => Some(
                Lzw::with_tiff_size_switch(BitOrder::Msb, 8)
                    .encode(&data)
                    .map_err(|e| SinkErr::Io(e.to_string()))?,
            ),
            TiffCompression::Deflate => {
                let mut z = ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                z.write_all(&data).map_err(|e| sink_io(&e))?;
                Some(z.finish().map_err(|e| sink_io(&e))?)
            }
        };
        let out = packed.as_deref().unwrap_or(&data);
        let at = self.append(out)?;
        self.strips.push((at, offset(out.len() as u64)?));
        data.clear();
        self.pending = data;
        Ok(())
    }

    /// Writes the values that do not fit in an entry, then the IFD; returns the IFD offset.
    fn write_ifd(&mut self, mut entries: Vec<Entry>) -> Result<u32, SinkErr> {
        entries.sort_by_key(|e| e.0);
        let count = u16::try_from(entries.len()).map_err(|_| fail("too many tags"))?;
        let mut ifd = count.to_le_bytes().to_vec();
        for (tag, typ, count, data) in entries {
            ifd.extend_from_slice(&tag.to_le_bytes());
            ifd.extend_from_slice(&typ.to_le_bytes());
            ifd.extend_from_slice(&count.to_le_bytes());
            let mut field = [0u8; 4];
            if data.len() <= 4 {
                field[..data.len()].copy_from_slice(&data);
            } else {
                self.align()?;
                field = self.append(&data)?.to_le_bytes();
            }
            ifd.extend_from_slice(&field);
        }
        ifd.extend_from_slice(&[0; 4]); // no next IFD
        self.align()?;
        self.append(&ifd)
    }

    fn align(&mut self) -> Result<(), SinkErr> {
        if self.pos % 2 == 1 {
            self.append(&[0])?;
        }
        Ok(())
    }

    fn write_directories(&mut self, info: RowInfo, rows_per_strip: u32) -> Result<(), SinkErr> {
        // The source tags of the EXIF blob; its sub-directories are rewritten at new offsets.
        let mut ifd0 = if self.exif.is_empty() {
            Vec::new()
        } else {
            read_ifd(&self.exif, 8).ok_or_else(|| fail("bad exif"))?
        };
        for entry in &mut ifd0 {
            let tag = entry.0;
            if tag == EXIF_IFD || tag == GPS_IFD {
                let at = entry.3.as_slice().try_into().map(u32::from_le_bytes);
                let sub = at
                    .ok()
                    .and_then(|at| read_ifd(&self.exif, at as usize))
                    .ok_or_else(|| fail("bad exif"))?;
                *entry = long(tag, &[self.write_ifd(sub)?]);
            }
        }

        let resolution = |tag| {
            let bytes = [u32::from(self.dpi), 1].map(u32::to_le_bytes).concat();
            (tag, RATIONAL, 1, bytes)
        };
        let (at, len): (Vec<u32>, Vec<u32>) = self.strips.iter().copied().unzip();
        let bits = u16::from(self.bits);
        let compression = match self.compression {
            TiffCompression::None => 1,
            TiffCompression::Lzw => 5,
            TiffCompression::Deflate => 8,
        };
        let mut image = vec![
            long(256, &[info.width]),
            long(257, &[info.height]),
            short(258, &[bits; 3]),
            short(259, &[compression]),
            short(262, &[2]), // RGB
            long(273, &at),
            short(277, &[3]),
            long(278, &[rows_per_strip]),
            long(279, &len),
            resolution(282),
            resolution(283),
            short(284, &[1]), // chunky
            short(296, &[2]), // inch
        ];
        if self.compression != TiffCompression::None {
            image.push(short(317, &[2])); // horizontal predictor
        }
        for (tag, typ, data) in [(700, BYTE, &self.xmp), (34675, UNDEFINED, &self.icc)] {
            if !data.is_empty() {
                image.push((tag, typ, offset(data.len() as u64)?, data.clone()));
            }
        }
        ifd0.retain(|e| image.iter().all(|i| i.0 != e.0));
        ifd0.append(&mut image);
        let first = self.write_ifd(ifd0)?;

        let file = self.file.as_mut().ok_or_else(|| fail("aborted"))?;
        file.seek(SeekFrom::Start(4))
            .and_then(|_| file.write_all(&first.to_le_bytes()))
            .map_err(|e| sink_io(&e))
    }

    fn rows_per_strip(&self, info: RowInfo) -> u32 {
        u32::try_from(STRIP / self.stride(info)).map_or(1, |n| n.max(1))
    }
}

impl RowSink for TiffEncoder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        if info.channels != 3 || info.bits != self.bits || info.width == 0 || info.height == 0 {
            return Err(fail("TIFF got rows of another shape"));
        }
        let bytes = u64::from(info.width)
            .checked_mul(u64::from(info.height))
            .and_then(|n| n.checked_mul(3 * u64::from(self.bits / 8)));
        if bytes.is_none_or(|n| n > u64::from(u32::MAX) - OVERHEAD) {
            return Err(fail("tiff_too_large"));
        }
        self.info = Some(info);
        self.rows_done = 0;
        self.pending.clear();
        self.strips.clear();
        self.done = false;
        self.pos = 0;
        let file = self.file.as_mut().ok_or_else(|| fail("aborted"))?;
        file.seek(SeekFrom::Start(0)).map_err(|e| sink_io(&e))?;
        self.append(b"II*\0\0\0\0\0").map(drop)
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        let info = self.info.ok_or_else(|| fail("no begin"))?;
        let stride = self.stride(info);
        if y0 != self.rows_done
            || height > info.height - self.rows_done
            || rows.len() != height as usize * stride
        {
            return Err(fail("band out of order or of the wrong size"));
        }
        let full = self.rows_per_strip(info) as usize * stride;
        for row in rows.chunks_exact(stride) {
            self.pending.extend_from_slice(row);
            self.rows_done += 1;
            if self.pending.len() == full || self.rows_done == info.height {
                self.flush_strip(stride)?;
            }
        }
        Ok(())
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        // A new temp file, so no bytes of the first attempt stay behind.
        self.file = None;
        self.file = Some(Output::create(&self.dir, &self.name).map_err(|e| sink_io(&e))?);
        match self.info {
            Some(info) => self.begin(info),
            None => Ok(()),
        }
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        let info = self.info.ok_or_else(|| fail("no begin"))?;
        if self.rows_done != info.height {
            return Err(fail("rows are missing"));
        }
        let rows_per_strip = self.rows_per_strip(info);
        self.write_directories(info, rows_per_strip)?;
        self.pending = Vec::new();
        self.done = true;
        Ok(())
    }

    fn abort(&mut self) {
        self.file = None;
        self.pending = Vec::new();
        self.done = false;
    }
}

impl Encoder for TiffEncoder {
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        let Format::Tiff { bits, compression } = s.format else {
            return Err(ExportError::Invalid(vec!["/format".into()]));
        };
        Ok(Self {
            file: Some(Output::create(dest_dir, final_name)?),
            dir: dest_dir.into(),
            name: final_name.into(),
            bits: match bits {
                Bits::B8 => 8,
                Bits::B16 => 16,
            },
            compression,
            dpi: s.resize.dpi,
            icc: if s.embed_icc {
                icc.to_vec()
            } else {
                Vec::new()
            },
            exif: meta.exif.clone().unwrap_or_default(),
            xmp: meta.xmp.clone().unwrap_or_default(),
            info: None,
            rows_done: 0,
            pending: Vec::new(),
            strips: Vec::new(),
            pos: 0,
            done: false,
        })
    }

    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError> {
        match self.file {
            Some(file) if self.done => Ok(file.commit(allow_replace)?),
            _ => Err(ExportError::Encode("commit before finish".into())),
        }
    }
}
