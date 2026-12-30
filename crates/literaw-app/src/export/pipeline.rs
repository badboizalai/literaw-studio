//! Bounded decode, sequential rendering and encoder finalization (SPEC-P12 plan §2.2).
//!
//! The render caller supplies edited tiles to P11. Its row bands can go straight into a
//! `DeferredEncoder`, whose compression/commit may continue while the next image renders.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::thread::{self, ScopedJoinHandle};
use std::time::{Instant, UNIX_EPOCH};

use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_io::export::encode::atomic::sweep_temp;
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::encode::{Encoder, ExportError, RowInfo, RowSink, SinkErr};
use literaw_io::export::metadata::{EncodedMetadata, MetadataWriter};
use literaw_io::export::{
    ColorSpace, Destination, ExportSettings, Format, NameContext, NameGenerator, Resolution,
    output_size,
};
use tokio_util::sync::CancellationToken;

use super::job::{DecodedExport, ExportImage, ExportJobSummary, ExportRenderer, FailedItem};
use crate::ipc::{
    error::{ErrorCode, IpcError},
    jobs::JobHandle,
};

const MIN_RAM_FOR_TWO_ENCODERS: u64 = 3_000_000_000;

/// The last phase of an encode. Dropping it drops the encoder and its temporary file.
pub struct PendingOutput(Box<dyn FnOnce() -> Result<(), ErrorCode> + Send>);

impl PendingOutput {
    /// Wraps a finalization closure (used by [`DeferredEncoder`] and concurrency tests).
    #[must_use]
    pub fn from_fn(f: impl FnOnce() -> Result<(), ErrorCode> + Send + 'static) -> Self {
        Self(Box::new(f))
    }
}

/// Real encoder dispatch across the supported 1.0 formats.
pub enum ExportEncoder {
    Jpeg(JpegEncoder),
    Tiff(TiffEncoder),
    Png(Box<PngEncoder>),
}

impl Encoder for ExportEncoder {
    fn new_temp(
        dest_dir: &Path,
        final_name: &str,
        s: &ExportSettings,
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        match s.format {
            Format::Jpeg { .. } => {
                JpegEncoder::new_temp(dest_dir, final_name, s, icc, meta).map(Self::Jpeg)
            }
            Format::Tiff { .. } => {
                TiffEncoder::new_temp(dest_dir, final_name, s, icc, meta).map(Self::Tiff)
            }
            Format::Png { .. } => PngEncoder::new_temp(dest_dir, final_name, s, icc, meta)
                .map(|enc| Self::Png(Box::new(enc))),
            Format::Avif { .. } => Err(ExportError::Invalid(vec!["/format/kind".into()])),
        }
    }

    fn commit(self, allow_replace: bool) -> Result<PathBuf, ExportError> {
        match self {
            Self::Jpeg(e) => e.commit(allow_replace),
            Self::Tiff(e) => e.commit(allow_replace),
            Self::Png(e) => e.commit(allow_replace),
        }
    }
}

impl RowSink for ExportEncoder {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        match self {
            Self::Jpeg(e) => e.begin(info),
            Self::Tiff(e) => e.begin(info),
            Self::Png(e) => e.begin(info),
        }
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        match self {
            Self::Jpeg(e) => e.push_band(y0, height, rows),
            Self::Tiff(e) => e.push_band(y0, height, rows),
            Self::Png(e) => e.push_band(y0, height, rows),
        }
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        match self {
            Self::Jpeg(e) => e.restart(),
            Self::Tiff(e) => e.restart(),
            Self::Png(e) => e.restart(),
        }
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        match self {
            Self::Jpeg(e) => e.finish(),
            Self::Tiff(e) => e.finish(),
            Self::Png(e) => e.finish(),
        }
    }

    fn abort(&mut self) {
        match self {
            Self::Jpeg(e) => e.abort(),
            Self::Tiff(e) => e.abort(),
            Self::Png(e) => e.abort(),
        }
    }
}

/// Passes rows to a real encoder and defers its final compression and atomic file commit.
pub struct DeferredEncoder<E> {
    encoder: E,
    cancel: CancellationToken,
}

impl<E: Encoder + 'static> DeferredEncoder<E> {
    #[must_use]
    pub fn new(encoder: E, cancel: CancellationToken) -> Self {
        Self { encoder, cancel }
    }

    /// Takes ownership of the encoder once the row producer has finished.
    #[must_use]
    pub fn pending(mut self) -> PendingOutput {
        PendingOutput::from_fn(move || {
            if self.cancel.is_cancelled() {
                return Err(ErrorCode::Cancelled);
            }
            self.encoder.finish().map_err(|err| match err {
                SinkErr::Disk => ErrorCode::ExportDisk,
                SinkErr::Permission => ErrorCode::Permission,
                SinkErr::Io(_) => ErrorCode::Unknown,
            })?;
            if self.cancel.is_cancelled() {
                return Err(ErrorCode::Cancelled);
            }
            self.encoder
                .commit(false)
                .map_err(|err| map_export_err(&err))?;
            Ok(())
        })
    }
}

