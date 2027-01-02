//! Immutable export inputs, settings validation, runner seam and F04 job lifecycle (SPEC-P12).

use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use literaw_core::memory::MachineInfo;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::pyramid::level::GpuTier;
use literaw_io::export::encode::RowSink;
use literaw_io::export::metadata::SourceMeta;
use literaw_io::export::{Destination, ExportSettings, Violation, validate};
use literaw_io::sidecar::{ColorLabel, SidecarError, SourceInfo, load, sidecar_path};
use serde::Serialize;
use specta::Type;
use tokio_util::sync::CancellationToken;

use super::pause::{ExportPrompts, Gate};
use super::pipeline::{self, PendingOutput};
use crate::batch::resolve_context;
use crate::ipc::{
    error::{ErrorCode, IpcError, ParamValue},
    jobs::{JobId, JobKind, JobRegistry},
    version::SessionRegistry,
};
use crate::library::Library;
use crate::queue::JobQueue;
use crate::session::{commands::ParamsJson, edit_session::EditSession};

/// Settings and captured parameters for one image, snapshotted before workers start.
#[derive(Clone)]
pub struct ExportImage {
    image_id: String,
    path: Option<PathBuf>,
    params: DevelopParams,
    params_version: Option<u32>,
    rating: u8,
    label: Option<String>,
    /// `max_delta_l` of the image's context, as in the preview.
    max_delta_l: f32,
    snapshot_error: Option<ErrorCode>,
    /// Index in the selection, set by the pipeline.
    pub(super) position: usize,
    /// `{seq}` in the file name, given by the export queue; the pipeline counts without it.
    pub(crate) seq: Option<u32>,
}

impl ExportImage {
    #[must_use]
    pub fn new(image_id: String, params: DevelopParams) -> Self {
        Self {
            image_id,
            path: None,
            params,
            params_version: None,
            rating: 0,
            label: None,
            max_delta_l: resolve_context(None).max_delta_l,
            snapshot_error: None,
            position: 0,
            seq: None,
        }
    }

    #[must_use]
    pub fn with_path(mut self, path: PathBuf) -> Self {
        self.path = Some(path);
        self
    }

    pub(crate) fn with_seq(mut self, seq: u32) -> Self {
        self.seq = Some(seq);
        self
    }

    /// Uses `params` captured earlier; the sidecar no longer matters for them.
    pub(crate) fn with_params(mut self, params: DevelopParams) -> Self {
        self.params = params;
        self.snapshot_error = None;
        self
    }

    pub(crate) fn with_snapshot_error(mut self, code: ErrorCode) -> Self {
        self.snapshot_error = Some(code);
        self
    }

    /// Takes a consistent copy while holding the session's parameter lock.
    #[must_use]
    pub fn from_session(session: &EditSession) -> Self {
        let store = session.store();
        let params = store.get().clone();
        let version = store.rev();
        drop(store);
        Self {
            image_id: session.image_id().to_owned(),
            path: session.image_path().map(Path::to_path_buf),
            params,
            params_version: Some(version),
            rating: 0,
            label: None,
            max_delta_l: session.max_delta_l(),
            snapshot_error: None,
            position: 0,
            seq: None,
        }
    }

    /// Uses the P13 loader without starting an edit session or writing to the sidecar.
    ///
    /// # Errors
    /// Returns the sidecar error if it cannot be loaded.
    pub fn from_sidecar(
        image_id: String,
        image_path: &Path,
        source: &SourceInfo,
    ) -> Result<Self, IpcError> {
        let loaded = load(&sidecar_path(image_path), &source.fast_hash, source.size).map_err(
            |err| match err {
                SidecarError::Newer(_) => IpcError::new(ErrorCode::SidecarNewer),
                _ => IpcError::new(ErrorCode::SidecarCorrupt),
            },
        )?;
        let (params, rating, label, context) = match loaded {
            Some(loaded) => (
                loaded.doc.params,
                loaded.doc.meta.rating.unwrap_or_default(),
                loaded.doc.meta.color_label.map(color_label_name),
                loaded.doc.meta.context_id,
            ),
            None => (DevelopParams::defaults_for(source.kind), 0, None, None),
        };
        Ok(Self {
            image_id,
            path: Some(image_path.to_path_buf()),
            params,
            params_version: None,
            rating,
            label,
            max_delta_l: resolve_context(context.as_deref()).max_delta_l,
            snapshot_error: None,
            position: 0,
            seq: None,
        })
    }

