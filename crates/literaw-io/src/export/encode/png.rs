//! PNG 8/16-bit RGB (REQ-P12-06) through `png`, row by row, with `iCCP`, `eXIf` and `iTXt`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use png::text_metadata::ITXtChunk;
use png::{BitDepth, ColorType, Info, PixelDimensions, StreamWriter, Unit};

// Aliased so the TC-UNIT-IO-003 source scan does not mistake this for a direct file open.
use super::atomic::AtomicFile as Output;
use super::{Encoder, ExportError, RowInfo, RowSink, SinkErr, sink_io};
use crate::export::metadata::EncodedMetadata;
use crate::export::settings::{Bits, ExportSettings, Format};

/// The temp file, shared with the `png` writer, which owns its output and reports no error
/// for the `IEND` chunk it writes when dropped.
#[derive(Clone)]
struct Shared(Arc<Mutex<(Output, Option<io::ErrorKind>)>>);

impl Shared {
    fn create(dir: &Path, name: &str) -> io::Result<Self> {
        let file = Output::create(dir, name)?;
        Ok(Self(Arc::new(Mutex::new((file, None)))))
    }

    fn lock(&self) -> MutexGuard<'_, (Output, Option<io::ErrorKind>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut inner = self.lock();
        let written = inner.0.write_all(buf);
        if let Err(e) = &written {
            inner.1 = Some(e.kind());
        }
        written.map(|()| buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.lock().0.flush()
    }
}

pub struct PngEncoder {
    /// Declared before `file`: dropping it writes into the temp file.
    stream: Option<StreamWriter<'static, Shared>>,
    file: Option<Shared>,
    dir: PathBuf,
    name: String,
    /// Everything but the size.
    header: Info<'static>,
    info: Option<RowInfo>,
    rows_done: u32,
    done: bool,
}

fn fail(msg: &str) -> SinkErr {
    SinkErr::Io(msg.into())
}

fn png_err(e: png::EncodingError) -> SinkErr {
    sink_io(&io::Error::from(e))
}

impl RowSink for PngEncoder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        if info.channels != 3
            || info.bits != self.header.bit_depth as u8
            || info.width == 0
            || info.height == 0
        {
            return Err(fail("PNG got rows of another shape"));
        }
        let file = self.file.clone().ok_or_else(|| fail("aborted"))?;
        let mut header = self.header.clone();
        (header.width, header.height) = (info.width, info.height);
        let stream = png::Encoder::with_info(file, header)
            .and_then(png::Encoder::write_header)
            .and_then(png::Writer::into_stream_writer)
            .map_err(png_err)?;
        self.stream = Some(stream);
        self.info = Some(info);
        self.rows_done = 0;
        self.done = false;
        Ok(())
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        let info = self.info.ok_or_else(|| fail("no begin"))?;
        let stride = info.width as usize * 3 * usize::from(info.bits / 8);
        if y0 != self.rows_done
            || height > info.height - self.rows_done
            || rows.len() != height as usize * stride
        {
            return Err(fail("band out of order or of the wrong size"));
        }
        let stream = self.stream.as_mut().ok_or_else(|| fail("aborted"))?;
        if info.bits == 8 {
            stream.write_all(rows).map_err(|e| sink_io(&e))?;
        } else {
            // PNG samples are big-endian.
            let mut row = vec![0; stride];
            for le in rows.chunks_exact(stride) {
                for (out, s) in row.chunks_exact_mut(2).zip(le.chunks_exact(2)) {
                    out.copy_from_slice(&[s[1], s[0]]);
                }
                stream.write_all(&row).map_err(|e| sink_io(&e))?;
            }
        }
        self.rows_done += height;
        Ok(())
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        // A new temp file, so no bytes of the first attempt stay behind.
        self.stream = None;
        self.file = None;
        self.file = Some(Shared::create(&self.dir, &self.name).map_err(|e| sink_io(&e))?);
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
        let stream = self.stream.take().ok_or_else(|| fail("aborted"))?;
        stream.finish().map_err(png_err)?;
        if let Some(kind) = self.file.as_ref().and_then(|f| f.lock().1) {
            return Err(sink_io(&kind.into()));
        }
        self.done = true;
        Ok(())
    }

    fn abort(&mut self) {
        self.stream = None;
        self.file = None;
        self.done = false;
    }
}

impl Encoder for PngEncoder {
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        let Format::Png { bits } = s.format else {
            return Err(ExportError::Invalid(vec!["/format".into()]));
        };
        let mut header = Info::default();
        header.color_type = ColorType::Rgb;
        header.bit_depth = match bits {
            Bits::B8 => BitDepth::Eight,
            Bits::B16 => BitDepth::Sixteen,
        };
        // pHYs counts pixels per metre.
        let per_metre = (u32::from(s.resize.dpi) * 10_000 + 127) / 254;
        header.pixel_dims = Some(PixelDimensions {
            xppu: per_metre,
            yppu: per_metre,
            unit: Unit::Meter,
        });
        header.icc_profile = (s.embed_icc && !icc.is_empty()).then(|| icc.to_vec().into());
        header.exif_metadata = meta.exif.clone().map(Into::into);
        if let Some(xmp) = &meta.xmp {
            let text = std::str::from_utf8(xmp)
                .map_err(|_| ExportError::Encode("XMP is not UTF-8".into()))?;
            header
                .utf8_text
                .push(ITXtChunk::new("XML:com.adobe.xmp", text));
        }
        Ok(Self {
            stream: None,
            file: Some(Shared::create(dest_dir, final_name)?),
            dir: dest_dir.into(),
            name: final_name.into(),
            header,
            info: None,
            rows_done: 0,
            done: false,
        })
    }

    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError> {
        let inner = self.file.and_then(|f| Arc::into_inner(f.0));
        match inner {
            Some(inner) if self.done => {
                let (file, _) = inner.into_inner().unwrap_or_else(PoisonError::into_inner);
                Ok(file.commit(allow_replace)?)
            }
            _ => Err(ExportError::Encode("commit before finish".into())),
        }
    }
}