impl<E: Encoder> DeferredEncoder<E> {
    fn check_cancel(&self) -> Result<(), SinkErr> {
        if self.cancel.is_cancelled() {
            return Err(SinkErr::Io("cancelled".into()));
        }
        Ok(())
    }
}

impl<E: Encoder> RowSink for DeferredEncoder<E> {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        self.check_cancel()?;
        self.encoder.begin(info)
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.check_cancel()?;
        self.encoder.push_band(y0, height, rows)
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        self.check_cancel()?;
        self.encoder.restart()
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        self.check_cancel()
    }

    fn abort(&mut self) {
        self.encoder.abort();
    }
}

pub(super) fn run_with_settings(
    job: JobHandle,
    images: Vec<ExportImage>,
    total: u32,
    settings: ExportSettings,
    ram_available: u64,
    renderer: Arc<dyn ExportRenderer>,
) {
    let icc = if settings.embed_icc {
        let Ok(bytes) = icc_bytes_for(target_kind(settings.color_space)) else {
            job.fail(IpcError::new(ErrorCode::Unknown));
            return;
        };
        bytes
    } else {
        Vec::new()
    };
    let ext = extension(&settings.format);
    let decode_renderer = Arc::clone(&renderer);
    let mut names = NameGenerator::new(|_| 0);
    let mut swept: HashSet<PathBuf> = HashSet::new();
    let mut seq: u32 = 0;

    run(
        job,
        images,
        total,
        ram_available,
        move |image, cancel| {
            if let Some(code) = image.snapshot_error() {
                return Err(code);
            }
            decode_renderer.decode(image, cancel)
        },
        move |image, mut decoded, cancel| {
            seq = seq.saturating_add(1);
            let dest_dir = destination_dir(&settings.destination, image.path())?;
            fs::create_dir_all(&dest_dir).map_err(|err| map_io_err(&err))?;
            if swept.insert(dest_dir.clone()) {
                let _ = sweep_temp(&dest_dir);
            }

            let ctx = build_name_context(image, &decoded, &settings, seq);
            let stem = names
                .render(&settings.filename_template, &ctx, &dest_dir, ext)
                .map_err(|_| ErrorCode::InvalidArg)?;
            let final_name = match names
                .resolve(&dest_dir, &stem, ext, settings.overwrite)
                .map_err(|_| ErrorCode::InvalidArg)?
            {
                Resolution::Use(name) => name,
                Resolution::Skip => return Ok(None),
                // Conflict prompt pause belongs to T-P12-12; never overwrite silently.
                Resolution::Ask { .. } => return Err(ErrorCode::InvalidState),
            };

            let out_size = output_size(decoded.src_size.0, decoded.src_size.1, &settings.resize);
            if decoded.meta.xmp.rating.is_none() && image.rating() > 0 {
                decoded.meta.xmp.rating = Some(image.rating());
            }
            if decoded.meta.xmp.label.is_none() {
                decoded.meta.xmp.label = image.label().map(str::to_owned);
            }
            let meta = MetadataWriter::build(
                &decoded.meta,
                out_size.0,
                out_size.1,
                settings.resize.dpi,
                settings.color_space,
                settings.metadata.policy,
                env!("CARGO_PKG_VERSION"),
            );
            let encoder = ExportEncoder::new_temp(&dest_dir, &final_name, &settings, &icc, &meta)
                .map_err(|err| map_export_err(&err))?;
            let mut deferred = DeferredEncoder::new(encoder, cancel.clone());
            if let Err(code) =
                renderer.render(image, decoded, out_size, &settings, &mut deferred, cancel)
            {
                deferred.abort();
                return Err(code);
            }
            Ok(Some(deferred.pending()))
        },
    );
}