    /// Snapshots a closed library image via the read-only P13 sidecar loader. A corrupt/newer
    /// sidecar is recorded on the item so sibling images in the same batch still export.
    #[must_use]
    pub fn from_library(image_id: String, image_path: PathBuf, kind: SourceKind) -> Self {
        match load(&sidecar_path(&image_path), "", 0) {
            Ok(Some(loaded)) => Self {
                image_id,
                path: Some(image_path),
                params: loaded.doc.params,
                params_version: None,
                rating: loaded.doc.meta.rating.unwrap_or_default(),
                label: loaded.doc.meta.color_label.map(color_label_name),
                max_delta_l: resolve_context(loaded.doc.meta.context_id.as_deref()).max_delta_l,
                snapshot_error: None,
                position: 0,
                seq: None,
            },
            Ok(None) => Self {
                image_id,
                path: Some(image_path),
                params: DevelopParams::defaults_for(kind),
                params_version: None,
                rating: 0,
                label: None,
                max_delta_l: resolve_context(None).max_delta_l,
                snapshot_error: None,
                position: 0,
                seq: None,
            },
            Err(err) => {
                let code = match err {
                    SidecarError::Newer(_) => ErrorCode::SidecarNewer,
                    _ => ErrorCode::SidecarCorrupt,
                };
                Self {
                    image_id,
                    path: Some(image_path),
                    params: DevelopParams::defaults_for(kind),
                    params_version: None,
                    rating: 0,
                    label: None,
                    max_delta_l: resolve_context(None).max_delta_l,
                    snapshot_error: Some(code),
                    position: 0,
                    seq: None,
                }
            }
        }
    }

    #[must_use]
    pub fn image_id(&self) -> &str {
        &self.image_id
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    #[must_use]
    pub fn params(&self) -> &DevelopParams {
        &self.params
    }

    #[must_use]
    pub fn params_version(&self) -> Option<u32> {
        self.params_version
    }

    pub(super) fn max_delta_l(&self) -> f32 {
        self.max_delta_l
    }

    #[must_use]
    pub fn rating(&self) -> u8 {
        self.rating
    }

    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    #[must_use]
    pub fn snapshot_error(&self) -> Option<ErrorCode> {
        self.snapshot_error
    }
}

fn color_label_name(label: ColorLabel) -> String {
    match label {
        ColorLabel::Red => "Red",
        ColorLabel::Yellow => "Yellow",
        ColorLabel::Green => "Green",
        ColorLabel::Blue => "Blue",
        ColorLabel::Purple => "Purple",
    }
    .to_owned()
}

/// Output of the decode stage handed to [`ExportRenderer::render`].
pub struct DecodedExport {
    /// Post-crop source dimensions used by `output_size` (REQ-P12-12).
    pub src_size: (u32, u32),
    /// Source EXIF/XMP passed to `MetadataWriter` (REQ-P12-10).
    pub meta: SourceMeta,
    /// Opaque decoded image data owned by the renderer implementation.
    pub payload: Box<dyn Any + Send>,
}

/// Renders one image's full-resolution rows into a P11 [`RowSink`].
///
/// Production mounts the one of [`super::develop`] (shared Develop executor + P11 `TileExporter`);
/// some integration tests inject their own. Both stages must honor the attempt cancellation token promptly.
/// The token is fresh when an unfinished image restarts after a pause.
pub trait ExportRenderer: Send + Sync + 'static {
    /// Decodes the source image on the lookahead worker thread.
    ///
    /// # Errors
    /// Returns the F04 `ErrorCode` recorded in `summary.failed` for this image.
    fn decode(
        &self,
        image: &ExportImage,
        cancel: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode>;

    /// Renders `decoded` at `out_size` into `sink` (sequentially across images).
    ///
    /// # Errors
    /// Returns the F04 `ErrorCode` recorded in `summary.failed` for this image.
    fn render(
        &self,
        image: &ExportImage,
        decoded: DecodedExport,
        out_size: (u32, u32),
        settings: &ExportSettings,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
    ) -> Result<(), ErrorCode>;
}

/// One export's cooperative stop point for the U08 queue (REQ-P12-30). A resume starts a new
/// attempt from captured inputs after the current attempt has drained.
#[derive(Default)]
pub struct ExportPause {
    state: Mutex<PauseState>,
    changed: Condvar,
}

#[derive(Default)]
struct PauseState {
    requested: bool,
    attempt: Option<CancellationToken>,
}

impl ExportPause {
    /// Stops decode, render and finalization for the current attempt.
    pub fn pause(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.requested = true;
        if let Some(attempt) = &state.attempt {
            attempt.cancel();
        }
    }

