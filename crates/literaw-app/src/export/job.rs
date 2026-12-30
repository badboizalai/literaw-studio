//! Immutable export inputs, settings validation, runner seam and F04 job lifecycle (SPEC-P12).

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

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
use crate::ipc::{
    error::{ErrorCode, IpcError},
    jobs::{JobId, JobKind, JobRegistry},
    version::SessionRegistry,
};
use crate::library::Library;
use crate::session::edit_session::EditSession;

/// Settings and captured parameters for one image, snapshotted before workers start.
pub struct ExportImage {
    image_id: String,
    path: Option<PathBuf>,
    params: DevelopParams,
    params_version: Option<u32>,
    rating: u8,
    label: Option<String>,
    snapshot_error: Option<ErrorCode>,
    /// Index in the selection, set by the pipeline.
    pub(super) position: usize,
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
            snapshot_error: None,
            position: 0,
        }
    }

    #[must_use]
    pub fn with_path(mut self, path: PathBuf) -> Self {
        self.path = Some(path);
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
            snapshot_error: None,
            position: 0,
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
        let (params, rating, label) = match loaded {
            Some(loaded) => (
                loaded.doc.params,
                loaded.doc.meta.rating.unwrap_or_default(),
                loaded.doc.meta.color_label.map(color_label_name),
            ),
            None => (DevelopParams::defaults_for(source.kind), 0, None),
        };
        Ok(Self {
            image_id,
            path: Some(image_path.to_path_buf()),
            params,
            params_version: None,
            rating,
            label,
            snapshot_error: None,
            position: 0,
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
                snapshot_error: None,
                position: 0,
            },
            Ok(None) => Self {
                image_id,
                path: Some(image_path),
                params: DevelopParams::defaults_for(kind),
                params_version: None,
                rating: 0,
                label: None,
                snapshot_error: None,
                position: 0,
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
                    snapshot_error: Some(code),
                    position: 0,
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
/// Mounted by T-P11-19 (shared Develop executor + P11 `TileExporter`) in production, or injected
/// by integration tests.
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

/// Tauri state that runs `exp_start` jobs.
///
/// shortcut: `main.rs` mounts `ExportRunner::default()` (no renderer) until T-P11-19 provides
/// the shared Develop `TileSource`, so `exp_start` returns `E_INVALID_STATE` instead of shipping
/// unedited output.
#[derive(Clone, Default)]
pub struct ExportRunner {
    renderer: Option<Arc<dyn ExportRenderer>>,
    ram_override: Option<u64>,
    prompts: ExportPrompts,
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

    /// Validates `settings` and the selection, snapshots params from open sessions or P13
    /// sidecars, and launches the bounded export pipeline (REQ-P12-01, -02, -17, -19, -20).
    ///
    /// # Errors
    /// `E_INVALID_ARG{path, reason}` for bad settings or selection; `E_NOT_FOUND` if an id is
    /// unknown; `E_INVALID_STATE` if no Develop renderer is mounted yet; `E_UNKNOWN` on thread
    /// spawn failure.
    pub fn start_export(
        &self,
        sessions: &SessionRegistry,
        library: &Library,
        jobs: &JobRegistry,
        image_ids: Option<&[String]>,
        session_ids: Option<&[String]>,
        settings: ExportSettings,
    ) -> Result<ExportStarted, IpcError> {
        validate_settings(&settings)?;
        let images = snapshot_selection(sessions, library, image_ids, session_ids)?;
        let renderer = self
            .renderer
            .clone()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let ram_available = self
            .ram_override
            .unwrap_or_else(|| MachineInfo::detect(0, 0, true, GpuTier::C).ram_available);
        let prompts = self.prompts.clone();
        start_with_settings(jobs, images, settings, ram_available, renderer, prompts)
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
            out.push(ExportImage::from_session(&session));
        }
        return Ok(out);
    }

    let ids = image_ids.unwrap_or_default();
    let briefs = sessions.briefs();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(open) = briefs
            .iter()
            .filter(|b| b.image_id == *id)
            .find_map(|b| sessions.get(&b.session_id).ok())
        {
            out.push(ExportImage::from_session(&open));
        } else {
            let img = library.batch_image(id)?;
            let kind = if img.raw {
                SourceKind::Raw
            } else {
                SourceKind::Rgb
            };
            out.push(ExportImage::from_library(id.clone(), img.path, kind));
        }
    }
    Ok(out)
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
                images,
                total,
                ram_available,
                decode,
                |image, data, cancel, _| render(image, data, cancel),
            );
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(ExportStarted { job_id, total })
}

/// Starts a full-settings export wired to naming, ICC, metadata, orphan temp sweep and real
/// encoders (JPEG/TIFF/PNG).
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
            let gate = Gate::new(job, prompts);
            pipeline::run_with_settings(gate, images, total, settings, ram_available, renderer);
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(ExportStarted { job_id, total })
}