pub(super) fn run<D: Send>(
    mut job: JobHandle,
    images: Vec<ExportImage>,
    total: u32,
    ram_available: u64,
    mut decode: impl FnMut(&ExportImage, &CancellationToken) -> Result<D, ErrorCode> + Send,
    mut render: impl FnMut(
        &ExportImage,
        D,
        &CancellationToken,
    ) -> Result<Option<PendingOutput>, ErrorCode>,
) {
    let start = Instant::now();
    let cancel = job.token().clone();
    let mut summary = ExportJobSummary::default();
    let overlap = ram_available >= MIN_RAM_FOR_TWO_ENCODERS;

    thread::scope(|scope| {
        // A rendezvous lets decode hold one image while render holds the previous one.
        let (send, recv) = sync_channel(0);
        let decode_cancel = cancel.clone();
        scope.spawn(move || {
            for image in images {
                if decode_cancel.is_cancelled() {
                    break;
                }
                let decoded = decode(&image, &decode_cancel);
                if send.send((image, decoded)).is_err() {
                    break;
                }
            }
        });

        let mut previous: Option<(_, ScopedJoinHandle<'_, _>)> = None;
        for (image, decoded) in &recv {
            if cancel.is_cancelled() {
                break;
            }
            let image_id = image.image_id().to_owned();
            let done = summary.completed();
            let eta_s = start
                .elapsed()
                .checked_div(done)
                .and_then(|per_image| per_image.checked_mul(total - done))
                .map(|eta| eta.as_secs_f32());
            job.progress_detail(done, total, eta_s, Some(image_id.clone()));
            let rendered = decoded.and_then(|data| render(&image, data, &cancel));

            // Render is sequential, with at most its own encoder and the previous finalizer.
            if let Some((id, worker)) = previous.take() {
                summary.record(id, worker.join().unwrap_or(Err(ErrorCode::Unknown)));
            }
            if cancel.is_cancelled() {
                break;
            }
            match rendered {
                Ok(Some(output)) if overlap => {
                    previous = Some((image_id, scope.spawn(move || (output.0)())));
                }
                Ok(Some(output)) => summary.record(image_id, (output.0)()),
                Ok(None) => summary.skipped.push(image_id),
                Err(code) => summary.record(image_id, Err(code)),
            }
        }
        drop(recv);
        if let Some((id, worker)) = previous {
            summary.record(id, worker.join().unwrap_or(Err(ErrorCode::Unknown)));
        }
    });

    if cancel.is_cancelled() {
        job.cancelled();
    } else {
        summary.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        match serde_json::to_value(summary) {
            Ok(summary) => job.done(summary),
            Err(_) => job.fail(IpcError::new(ErrorCode::Unknown)),
        }
    }
}

fn destination_dir(dest: &Destination, source: Option<&Path>) -> Result<PathBuf, ErrorCode> {
    match dest {
        Destination::Folder { path } => Ok(PathBuf::from(path)),
        Destination::SameAsSource => source
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .ok_or(ErrorCode::NotFound),
        Destination::Subfolder { name } => source
            .and_then(Path::parent)
            .map(|dir| dir.join(name))
            .ok_or(ErrorCode::NotFound),
    }
}

fn build_name_context(
    image: &ExportImage,
    decoded: &DecodedExport,
    settings: &ExportSettings,
    seq: u32,
) -> NameContext {
    let original_stem = image.path().and_then(Path::file_stem).map_or_else(
        || image.image_id().to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let mtime_ms = image
        .path()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or_default();
    let exif_text = |tag: &str| {
        decoded
            .meta
            .exif
            .iter()
            .find(|f| f.tag.to_string() == tag)
            .map(|f| f.display_value().to_string().trim_matches('"').to_owned())
    };
    NameContext {
        original_stem,
        capture_time_ms: exif_text("DateTimeOriginal").and_then(|t| wall_clock_ms(&t)),
        mtime_ms,
        seq,
        camera: exif_text("Model"),
        preset: settings.preset_id.clone(),
        rating: image.rating(),
    }
}

fn wall_clock_ms(text: &str) -> Option<i64> {
    let mut parts = text
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<i64>().ok());
    let mut next = || parts.next().flatten();
    let (y, m, d) = (next()?, next()?, next()?);
    let (hour, min, sec) = (next()?, next()?, next()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some((((days * 24 + hour) * 60 + min) * 60 + sec) * 1000)
}

fn map_export_err(err: &ExportError) -> ErrorCode {
    match err {
        ExportError::Invalid(_) => ErrorCode::InvalidArg,
        ExportError::Disk => ErrorCode::ExportDisk,
        ExportError::Permission => ErrorCode::Permission,
        ExportError::Cancelled => ErrorCode::Cancelled,
        ExportError::Encode(_) | ExportError::Render => ErrorCode::Unknown,
    }
}

fn map_io_err(err: &std::io::Error) -> ErrorCode {
    match err.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::ExportDisk,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ErrorCode::Permission,
        _ => ErrorCode::Unknown,
    }
}

fn target_kind(space: ColorSpace) -> TargetKind {
    match space {
        ColorSpace::Srgb => TargetKind::Srgb,
        ColorSpace::DisplayP3 => TargetKind::DisplayP3,
        ColorSpace::AdobeRgb => TargetKind::AdobeRgbCompatible,
        ColorSpace::Rec2020 => TargetKind::Rec2020,
    }
}

fn extension(format: &Format) -> &'static str {
    match format {
        Format::Jpeg { .. } => "jpg",
        Format::Tiff { .. } => "tif",
        Format::Png { .. } => "png",
        Format::Avif { .. } => "avif",
    }
}

impl ExportJobSummary {
    fn completed(&self) -> u32 {
        self.ok + u32::try_from(self.skipped.len() + self.failed.len()).unwrap_or_default()
    }

    fn record(&mut self, image_id: String, result: Result<(), ErrorCode>) {
        match result {
            Ok(()) => self.ok += 1,
            Err(code) => self.failed.push(FailedItem { image_id, code }),
        }
    }
}