    /// Wakes the worker to restart unfinished images.
    pub fn resume(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requested = false;
        self.changed.notify_one();
    }

    pub(super) fn attempt(&self, cancel: &CancellationToken) -> CancellationToken {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let attempt = cancel.child_token();
        if state.requested {
            attempt.cancel();
        }
        state.attempt = Some(attempt.clone());
        attempt
    }

    pub(super) fn requested(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .requested
    }

    pub(super) fn wait_for_resume(&self, cancel: &CancellationToken) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while state.requested && !cancel.is_cancelled() {
            // F04 cancellation is independent of this condition variable.
            state = self
                .changed
                .wait_timeout(state, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// Tauri state that runs `exp_start` jobs, mounted by [`super::develop::mount_export`]. Without a
/// renderer `exp_start` returns `E_INVALID_STATE`.
#[derive(Clone, Default)]
pub struct ExportRunner {
    renderer: Option<Arc<dyn ExportRenderer>>,
    ram_override: Option<u64>,
    prompts: ExportPrompts,
    queue: JobQueue,
}

impl ExportRunner {
    #[must_use]
    pub fn with_renderer(renderer: Arc<dyn ExportRenderer>) -> Self {
        Self {
            renderer: Some(renderer),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_ram(mut self, ram_available: u64) -> Self {
        self.ram_override = Some(ram_available);
        self
    }

    /// Open questions of the jobs started here.
    #[must_use]
    pub fn prompts(&self) -> &ExportPrompts {
        &self.prompts
    }

    /// The jobs started here; they run one after another.
    #[must_use]
    pub fn queue(&self) -> &JobQueue {
        &self.queue
    }

    pub(crate) fn renderer(&self) -> Option<Arc<dyn ExportRenderer>> {
        self.renderer.clone()
    }

    pub(crate) fn ram_available(&self) -> u64 {
        self.ram_override
            .unwrap_or_else(|| MachineInfo::detect(0, 0, true, GpuTier::C).ram_available)
    }

    /// Validates settings and selection, captures export params (using `params_snapshot` when
    /// supplied, REQ-P12-29), and queues the export; it runs once no other export does
    /// (REQ-U08-19).
    ///
    /// # Errors
    /// `E_INVALID_ARG{path, reason}` for bad settings, selection or snapshot; `E_NOT_FOUND` if an
    /// id is unknown; `E_INVALID_STATE` if no renderer is mounted or the queue is full.
    #[allow(clippy::too_many_arguments)] // Mirrors exp_start plus the managed state.
    pub fn start_export(
        &self,
        sessions: &SessionRegistry,
        library: &Library,
        jobs: &JobRegistry,
        image_ids: Option<&[String]>,
        session_ids: Option<&[String]>,
        settings: ExportSettings,
        params_snapshot: Option<&BTreeMap<String, ParamsJson>>,
    ) -> Result<ExportStarted, IpcError> {
        validate_settings(&settings)?;
        let images =
            snapshot_selection(sessions, library, image_ids, session_ids, params_snapshot)?;
        let kind = if images.len() == 1 {
            JobKind::ExportSingle
        } else {
            JobKind::ExportBatch
        };
        self.queue.submit(self, jobs, kind, images, settings)
    }
}

/// Validates `ExportSettings` and ensures `Destination::Folder` uses an absolute path (REQ-P12-01).
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for the first violation found.
pub fn validate_settings(settings: &ExportSettings) -> Result<(), IpcError> {
    validate(settings, false).map_err(|violations| {
        violations
            .first()
            .map_or_else(|| IpcError::new(ErrorCode::InvalidArg), invalid_violation)
    })?;
    if let Destination::Folder { path } = &settings.destination
        && !Path::new(path).is_absolute()
    {
        return Err(invalid_violation(&Violation {
            path: "/destination/path".into(),
            reason: "not_absolute",
        }));
    }
    Ok(())
}

fn invalid_violation(v: &Violation) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", v.path.as_str())
        .with_param("reason", v.reason)
}

fn snapshot_selection(
    sessions: &SessionRegistry,
    library: &Library,
    image_ids: Option<&[String]>,
    session_ids: Option<&[String]>,
    params_snapshot: Option<&BTreeMap<String, ParamsJson>>,
) -> Result<Vec<ExportImage>, IpcError> {
    let has_images = image_ids.is_some_and(|ids| !ids.is_empty());
    let has_sessions = session_ids.is_some_and(|ids| !ids.is_empty());
    if has_images && has_sessions {
        return Err(IpcError::new(ErrorCode::InvalidArg)
            .with_param("path", "/sessionIds")
            .with_param("reason", "ambiguous"));
    }
    if !has_images && !has_sessions {
        let path = if session_ids.is_some() && image_ids.is_none() {
            "/sessionIds"
        } else {
            "/imageIds"
        };
        return Err(IpcError::new(ErrorCode::InvalidArg)
            .with_param("path", path)
            .with_param("reason", "empty"));
    }

    if let Some(sids) = session_ids.filter(|ids| !ids.is_empty()) {
        let mut out = Vec::with_capacity(sids.len());
        for sid in sids {
            let session = sessions.get(sid)?;
            let saved = saved_params(params_snapshot, session.image_id())?;
            out.push(snapshot_session(&session, saved)?);
        }
        return Ok(out);
    }

    let ids = image_ids.unwrap_or_default();
    let briefs = sessions.briefs();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let saved = saved_params(params_snapshot, id)?;
        if let Some(open) = briefs
            .iter()
            .filter(|b| b.image_id == *id)
            .find_map(|b| sessions.get(&b.session_id).ok())
        {
            out.push(snapshot_session(&open, saved)?);
        } else {
            let img = library.batch_image(id)?;
            let kind = if img.raw {
                SourceKind::Raw
            } else {
                SourceKind::Rgb
            };
            out.push(match saved {
                Some(params) => {
                    let params = parse_saved_params(id, params, kind)?;
                    let sidecar = ExportImage::from_library(id.clone(), img.path.clone(), kind);
                    let mut image = ExportImage::new(id.clone(), params).with_path(img.path);
                    image.max_delta_l = sidecar.max_delta_l;
                    image
                }
                None => ExportImage::from_library(id.clone(), img.path, kind),
            });
        }
    }
    Ok(out)
}

fn snapshot_session(
    session: &EditSession,
    saved: Option<&ParamsJson>,
) -> Result<ExportImage, IpcError> {
    let Some(params) = saved else {
        return Ok(ExportImage::from_session(session));
    };
    let id = session.image_id();
    let kind = session.store().kind();
    let mut image = ExportImage::new(id.to_owned(), parse_saved_params(id, params, kind)?);
    image.path = session.image_path().map(Path::to_path_buf);
    image.max_delta_l = session.max_delta_l();
    Ok(image)
}

fn snapshot_path(id: &str) -> String {
    format!(
        "/paramsSnapshot/{}",
        id.replace('~', "~0").replace('/', "~1")
    )
}

fn saved_params<'a>(
    snapshot: Option<&'a BTreeMap<String, ParamsJson>>,
    id: &str,
) -> Result<Option<&'a ParamsJson>, IpcError> {
    snapshot
        .map(|snapshot| {
            snapshot.get(id).ok_or_else(|| {
                IpcError::new(ErrorCode::InvalidArg)
                    .with_param("path", snapshot_path(id).as_str())
                    .with_param("reason", "missing")
            })
        })
        .transpose()
}

fn parse_saved_params(
    id: &str,
    params: &ParamsJson,
    kind: SourceKind,
) -> Result<DevelopParams, IpcError> {
    DevelopParams::from_sparse_json(&params.0, kind).map_err(|err| {
        let error = IpcError::from(err);
        let mut path = snapshot_path(id);
        if let Some(ParamValue::Str(suffix)) = error.params.as_ref().and_then(|p| p.get("path"))
            && !suffix.is_empty()
        {
            if !suffix.starts_with('/') {
                path.push('/');
            }
            path.push_str(suffix);
        }
        error.with_param("path", path.as_str())
    })
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportStarted {
    pub job_id: JobId,
    pub total: u32,
}

#[derive(Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportJobSummary {
    pub ok: u32,
    pub skipped: Vec<String>,
    pub failed: Vec<FailedItem>,
    pub elapsed_ms: f64,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FailedItem {
    pub image_id: String,
    pub code: ErrorCode,
}

/// Starts an export with captured inputs and a low-level decode/render pair.
/// The render stage returns `Ok(None)` for an image it skips.
/// Nobody can answer its prompts: a job paused by a write error can only be cancelled.
///
/// # Errors
/// `E_INVALID_ARG` if the selection is empty or does not fit the total counter,
/// `E_UNKNOWN` if the worker could not be started.
pub fn start<D: Send>(
    registry: &JobRegistry,
    images: Vec<ExportImage>,
    ram_available: u64,
    decode: impl FnMut(&ExportImage, &CancellationToken) -> Result<D, ErrorCode> + Send + 'static,
    mut render: impl FnMut(
        &ExportImage,
        D,
        &CancellationToken,
    ) -> Result<Option<PendingOutput>, ErrorCode>
    + Send
    + 'static,
) -> Result<ExportStarted, IpcError> {
    let total = u32::try_from(images.len())
        .ok()
        .filter(|&len| len != 0)
        .ok_or_else(|| {
            IpcError::new(ErrorCode::InvalidArg)
                .with_param("path", "/imageIds")
                .with_param("reason", "empty")
        })?;
    let job = registry.start(if total == 1 {
        JobKind::ExportSingle
    } else {
        JobKind::ExportBatch
    });
    let job_id = job.id().clone();
    thread::Builder::new()
        .name("export-job".into())
        .spawn(move || {
            let gate = Gate::new(job, ExportPrompts::default());
            pipeline::run(
                gate,
                &images,
                total,
                ram_available,
                &ExportPause::default(),
                decode,
                |image, data, cancel, _, _| render(image, data, cancel).map_err(Into::into),
            );
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(ExportStarted { job_id, total })
}

/// Starts a full-settings export wired to naming, ICC, metadata, orphan temp sweep and real
/// encoders (JPEG/TIFF/PNG). The caller may retain the pause handle for this job.
///
/// # Errors
/// Same as [`start`].
pub fn start_with_settings(
    registry: &JobRegistry,
    images: Vec<ExportImage>,
    settings: ExportSettings,
    ram_available: u64,
    renderer: Arc<dyn ExportRenderer>,
    prompts: ExportPrompts,
    pause: Arc<ExportPause>,
) -> Result<ExportStarted, IpcError> {
    let total = u32::try_from(images.len())
        .ok()
        .filter(|&len| len != 0)
        .ok_or_else(|| {
            IpcError::new(ErrorCode::InvalidArg)
                .with_param("path", "/imageIds")
                .with_param("reason", "empty")
        })?;
    let job = registry.start(if total == 1 {
        JobKind::ExportSingle
    } else {
        JobKind::ExportBatch
    });
    let job_id = job.id().clone();
    let gate = Gate::new(job, prompts);
    spawn(
        gate,
        images,
        total,
        settings,
        ram_available,
        renderer,
        pause,
        || {},
    )?;
    Ok(ExportStarted { job_id, total })
}

/// Runs the export of `gate` on its own thread, then `after`, even if the export panics.
///
/// # Errors
/// `E_UNKNOWN` if the thread could not be started; the job has failed then.
#[allow(clippy::too_many_arguments)] // Everything one job needs.
pub(crate) fn spawn(
    gate: Gate,
    images: Vec<ExportImage>,
    total: u32,
    settings: ExportSettings,
    ram_available: u64,
    renderer: Arc<dyn ExportRenderer>,
    pause: Arc<ExportPause>,
    after: impl FnOnce() + Send + 'static,
) -> Result<(), IpcError> {
    thread::Builder::new()
        .name("export-job".into())
        .spawn(move || {
            // The panic hook has reported it, and `JobHandle` has failed the job.
            let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                pipeline::run_with_settings(
                    gate,
                    images,
                    total,
                    settings,
                    ram_available,
                    renderer,
                    &pause,
                );
            }));
            after();
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, sidecar_path};
    use serde_json::json;

    use super::*;

    #[test]
    fn export_image_carries_context_max_delta_l() {
        let dir = tempfile::tempdir().expect("tempdir");
        let raw = dir.path().join("photo.DNG");
        fs::write(&raw, b"fixture").expect("write raw");
        let default = ExportImage::from_library("i1".into(), raw.clone(), SourceKind::Raw);
        assert!((default.max_delta_l() - 8.0).abs() <= f32::EPSILON);

        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {"filename": "photo.DNG", "size": 7, "fast_hash": "fixture", "kind": "raw"},
            "meta": {"context_id": "corporate"}
        });
        fs::write(sidecar_path(&raw), doc.to_string()).expect("write sidecar");
        let corporate = ExportImage::from_library("i1".into(), raw, SourceKind::Raw);
        assert!((corporate.max_delta_l() - 4.0).abs() <= f32::EPSILON);
    }
}
