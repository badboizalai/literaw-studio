//! Bounded decode, sequential rendering and encoder finalization (SPEC-P12 plan §2.2).
//!
//! The render caller supplies edited tiles to P11. Its row bands can go straight into a
//! `DeferredEncoder`, whose compression/commit may continue while the next image renders.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::mem;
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
    ColorSpace, Destination, ExportSettings, Format, NameContext, NameGenerator, Overwrite,
    Resolution, Violation, output_size,
};
use tokio_util::sync::CancellationToken;

use super::job::{
    DecodedExport, ExportImage, ExportJobSummary, ExportPause, ExportRenderer, FailedItem,
};
use super::pause::{ConflictChoice, ExportWatch, Gate, ImageEnd, pause_reason};
use crate::ipc::{
    error::{ErrorCode, IpcError},
    jobs::{JobPauseReason, JobState},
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
    allow_replace: bool,
    write_error: Option<ErrorCode>,
}

impl<E: Encoder + 'static> DeferredEncoder<E> {
    #[must_use]
    pub fn new(encoder: E, cancel: CancellationToken) -> Self {
        Self {
            encoder,
            cancel,
            allow_replace: false,
            write_error: None,
        }
    }

    /// Lets the commit replace an existing file; only after the user chose to overwrite it.
    #[must_use]
    pub fn allow_replace(mut self, allow: bool) -> Self {
        self.allow_replace = allow;
        self
    }

    /// Why the last rejected write failed. Renderers do not have to pass the cause on.
    #[must_use]
    pub fn write_error(&self) -> Option<ErrorCode> {
        self.write_error
    }

    /// Takes ownership of the encoder once the row producer has finished.
    #[must_use]
    pub fn pending(mut self) -> PendingOutput {
        PendingOutput::from_fn(move || {
            if self.cancel.is_cancelled() {
                return Err(ErrorCode::Cancelled);
            }
            self.encoder.finish().map_err(|err| sink_code(&err))?;
            if self.cancel.is_cancelled() {
                return Err(ErrorCode::Cancelled);
            }
            self.encoder
                .commit(self.allow_replace)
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

    fn note(&mut self, result: Result<(), SinkErr>) -> Result<(), SinkErr> {
        if let Err(err) = &result {
            self.write_error = Some(sink_code(err));
        }
        result
    }
}

impl<E: Encoder> RowSink for DeferredEncoder<E> {
    fn begin(&mut self, info: RowInfo) -> Result<(), SinkErr> {
        self.check_cancel()?;
        let result = self.encoder.begin(info);
        self.note(result)
    }

    fn push_band(&mut self, y0: u32, height: u32, rows: &[u8]) -> Result<(), SinkErr> {
        self.check_cancel()?;
        let result = self.encoder.push_band(y0, height, rows);
        self.note(result)
    }

    fn restart(&mut self) -> Result<(), SinkErr> {
        self.check_cancel()?;
        let result = self.encoder.restart();
        self.note(result)
    }

    fn finish(&mut self) -> Result<(), SinkErr> {
        self.check_cancel()
    }

    fn abort(&mut self) {
        self.encoder.abort();
    }
}

/// What an image was given on its first try and keeps when it is exported again.
struct Slot {
    seq: u32,
    target: Option<Target>,
}

#[derive(Clone)]
struct Target {
    dir: PathBuf,
    name: String,
    /// The user chose to replace the file of this name.
    replace: bool,
}

/// Chooses the output file of every image of a job.
struct Targets {
    names: NameGenerator,
    /// By position in the selection.
    slots: HashMap<usize, Slot>,
    conflict_for_all: Option<ConflictChoice>,
    sources: Vec<PathBuf>,
}

impl Targets {
    fn new(images: &mut [ExportImage]) -> Self {
        for (position, image) in images.iter_mut().enumerate() {
            image.position = position;
        }
        Self {
            names: NameGenerator::new(|_| 0),
            slots: HashMap::new(),
            conflict_for_all: None,
            sources: images
                .iter()
                .filter_map(|image| image.path().map(Path::to_path_buf))
                .collect(),
        }
    }

    /// `None` if the image is skipped. Returns `RenderError::Conflict` when the caller must ask.
    fn pick(
        &mut self,
        image: &ExportImage,
        decoded: &DecodedExport,
        settings: &ExportSettings,
        dir: PathBuf,
        answer: Option<&ConflictAnswer>,
    ) -> Result<Option<Target>, RenderError> {
        let next_seq = image
            .seq
            .unwrap_or_else(|| u32::try_from(self.slots.len() + 1).unwrap_or(u32::MAX));
        let slot = self.slots.entry(image.position).or_insert(Slot {
            seq: next_seq,
            target: None,
        });
        if let Some(kept) = slot.target.as_ref().filter(|t| t.dir == dir) {
            return Ok(Some(kept.clone()));
        }
        let ext = extension(&settings.format);
        let ctx = build_name_context(image, decoded, settings, slot.seq);
        let stem = self
            .names
            .render(&settings.filename_template, &ctx, &dir, ext)
            .map_err(|v| name_code(&v))?;
        let mut resolved = self
            .names
            .resolve(&dir, &stem, ext, settings.overwrite)
            .map_err(|v| name_code(&v))?;
        let mut replaces = None;
        if let Resolution::Ask { candidate } = resolved {
            let choice = if let Some(choice) = self.conflict_for_all {
                choice
            } else {
                let Some(answer) = answer.filter(|answer| {
                    image.position == answer.position && candidate == answer.candidate
                }) else {
                    return Err(RenderError::Conflict(candidate));
                };
                self.conflict_for_all = answer.all.then_some(answer.choice);
                answer.choice
            };
            resolved = match choice {
                ConflictChoice::Skip => Ok(Resolution::Skip),
                // REQ-P12-04: a photo being exported is never replaced.
                ConflictChoice::Overwrite if !is_source(&self.sources, &dir.join(&candidate)) => {
                    replaces = Some(candidate);
                    self.names.overwrite(&dir, &stem, ext)
                }
                ConflictChoice::Overwrite | ConflictChoice::Rename => {
                    self.names.resolve(&dir, &stem, ext, Overwrite::Rename)
                }
            }
            .map_err(|v| name_code(&v))?;
        }
        let target = match resolved {
            Resolution::Use(name) => Target {
                replace: replaces.as_ref() == Some(&name),
                dir,
                name,
            },
            Resolution::Skip => return Ok(None),
            Resolution::Ask { .. } => return Err(ErrorCode::InvalidState.into()),
        };
        slot.target = Some(target.clone());
        Ok(Some(target))
    }
}

pub(super) fn run_with_settings(
    gate: Gate,
    mut images: Vec<ExportImage>,
    total: u32,
    settings: ExportSettings,
    ram_available: u64,
    renderer: Arc<dyn ExportRenderer>,
    pause: &ExportPause,
) {
    let icc = if settings.embed_icc {
        let Ok(bytes) = icc_bytes_for(target_kind(settings.color_space)) else {
            if let Some(watch) = &gate.watch {
                watch.ending(JobState::Failed);
            }
            gate.job.fail(IpcError::new(ErrorCode::Unknown));
            return;
        };
        bytes
    } else {
        Vec::new()
    };
    let decode_renderer = Arc::clone(&renderer);
    let mut targets = Targets::new(&mut images);
    let mut swept: HashSet<PathBuf> = HashSet::new();

    run(
        gate,
        &images,
        total,
        ram_available,
        pause,
        move |image, cancel| {
            if let Some(code) = image.snapshot_error() {
                return Err(code);
            }
            decode_renderer.decode(image, cancel)
        },
        move |image, mut decoded, cancel, folder, answer| {
            let dest_dir = match folder {
                Some(folder) => folder.to_path_buf(),
                None => destination_dir(&settings.destination, image.path())?,
            };
            fs::create_dir_all(&dest_dir).map_err(|err| map_io_err(&err))?;
            if swept.insert(dest_dir.clone()) {
                let _ = sweep_temp(&dest_dir);
            }

            let Some(target) = targets.pick(image, &decoded, &settings, dest_dir, answer)? else {
                return Ok(None);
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
            let encoder =
                ExportEncoder::new_temp(&target.dir, &target.name, &settings, &icc, &meta)
                    .map_err(|err| map_export_err(&err))?;
            let mut deferred =
                DeferredEncoder::new(encoder, cancel.clone()).allow_replace(target.replace);
            if let Err(code) =
                renderer.render(image, decoded, out_size, &settings, &mut deferred, cancel)
            {
                let code = deferred.write_error().unwrap_or(code);
                deferred.abort();
                return Err(code.into());
            }
            Ok(Some(deferred.pending()))
        },
    );
}

pub(super) struct ConflictAnswer {
    position: usize,
    candidate: String,
    choice: ConflictChoice,
    all: bool,
}

pub(super) enum RenderError {
    Code(ErrorCode),
    Conflict(String),
}

impl From<ErrorCode> for RenderError {
    fn from(code: ErrorCode) -> Self {
        Self::Code(code)
    }
}

enum Stop {
    Write(usize, JobPauseReason),
    Conflict(usize, String),
}

/// Runs a fresh decode/render/encode attempt after draining every paused attempt.
pub(super) fn run<D: Send>(
    mut gate: Gate,
    images: &[ExportImage],
    total: u32,
    ram_available: u64,
    pause: &ExportPause,
    mut decode: impl FnMut(&ExportImage, &CancellationToken) -> Result<D, ErrorCode> + Send,
    mut render: impl FnMut(
        &ExportImage,
        D,
        &CancellationToken,
        Option<&Path>,
        Option<&ConflictAnswer>,
    ) -> Result<Option<PendingOutput>, RenderError>,
) {
    let start = Instant::now();
    let cancel = gate.job.token().clone();
    let mut summary = mem::take(&mut gate.before);
    let before = summary.completed();
    let watch = gate.watch.clone();
    let overlap = ram_available >= MIN_RAM_FOR_TWO_ENCODERS;
    let mut pending: VecDeque<_> = (0..images.len()).collect();
    let mut answer = None;

    while !pending.is_empty() && !cancel.is_cancelled() {
        let attempt = pause.attempt(&cancel);
        let render_next =
            |image: &ExportImage, decoded: Result<D, ErrorCode>, summary: &ExportJobSummary| {
                let done = summary.completed();
                let eta_s = start
                    .elapsed()
                    .saturating_sub(gate.waited)
                    .checked_div(done - before)
                    .and_then(|per_image| per_image.checked_mul(total - done))
                    .map(|eta| eta.as_secs_f32());
                gate.job
                    .progress_detail(done, total, eta_s, Some(image.image_id().to_owned()));
                decoded.map_err(RenderError::from).and_then(|data| {
                    render(
                        image,
                        data,
                        &attempt,
                        gate.folder.as_deref(),
                        answer.as_ref(),
                    )
                })
            };
        let (received, retry, stop) = run_attempt(
            images,
            &pending,
            &attempt,
            overlap,
            &mut decode,
            render_next,
            &mut summary,
            watch.as_deref(),
        );
        pending.drain(..received);
        for position in retry.into_iter().rev() {
            pending.push_front(position);
        }
        if cancel.is_cancelled() {
            break;
        }
        let result = match stop {
            Some(Stop::Write(position, reason)) => {
                answer = None;
                gate.ask_error(images[position].image_id().to_owned(), reason)
            }
            Some(Stop::Conflict(position, candidate)) => gate
                .ask_conflict(images[position].image_id(), candidate.clone())
                .map(|(choice, all)| {
                    answer = Some(ConflictAnswer {
                        position,
                        candidate,
                        choice,
                        all,
                    });
                }),
            None => Ok(()),
        };
        if result.is_err() {
            cancel.cancel();
        }
        if pause.requested() && !pending.is_empty() && !cancel.is_cancelled() {
            let paused_at = Instant::now();
            if gate.job.pause(JobPauseReason::User).is_err() {
                cancel.cancel();
                break;
            }
            pause.wait_for_resume(&cancel);
            gate.waited += paused_at.elapsed();
            if !cancel.is_cancelled() && gate.job.resume().is_err() {
                cancel.cancel();
            }
        }
    }

    if let Some(watch) = &watch {
        watch.ending(if cancel.is_cancelled() {
            JobState::Cancelled
        } else {
            JobState::Done
        });
    }
    if cancel.is_cancelled() {
        gate.job.cancelled();
    } else {
        summary.elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        match serde_json::to_value(summary) {
            Ok(summary) => gate.job.done(summary),
            Err(_) => gate.job.fail(IpcError::new(ErrorCode::Unknown)),
        }
    }
}

#[allow(clippy::too_many_arguments)] // The two stages plus what `run` keeps between attempts.
fn run_attempt<D: Send>(
    images: &[ExportImage],
    pending: &VecDeque<usize>,
    cancel: &CancellationToken,
    overlap: bool,
    decode: &mut (impl FnMut(&ExportImage, &CancellationToken) -> Result<D, ErrorCode> + Send),
    mut render: impl FnMut(
        &ExportImage,
        Result<D, ErrorCode>,
        &ExportJobSummary,
    ) -> Result<Option<PendingOutput>, RenderError>,
    summary: &mut ExportJobSummary,
    watch: Option<&dyn ExportWatch>,
) -> (usize, Vec<usize>, Option<Stop>) {
    thread::scope(|scope| {
        // A rendezvous lets decode hold one image while render holds the previous one.
        let (send, recv) = sync_channel(0);
        scope.spawn(move || {
            for &position in pending {
                if cancel.is_cancelled() {
                    break;
                }
                let decoded = decode(&images[position], cancel);
                if send.send((position, decoded)).is_err() {
                    break;
                }
            }
        });

        let mut previous: Option<(usize, ScopedJoinHandle<'_, _>)> = None;
        let mut received = 0;
        let mut retry = Vec::new();
        let mut stop = None;
        loop {
            let current = if cancel.is_cancelled() {
                None
            } else {
                recv.recv().ok()
            };
            let current = current.map(|(position, decoded)| {
                received += 1;
                let readable = decoded.is_ok();
                let rendered = if cancel.is_cancelled() {
                    Err(ErrorCode::Cancelled.into())
                } else {
                    render(&images[position], decoded, summary)
                };
                (position, readable, rendered)
            });

            // A previous encoder may have committed while the current image was rendering.
            if let Some((position, worker)) = previous.take() {
                match worker.join().unwrap_or(Err(ErrorCode::Unknown)) {
                    Err(ErrorCode::Cancelled) if cancel.is_cancelled() => retry.push(position),
                    result => {
                        stop = summary
                            .settle(&images[position], true, result, watch)
                            .map(|reason| Stop::Write(position, reason));
                    }
                }
                if stop.is_some() {
                    retry.push(position);
                }
            }
            let Some((position, readable, rendered)) = current else {
                break;
            };
            if cancel.is_cancelled() || stop.is_some() {
                retry.push(position);
                break;
            }

            let image = &images[position];
            stop = match rendered {
                Ok(Some(output)) if overlap => {
                    previous = Some((
                        position,
                        scope.spawn(move || {
                            let result = finalize(output, image, watch);
                            if result
                                .as_ref()
                                .is_err_and(|&code| pause_reason(code).is_some())
                            {
                                cancel.cancel();
                            }
                            result
                        }),
                    ));
                    None
                }
                Ok(None) => {
                    summary.skip(image, watch);
                    None
                }
                Ok(Some(output)) => match finalize(output, image, watch) {
                    Err(ErrorCode::Cancelled) if cancel.is_cancelled() => {
                        retry.push(position);
                        break;
                    }
                    result => summary
                        .settle(image, true, result, watch)
                        .map(|reason| Stop::Write(position, reason)),
                },
                Err(RenderError::Code(code)) => summary
                    .settle(image, readable, Err(code), watch)
                    .map(|reason| Stop::Write(position, reason)),
                Err(RenderError::Conflict(candidate)) => Some(Stop::Conflict(position, candidate)),
            };
            if stop.is_some() {
                retry.push(position);
                break;
            }
        }
        cancel.cancel(); // Interrupt a decode that has not reached the channel yet.
        drop(recv); // Release a decode that is waiting to hand off a prefetched image.
        (received, retry, stop)
    })
}

/// Finishes the file and reports it before anything else can delay that.
fn finalize(
    output: PendingOutput,
    image: &ExportImage,
    watch: Option<&dyn ExportWatch>,
) -> Result<(), ErrorCode> {
    tracing::debug_span!("export.finalize").in_scope(output.0)?;
    if let Some(watch) = watch {
        watch.image(image, ImageEnd::Done);
    }
    Ok(())
}

pub(crate) fn destination_dir(
    dest: &Destination,
    source: Option<&Path>,
) -> Result<PathBuf, ErrorCode> {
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

fn sink_code(err: &SinkErr) -> ErrorCode {
    match err {
        SinkErr::Disk => ErrorCode::ExportDisk,
        SinkErr::Permission => ErrorCode::Permission,
        SinkErr::Io(_) => ErrorCode::Unknown,
    }
}

fn name_code(violation: &Violation) -> ErrorCode {
    if violation.reason == "unreadable" {
        ErrorCode::Permission
    } else {
        ErrorCode::InvalidArg
    }
}

/// Whether the existing file `target` is one of the photos of this job.
fn is_source(sources: &[PathBuf], target: &Path) -> bool {
    // By name first: a large job must not touch every source for every conflict.
    let name = |path: &Path| path.file_name().map(|n| n.to_string_lossy().to_lowercase());
    let wanted = name(target);
    let Ok(target) = target.canonicalize() else {
        return false;
    };
    sources
        .iter()
        .filter(|source| name(source) == wanted)
        .any(|source| source.canonicalize().is_ok_and(|source| source == target))
}

fn map_io_err(err: &std::io::Error) -> ErrorCode {
    match err.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ErrorCode::ExportDisk,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => ErrorCode::Permission,
        _ => ErrorCode::Unknown,
    }
}

pub(super) fn target_kind(space: ColorSpace) -> TargetKind {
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

    fn skip(&mut self, image: &ExportImage, watch: Option<&dyn ExportWatch>) {
        self.skipped.push(image.image_id().to_owned());
        if let Some(watch) = watch {
            watch.image(image, ImageEnd::Skipped);
        }
    }

    /// Counts the image or returns why it must be retried.
    fn settle(
        &mut self,
        image: &ExportImage,
        writing: bool,
        result: Result<(), ErrorCode>,
        watch: Option<&dyn ExportWatch>,
    ) -> Option<JobPauseReason> {
        let image_id = image.image_id().to_owned();
        let Err(code) = result else {
            self.ok += 1;
            return None;
        };
        if let Some(reason) = pause_reason(code).filter(|_| writing) {
            return Some(reason);
        }
        self.failed.push(FailedItem { image_id, code });
        if let Some(watch) = watch {
            watch.image(image, ImageEnd::Failed(code));
        }
        None
    }
}
