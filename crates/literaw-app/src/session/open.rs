//! Opening an image: sidecar → [`EditSession`] → autosave (SPEC-P13 REQ-P13-06, -11; T-P13-08),
//! then decode and first frames in the background (SPEC-P11 REQ-P11-02…04; T-P11-04).

use std::cell::Cell;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use literaw_core::compare::{BeforeJob, SourceFrame};
use literaw_core::geom::{GeomMap, VignetteParamsGpu};
use literaw_core::graph::develop::{demosaic_l0, demosaic_seed_key};
use literaw_core::graph::{
    AdapterClass, CacheEntry, CacheError, CacheKey, CachePayload, CacheStats, DevelopConfig,
    DevelopExecutor, ExecError, NodeCache, NodeId, PreviewRequest, Quality, RenderCtx,
    RenderRequest, RequestKind, Roi, SourceColor,
};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::{CfaKind, DemosaicNode, DemosaicSource};
use literaw_core::nodes::denoise::noise_model::estimate_l0_noise;
use literaw_core::nodes::exposure::ExposureResolved;
use literaw_core::nodes::wb::{self, WbResolved};
use literaw_core::optics::autoca::{AutoTcaCache, estimate_tca_seed};
use literaw_core::optics::resolve::ImageLens;
use literaw_core::optics::{ExifLensQuery, TcaModel};
use literaw_core::params::{
    ChangeSource, Crop, DevelopParams, Exposure, ParamChange, ParamStore, SourceKind, Wb, WbMode,
};
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::pyramid::build::{build_from_mosaic, build_from_mosaic_with_vignette};
use literaw_core::raw::{RawSource, fast_hash_file};
use literaw_core::stats::awb::seed_auto_wb;
use literaw_gpu::develop::{DevelopError, DevelopSource, Rendered, Taps};
use literaw_io::sidecar::{
    HISTORY_PERSIST_DEFAULT, HISTORY_PERSIST_MAX, History, LoadWarning, MAX_SIDECAR_BYTES, Meta,
    ParamChangeLite, SIDECAR_SCHEMA_VERSION, SidecarDoc, SidecarError, SidecarWriter, SourceInfo,
    WritePolicy, load_recovering, sidecar_path,
};
use literaw_raw::{DecodeOptions, ImageMeta, LibRawDecoder, RawDecoder, RawError};
use serde::Serialize;
use serde_json::{Map, Value, json};
use specta::Type;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use super::close::{FLUSH_TIMEOUT, close_session};
use super::commands::ParamsJson;
use super::edit_session::{EditSession, Pixels, RenderOutcome, WHOLE, render_step};
use super::events::{DevSidecarState, SidecarReason, SidecarSaveState, watch_sidecar};
use super::frames::{DevEvent, FrameQueue, FrameVariant, OwnedFrame, Previews, level_that_fits};
use super::history_commands::DevHistoryChanged;
use super::lens_db::LensDbHandle;
use super::thumbnail::PriorityGate;
use crate::commands::batch::color_source;
use crate::develop::auto_commands::AutoToneFrame;
use crate::develop::color_sample_commands::SampleFrame;
use crate::develop::wb_commands::WbFrame;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{
    DegradeReason, DevDegraded, DevOpenFailed, DevParamsChanged, DevRenderState, LutMissingGate,
    RenderPhase, RenderQuality,
};
use crate::ipc::frames::Bin;
use crate::ipc::version::SessionRegistry;
use crate::library::Library;
use crate::library::prefetch::ImageMetaView;

/// Highest DRT/tone constant set this build renders (REQ-P13-43).
pub(crate) const PROCESS_VERSION: u32 = 1;

/// Auto TCA of one RAW, estimated once per process for preview and export (REQ-P10-06).
pub(crate) fn auto_tca(fast_hash: &str, estimate: impl FnOnce() -> TcaModel) -> TcaModel {
    static CACHE: LazyLock<Mutex<AutoTcaCache>> = LazyLock::new(Mutex::default);
    CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_estimate(*blake3::hash(fast_hash.as_bytes()).as_bytes(), estimate)
        .clone()
}

/// What the caller knows about the image being opened.
pub struct OpenRequest<'a> {
    pub session_id: String,
    pub image_id: String,
    pub image: &'a Path,
    pub source: SourceInfo,
    /// Settled view: region and pyramid level.
    pub view: (Roi, u8),
    /// `yyyymmddTHHMMSS`, names a corrupt sidecar that is moved aside.
    pub stamp: &'a str,
}

/// How the sidecar was found.
#[derive(Debug, Default)]
pub struct Opened {
    pub readonly: bool,
    pub warnings: Vec<LoadWarning>,
    pub from_bak: bool,
    /// Where a broken sidecar was moved to (REQ-P13-07).
    pub corrupt: Option<PathBuf>,
}

/// Loads the sidecar of `request.image` and registers its session; every later change is handed to
/// `writer`. A sidecar from a newer app opens read-only.
///
/// # Errors
/// `E_SIDECAR_WRITE` if edits still pending from an earlier session cannot be written first;
/// `E_SIDECAR_CORRUPT` if the sidecar cannot be read.
pub fn open_session(
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
    request: OpenRequest<'_>,
    on_params: impl Fn(DevParamsChanged) + Send + Sync + 'static,
    on_state: impl Fn(DevSidecarState) + Send + Sync + 'static,
    on_history: impl Fn(DevHistoryChanged) + Send + Sync + 'static,
) -> Result<Opened, IpcError> {
    let OpenRequest {
        session_id,
        image_id,
        image,
        source,
        view,
        stamp,
    } = request;
    let _io = sessions.context_io();
    // Loading the file under unwritten bytes would let the next autosave drop them.
    writer
        .flush(image, FLUSH_TIMEOUT)
        .map_err(|_| IpcError::new(ErrorCode::SidecarWrite))?;

    let path = sidecar_path(image);
    let kind = source.kind;
    let mut opened = Opened::default();
    let loaded = match load_recovering(&path, &source.fast_hash, source.size, stamp) {
        Ok(recovered) => {
            opened.from_bak = recovered.from_bak;
            opened.corrupt = recovered.corrupt;
            Some(recovered.loaded)
        }
        Err(SidecarError::Newer(_)) => None,
        Err(e) => {
            tracing::warn!(error = %e, "sidecar not loaded");
            return Err(IpcError::new(ErrorCode::SidecarCorrupt).with_param("reason", "read"));
        }
    };
    let context_is_new = matches!(loaded, Some(None)) && opened.corrupt.is_none();
    let (params, doc) = match loaded {
        Some(Some(loaded)) => {
            opened.warnings = loaded.warnings;
            let doc = loaded.doc;
            opened.readonly = doc.process_version > PROCESS_VERSION;
            (doc.params.clone(), Some(doc))
        }
        Some(None) => {
            let doc = fresh_doc(source);
            (doc.params.clone(), Some(doc))
        }
        None => {
            opened.readonly = true;
            (readable_params(&path, kind), None)
        }
    };

    let (history, changes) = channel();
    let store = ParamStore::new(params, kind);
    let readonly = opened.readonly.then_some(ErrorCode::SidecarNewer);
    let session = if let Some(doc) = doc.filter(|_| !opened.readonly) {
        watch_sidecar(writer, image, session_id.clone(), on_state);
        let id = session_id.clone();
        let autosave = Arc::new(Mutex::new(Autosave {
            changes,
            doc,
            context_is_new,
            writer: writer.clone(),
            image: image.to_path_buf(),
            on_history: Box::new(move |doc| {
                on_history(DevHistoryChanged::new(id.clone(), &doc.history));
            }),
        }));
        EditSession::new(session_id, image_id, store, view, history, on_params)
            .bind_autosave(autosave)
    } else {
        on_state(DevSidecarState {
            session_id: session_id.clone(),
            state: SidecarSaveState::Readonly,
            reason: Some(SidecarReason::Newer),
            saved_at: None,
        });
        EditSession::new(session_id, image_id, store, view, history, on_params)
    };
    sessions.open(session.bind_sidecar(image.to_path_buf(), readonly));
    Ok(opened)
}

/// Long edge of the embedded preview shown until the first frame (`thumb-protocol.md` maximum).
const EMBEDDED_EDGE: u32 = 2560;

/// How long the render thread waits for a job before it checks for a Before frame to render and
/// that the session is still open.
///
/// shortcut: `dev_compare_set` does not wake the thread, so a Before frame starts up to this late;
/// give the scheduler a wake-up if that shows in the 300 ms budget (AC-U04-06).
const RENDER_WAIT: Duration = Duration::from_millis(50);

/// One frame to render.
pub struct FrameJob<'a> {
    /// `gen` of its `dev://preview-frame`; increases over both variants (CHG-0044).
    pub generation: u32,
    pub variant: FrameVariant,
    /// Params to render; those of `req.rev`.
    pub params: &'a DevelopParams,
    /// N17 of this frame on the pyramid level of `req`; `map.lens` also feeds N02
    /// (`VignetteParamsGpu::of_lens`) and is `None` when the image has no lens profile.
    pub map: &'a GeomMap,
    pub req: &'a RenderRequest,
    pub cancel: &'a CancellationToken,
}

/// What a decode gives the render thread.
pub struct Decoded {
    pub pyramid: PreviewPyramid,
    /// Camera, lens and exposure, from `ImageMeta`; picks the lens profile (REQ-P10-02).
    pub exif: ExifLensQuery,
}

/// The part of an open that runs on the session's render thread. [`open_library_image`] passes the
/// real decoder and executor.
pub struct ImageLoad<D, R, E, F> {
    pub lens_db: LensDbHandle,
    /// RAW → pyramid. Must stop when the token fires (the image was closed).
    pub decode: D,
    /// Renders one job; its frame is final when `job.req.quality` is `Settled`.
    pub render: R,
    /// Follows the edited image only, not the Before frame.
    pub on_render_state: E,
    /// The decode failed (not called when the image was closed). The session stays open.
    pub on_failed: F,
}

/// What the UI gets before the RAW is decoded (REQ-P11-02).
#[derive(Debug)]
pub struct OpenedImage {
    pub opened: Opened,
    pub embedded_jpeg_url: String,
}

/// [`open_session`], then decodes and renders on a thread of its own: L3, L2 (final), then every
/// patch and Before frame until the session closes. Patches sent during the decode only raise
/// `paramsVersion`; the first frame has them all (REQ-P11-03, -04).
///
/// # Errors
/// As [`open_session`]; `E_UNKNOWN` if the thread cannot start.
pub fn open_image<D, R, E, F>(
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
    request: OpenRequest<'_>,
    on_params: impl Fn(DevParamsChanged) + Send + Sync + 'static,
    on_state: impl Fn(DevSidecarState) + Send + Sync + 'static,
    on_history: impl Fn(DevHistoryChanged) + Send + Sync + 'static,
    load: ImageLoad<D, R, E, F>,
) -> Result<OpenedImage, IpcError>
where
    D: FnOnce(&CancellationToken) -> Result<Decoded, IpcError> + Send + 'static,
    R: FnMut(&PreviewPyramid, &FrameJob<'_>) -> Result<RenderOutcome, ExecError> + Send + 'static,
    E: FnMut(DevRenderState) + Send + 'static,
    F: FnOnce(DevOpenFailed) + Send + 'static,
{
    let id = request.session_id.clone();
    let exif = request.source.orientation.unwrap_or(1);
    let embedded_jpeg_url = format!("literaw://preview/{}/{EMBEDDED_EDGE}", request.image_id);
    let fast_hash = request.source.fast_hash.clone();
    let opened = open_session(sessions, writer, request, on_params, on_state, on_history)?;
    let session = sessions.get(&id)?;
    let closed = session.closed.clone();
    let session = Arc::downgrade(&session);
    let thread_id = id.clone();
    let gate = Arc::clone(sessions.gate());
    thread::Builder::new()
        .name("develop-render".into())
        .spawn(move || {
            let source = (exif, fast_hash.as_str());
            load_and_render(&thread_id, &session, &closed, source, &gate, load);
        })
        .map_err(|e| {
            tracing::error!(error = %e, "render thread not started");
            sessions.close(&id);
            IpcError::new(ErrorCode::Unknown)
        })?;
    Ok(OpenedImage {
        opened,
        embedded_jpeg_url,
    })
}

/// Holds the session only while a job may run, so closing the image ends the thread.
#[allow(clippy::too_many_lines)] // one linear open: decode, first frames, then the edit loop
fn load_and_render<D, R, E, F>(
    id: &str,
    session: &Weak<EditSession>,
    closed: &CancellationToken,
    (exif, fast_hash): (u8, &str),
    gate: &PriorityGate,
    load: ImageLoad<D, R, E, F>,
) where
    D: FnOnce(&CancellationToken) -> Result<Decoded, IpcError>,
    R: FnMut(&PreviewPyramid, &FrameJob<'_>) -> Result<RenderOutcome, ExecError>,
    E: FnMut(DevRenderState),
    F: FnOnce(DevOpenFailed),
{
    let ImageLoad {
        lens_db,
        decode,
        mut render,
        mut on_render_state,
        on_failed,
    } = load;
    if let Some(session) = session.upgrade() {
        on_render_state(DevRenderState {
            session_id: id.to_owned(),
            state: RenderPhase::Loading,
            quality: RenderQuality::Interactive,
            generation: 0,
            version: session.version(),
            ms: 0,
            out_of_bounds: false,
        });
    }
    let decoded = timed(id, "decode", || decode(closed));
    if closed.is_cancelled() {
        return;
    }
    let Decoded {
        pyramid,
        exif: shot,
    } = match decoded {
        Ok(decoded) => decoded,
        Err(mut error) => {
            tracing::warn!(
                session = id,
                code = error.code.as_str(),
                "image not decoded"
            );
            // Log-only text that may hold the file path; it does not go to the webview.
            error.detail = None;
            on_failed(DevOpenFailed {
                session_id: id.to_owned(),
                error,
            });
            return;
        }
    };
    let pyramid = Arc::new(pyramid);
    let source = SourceFrame {
        size: pyramid.dims(0),
        exif,
        focal_35mm: shot.focal35_mm,
    };
    let mut whole = false;
    if let Some(session) = session.upgrade() {
        let _ = session.lens.set((lens_db.clone(), shot.clone()));
        let _ = session.pixels.set(Pixels {
            pyramid: Arc::clone(&pyramid),
            closed: closed.clone(),
        });
        session.set_source_frame(source);
        whole = session.view().0 == WHOLE;
        if whole {
            // Fits the remembered level to the image; it does not change, so nothing renders yet.
            session.set_level(session.view().1, Quality::Settled);
        }
    }
    let lens = timed(id, "lens_match", || ImageLens::new(lens_db.get(), shot));
    let geom_map = |params: &DevelopParams, level: u8| {
        let size = pyramid.dims(level);
        let source = SourceFrame { size, ..source };
        // Always the decoded seed (L1, no N02), whichever level is rendered.
        let lens = lens.resolve_with_auto_tca(&params.lens, size, || {
            auto_tca(fast_hash, || estimate_tca_seed(&pyramid))
        });
        GeomMap::of_image(&params.geometry, &source, lens)
    };
    // Preset thumbnails wait while a frame renders (REQ-P11-24).
    let mut render = |pyramid: &PreviewPyramid, frame: &FrameJob<'_>| {
        let _busy = gate.interacting();
        render(pyramid, frame)
    };
    let mut step = |session: &EditSession| {
        // The generations of the two schedulers overlap and stay internal: the session counts `gen`.
        let generation = Cell::new(0);
        let mut rendered = false;
        let out = render_step(
            id,
            session.scheduler(),
            Instant::now(),
            RENDER_WAIT,
            |job| {
                rendered = true;
                // A patch overtook this job: its own job is already waiting.
                let Some(mut params) = session.params_of(job) else {
                    return Err(ExecError::Cancelled);
                };
                if session.uncropped() {
                    params.geometry.crop = Crop::default();
                }
                let frame = FrameJob {
                    generation: generation.get(),
                    variant: FrameVariant::After,
                    params: &params,
                    map: &geom_map(&params, job.req.level),
                    req: &job.req,
                    cancel: &job.cancel,
                };
                let out = render(&pyramid, &frame);
                if let Err(e) = &out
                    && !matches!(e, ExecError::Cancelled)
                    && session.scheduler().is_latest(job.generation)
                {
                    session.heal_failed(job.req.rev, generation.get(), e);
                }
                out
            },
            |state| {
                if state.state != RenderPhase::Idle {
                    generation.set(session.generation_of(state.generation));
                }
                if state.state == RenderPhase::Idle {
                    session.heal_rendered(state.quality, state.version, generation.get());
                }
                on_render_state(DevRenderState {
                    generation: generation.get(),
                    ..state
                });
            },
        );
        if let Err(e) = out {
            tracing::warn!(session = id, error = %e, "frame not rendered");
        }
        // A cancelled job ends without a state; the UI must not stay busy.
        if session.take_heal_cancel() {
            on_render_state(DevRenderState {
                session_id: id.to_owned(),
                state: RenderPhase::Idle,
                quality: RenderQuality::Settled,
                generation: session.next_generation(),
                version: session.version(),
                ms: 0,
                out_of_bounds: session.scheduler().out_of_bounds(),
            });
        }

        let idle = !rendered && session.scheduler().settle_deadline().is_none();
        render_before(session, &pyramid, &geom_map, idle, &mut render);
    };
    let last = level_that_fits(&pyramid, 2);
    for (level, quality, name) in [
        (3, Quality::Interactive, "first_frame"),
        (last, Quality::Settled, "final_frame"),
    ] {
        let Some(session) = session.upgrade().filter(|_| !closed.is_cancelled()) else {
            return;
        };
        let (w, h) = pyramid.dims(level);
        submit_latest(&session, Roi { x: 0, y: 0, w, h }, level, quality);
        timed(id, name, || step(&session));
    }
    // `dev_set_viewport` came before the final frame.
    if let Some(session) = session.upgrade() {
        let (roi, level) = session.view();
        if whole && level != last {
            submit_latest(&session, roi, level, Quality::Settled);
        }
    }
    while let Some(session) = session.upgrade() {
        if closed.is_cancelled() {
            return;
        }
        step(&session);
    }
}

/// Renders the Before frame if one is wanted; `prepare` waits until the edited image is `idle`.
fn render_before(
    session: &EditSession,
    pyramid: &PreviewPyramid,
    geom_map: &impl Fn(&DevelopParams, u8) -> GeomMap,
    idle: bool,
    render: &mut impl FnMut(&PreviewPyramid, &FrameJob<'_>) -> Result<RenderOutcome, ExecError>,
) {
    // Its own statement, so the lock is not held during the render.
    let before = session.compare().next_job(idle);
    let Some(BeforeJob { job, params }) = before else {
        return;
    };
    let frame = FrameJob {
        generation: session.next_generation(),
        variant: FrameVariant::Before,
        params: &params,
        map: &geom_map(&params, job.req.level),
        req: &job.req,
        cancel: &job.cancel,
    };
    let out = render(pyramid, &frame);
    session.compare().finish(job.generation, out.is_ok());
    if let Err(e) = out
        && !matches!(e, ExecError::Cancelled)
    {
        tracing::warn!(session = session.id(), error = %e, "Before frame not rendered");
    }
}

/// Submits a render of the current params. A patch that lands between reading the version and
/// submitting would be replaced by the older request, so submit again until none did.
fn submit_latest(session: &EditSession, roi: Roi, level: u8, quality: Quality) {
    loop {
        let rev = session.version();
        session.scheduler().submit(RenderRequest {
            kind: RequestKind::Render,
            session_id: session.id().to_owned(),
            rev,
            roi,
            level,
            quality,
            first_dirty: None,
        });
        if session.version() == rev {
            return;
        }
    }
}

/// Runs one step of the open in an `open{session, step, ms}` span (plan §2.2 breakdown).
fn timed<T>(session: &str, step: &str, run: impl FnOnce() -> T) -> T {
    let span = tracing::info_span!("open", session, step, ms = tracing::field::Empty);
    let started = Instant::now();
    let out = span.in_scope(run);
    span.record("ms", started.elapsed().as_secs_f64() * 1e3);
    out
}

/// Setting `sidecar.history_persist`; read at each autosave so a change applies to the next one.
static HISTORY_PERSIST: AtomicUsize = AtomicUsize::new(HISTORY_PERSIST_DEFAULT);

/// Applies `sidecar.history_persist` (REQ-P13-20), capped at [`HISTORY_PERSIST_MAX`].
pub fn set_history_persist(entries: u32) {
    let n = usize::try_from(entries).map_or(HISTORY_PERSIST_MAX, |n| n.min(HISTORY_PERSIST_MAX));
    HISTORY_PERSIST.store(n, Ordering::Relaxed);
}

#[must_use]
pub fn history_persist() -> usize {
    HISTORY_PERSIST.load(Ordering::Relaxed)
}

/// The document of an open session and the changes not yet in it.
pub(super) struct Autosave {
    changes: Receiver<ParamChange>,
    pub(super) doc: SidecarDoc,
    pub(super) context_is_new: bool,
    pub(super) writer: Arc<SidecarWriter>,
    image: PathBuf,
    on_history: Box<dyn Fn(&SidecarDoc) + Send>,
}

impl Autosave {
    // shortcut: serializes the whole document on every patch, under the session lock; move to a
    // thread if a heavy sidecar (1000 heal ops) makes sliders lag.
    pub(super) fn save(&mut self) {
        while let Ok(change) = self.changes.try_recv() {
            self.apply(&change);
        }
        if let Err(e) = self.submit() {
            tracing::error!(error = %e, "sidecar not serialized");
        }
        self.notify_history();
    }

    pub(super) fn submit(&mut self) -> Result<(), SidecarError> {
        let history = std::mem::take(&mut self.doc.history);
        self.doc.history = history.persisted_history(history_persist());
        let bytes = self
            .doc
            .to_value()
            .and_then(|v| Ok(serde_json::to_vec_pretty(&v)?));
        self.doc.history = history;
        let mut bytes = bytes?;
        bytes.push(b'\n');
        self.writer
            .submit(&self.image, Arc::new(bytes), WritePolicy::Autosave);
        Ok(())
    }

    pub(super) fn notify_history(&self) {
        (self.on_history)(&self.doc);
    }

    fn apply(&mut self, change: &ParamChange) {
        // The merge patch that sets each changed path; `null` = back to default.
        let mut patch = json!({});
        for path in &change.changed_paths {
            let mut slot = &mut patch;
            for key in path.split('/').skip(1) {
                slot = &mut slot[key];
            }
            *slot = change.after.pointer(path).cloned().unwrap_or(Value::Null);
        }
        let mut store = ParamStore::new(self.doc.params.clone(), self.doc.source.kind);
        match store.apply_merge_patch(&patch, None, None, change.source) {
            Ok(_) => self.doc.params = store.get().clone(),
            Err(e) => tracing::error!(error = %e, "change not applied to the sidecar"),
        }
        self.doc.history.record_with_label_params(
            &ParamChangeLite {
                changed_paths: change.changed_paths.clone(),
                before: change.before.clone(),
                after: change.after.clone(),
                label: change.label.clone(),
                coalesce_key: change.coalesce_key.clone(),
                source: match change.source {
                    ChangeSource::Ui => "ui",
                    ChangeSource::Undo => "undo",
                    ChangeSource::Redo => "redo",
                    ChangeSource::Preset => "preset",
                    ChangeSource::Auto => "auto",
                    ChangeSource::Snapshot => "snapshot",
                    ChangeSource::Reset => "reset",
                },
            },
            change.label_params.as_ref(),
            Instant::now(),
        );
    }
}

fn fresh_doc(source: SourceInfo) -> SidecarDoc {
    SidecarDoc {
        raw: json!({"app": {"name": "LiteRAW Studio", "version": env!("CARGO_PKG_VERSION")}}),
        schema_version_on_disk: SIDECAR_SCHEMA_VERSION,
        process_version: PROCESS_VERSION,
        params: DevelopParams::defaults_for(source.kind),
        source,
        meta: Meta::default(),
        history: History::default(),
        snapshots: Vec::new(),
    }
}

/// The params of a newer sidecar that this build understands, for display only (REQ-P13-06).
fn readable_params(path: &Path, kind: SourceKind) -> DevelopParams {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|f| f.take(MAX_SIDECAR_BYTES).read_to_end(&mut bytes));
    let doc: Value = read
        .ok()
        .and_then(|_| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();

    let mut sparse = doc["params"].as_object().cloned().unwrap_or_default();
    for key in ["masks", "retouch", "heal"] {
        if let Some(v) = doc.get(key) {
            sparse.insert(key.to_owned(), v.clone());
        }
    }
    let mut store = ParamStore::new(DevelopParams::defaults_for(kind), kind);
    for (key, v) in &sparse {
        apply_readable(&mut store, &mut vec![key], v);
    }
    store.get().clone()
}

/// Applies `v` at `keys`; if it is refused, tries its members one by one.
fn apply_readable<'a>(store: &mut ParamStore, keys: &mut Vec<&'a str>, v: &'a Value) {
    let patch = keys.iter().rev().fold(v.clone(), |v, key| {
        Value::Object(Map::from_iter([((*key).to_owned(), v)]))
    });
    if store
        .apply_merge_patch(&patch, None, None, ChangeSource::Ui)
        .is_ok()
    {
        return;
    }
    for (key, v) in v.as_object().into_iter().flatten() {
        keys.push(key);
        apply_readable(store, keys, v);
        keys.pop();
    }
}
/// What the UI shows before the first frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PreviewInit {
    /// `literaw://preview/{imageId}/{edge}`.
    pub embedded_jpeg_url: String,
}

/// Response of `dev_open_image`. `params` holds the masks and retouch layers too, as in
/// `dev_get_params`.
#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenImageResp {
    pub session_id: String,
    pub params: ParamsJson,
    pub params_version: u32,
    pub source_kind: SourceKind,
    /// The sidecar is from a newer app; edits are refused.
    pub readonly: bool,
    pub history: DevHistoryChanged,
    pub meta: ImageMetaView,
    pub preview_init: PreviewInit,
}

/// Opens `image_id` of the library with the real decoder and the shared Develop executor; frames
/// go to `channel`. A session that is still open on the same image is closed first, because two
/// sessions would overwrite each other's sidecar. Blocks on disk reads, not on the decode.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown id or a missing file; as [`open_image`]. A file that cannot be
/// decoded opens, and `dev://open-failed` follows.
#[allow(clippy::too_many_lines)] // session setup, GPU warmup, and decode/render wiring
pub fn open_library_image(
    sessions: &SessionRegistry,
    library: &Library,
    writer: &Arc<SidecarWriter>,
    lens_db: LensDbHandle,
    previews: &Previews,
    image_id: String,
    channel: Channel<Bin>,
) -> Result<OpenImageResp, IpcError> {
    static NEXT: AtomicU32 = AtomicU32::new(1);

    let image = library.batch_image(&image_id)?;
    let meta = library.image_metadata(&image_id, false)?;
    let missing = |_| IpcError::new(ErrorCode::NotFound).with_param("what", "image");
    let size = std::fs::metadata(&image.path).map_err(missing)?.len();
    let fast_hash = fast_hash_file(&image.path).map_err(missing)?.0;
    let stamp: String = library
        .index()
        .read(|c| c.query_row("SELECT strftime('%Y%m%dT%H%M%S', 'now')", [], |r| r.get(0)))
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    for open in sessions.briefs() {
        // A failed flush shows up again in `open_session`.
        if open.image_id == image_id
            && let Err(e) = close_session(sessions, writer, &open.session_id)
        {
            tracing::warn!(
                code = e.code.as_str(),
                "earlier session closed with an error"
            );
        }
    }

    let id = format!("s{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let ctx = RenderCtx {
        source_fast_hash: fast_hash.clone(),
        decoder_version: LibRawDecoder.version(),
        working_space: "rec2020_linear",
        display_profile: None,
        adapter: AdapterClass::Cpu,
    };
    let mut renderer = Renderer::new(
        id.clone(),
        image_id.clone(),
        sessions.clone(),
        previews,
        channel,
        ctx,
    );
    let chain = Arc::clone(&renderer.chain);
    let path = image.path.clone();
    let scene = previews.scene_masks.clone();
    let scene_lens_db = lens_db.clone();
    let scene_sessions = sessions.clone();
    let scene_id = id.clone();
    let scene_hash = fast_hash.clone();
    let scene_exif = meta.orientation.unwrap_or(1);
    let cache = Arc::clone(&previews.cache);
    let [on_params, on_state, on_history, on_render_state, on_failed] =
        std::array::from_fn(|_| Arc::clone(&previews.emit));
    // Start opening the GPU device in parallel with RAW decoding so the first frames do not wait
    // on shader compilation.
    let _ = previews.gpu.get(&previews.gpu_choice());
    let opened = open_image(
        sessions,
        writer,
        OpenRequest {
            session_id: id.clone(),
            image_id,
            image: &image.path,
            source: SourceInfo {
                filename: image.filename,
                size,
                fast_hash,
                kind: if image.raw {
                    SourceKind::Raw
                } else {
                    SourceKind::Rgb
                },
                camera: None,
                orientation: meta.orientation,
                extra: Map::new(),
            },
            view: (WHOLE, 2),
            stamp: &stamp,
        },
        move |e| on_params(DevEvent::Params(e)),
        move |e| on_state(DevEvent::Sidecar(e)),
        move |e| on_history(DevEvent::History(e)),
        ImageLoad {
            lens_db,
            decode: move |cancel: &CancellationToken| {
                let result = decode_raw(&path, cache, &chain, cancel);
                if scene.is_some()
                    && let Ok(session) = scene_sessions.get(&scene_id)
                {
                    session.scene_image.finish(match &result {
                        Ok(decoded) => chain
                            .get()
                            .map(|chain| {
                                Arc::new(super::scene_masks::SceneImage {
                                    raw: Arc::clone(&chain.source),
                                    color: Arc::clone(&chain.color),
                                    lens_db: scene_lens_db,
                                    shot: decoded.exif.clone(),
                                    fast_hash: scene_hash,
                                    exif: scene_exif,
                                })
                            })
                            .ok_or_else(|| IpcError::new(ErrorCode::Unknown)),
                        Err(error) => Err(error.clone()),
                    });
                }
                result
            },
            render: move |pyramid: &PreviewPyramid, job: &FrameJob<'_>| {
                renderer.render(pyramid, job)
            },
            on_render_state: move |e| on_render_state(DevEvent::Render(e)),
            on_failed: move |e| on_failed(DevEvent::Failed(e)),
        },
    )?;
    let session = sessions.get(&id)?;
    super::skin::install_retouch(&session, previews);
    let params = session.params();
    let history = session.with_history(|h| DevHistoryChanged::new(id.clone(), h));
    Ok(OpenImageResp {
        session_id: id,
        params: params.params,
        params_version: params.params_version,
        source_kind: params.source_kind,
        readonly: opened.opened.readonly,
        history,
        meta,
        preview_init: PreviewInit {
            embedded_jpeg_url: opened.embedded_jpeg_url,
        },
    })
}

/// LibRaw decode → pyramid, and the executor for the colour data of the file into `chain`.
///
/// shortcut: RAW only, a JPEG or TIFF ends in `dev://open-failed`; add a linear RGB source
/// (`SourceColor::WorkingRgb`) when Develop must open those.
fn decode_raw(
    path: &Path,
    cache: Arc<dyn NodeCache>,
    chain: &OnceLock<Chain>,
    cancel: &CancellationToken,
) -> Result<Decoded, IpcError> {
    let options = DecodeOptions::default();
    let raw = RawSource::open(path, &options.limits, cancel)
        .and_then(|source| LibRawDecoder.decode(&source, &options, cancel))
        .map_err(raw_error)?;
    if raw.partial {
        tracing::warn!("RAW has data errors, the image may be incomplete");
    }
    let color = Arc::new(color_source(&raw)?);
    let (cfa, kind) = cfa_of(&raw.cfa);
    let source = DemosaicSource {
        mosaic: raw.mosaic,
        width: raw.width,
        height: raw.height,
        cfa,
        black_per_cfa: raw.color.black_per_cfa,
        white: raw.color.white,
        wb_ref: raw.color.wb_as_shot,
        partial: raw.partial,
    };
    let pyramid = build_from_mosaic(&source.raw_mosaic()).map_err(|e| {
        tracing::warn!(error = %e, "no preview pyramid");
        IpcError::new(ErrorCode::DecodeCorrupt)
    })?;
    let (w, h) = pyramid.dims(0);
    let tap = Arc::new(NodeTap {
        cache,
        seen: Mutex::default(),
    });
    let config = DevelopConfig {
        color: SourceColor::Raw(Arc::clone(&color)),
        long_edge_l0: w.max(h),
        // The noise model is prepared from the first render snapshot that needs N04N.
        noise_model: None,
        cfa: kind,
        lut_loader: None,
    };
    let executor = DevelopExecutor::new(config, Arc::clone(&tap) as _).map_err(|e| {
        tracing::error!(error = %e, "develop chain not built");
        IpcError::new(ErrorCode::Unknown)
    })?;
    let _ = chain.set(Chain {
        executor: Mutex::new(executor),
        tap,
        color,
        source: Arc::new(source),
        source_key_base: next_source_key(),
    });
    Ok(Decoded {
        pyramid,
        exif: lens_query(raw.meta),
    })
}

pub(crate) fn cfa_of(cfa: &literaw_raw::Cfa) -> (Cfa, Option<CfaKind>) {
    match *cfa {
        literaw_raw::Cfa::Bayer(p) => (Cfa::Bayer(p), Some(CfaKind::Bayer)),
        literaw_raw::Cfa::XTrans(p) => (Cfa::XTrans(p), Some(CfaKind::XTrans)),
        literaw_raw::Cfa::None => (Cfa::None, None),
    }
}

/// The table of `IpcError: From<literaw_core::raw::RawError>`, for the errors LibRaw calls return.
pub(crate) fn raw_error(e: RawError) -> IpcError {
    match e {
        RawError::NotFound => IpcError::new(ErrorCode::NotFound),
        RawError::Permission => IpcError::new(ErrorCode::Permission),
        RawError::Io { .. } => IpcError::new(ErrorCode::DecodeCorrupt).with_param("io", "true"),
        RawError::NotRaw { detected } => IpcError::new(ErrorCode::DecodeUnsupportedCamera)
            .with_param("detected", format!("{detected:?}").as_str()),
        RawError::Unsupported {
            make,
            model,
            reason,
        } => IpcError::new(ErrorCode::DecodeUnsupportedCamera)
            .with_param("make", make.as_str())
            .with_param("model", model.as_str())
            .with_param("reason", reason),
        RawError::Corrupt { reason, .. } => {
            IpcError::new(ErrorCode::DecodeCorrupt).with_param("reason", reason)
        }
        RawError::Truncated => {
            IpcError::new(ErrorCode::DecodeCorrupt).with_param("reason", "truncated")
        }
        RawError::Limit { kind } => IpcError::new(ErrorCode::DecodeLimit).with_param("kind", kind),
        RawError::Oom => IpcError::new(ErrorCode::Oom),
        RawError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        RawError::Internal { code } => {
            IpcError::new(ErrorCode::Unknown).with_param("code", f64::from(code))
        }
    }
}

pub(crate) fn lens_query(meta: Option<ImageMeta>) -> ExifLensQuery {
    let shot = meta.as_ref().map(|m| &m.exposure);
    ExifLensQuery {
        focal_mm: shot.and_then(|e| e.focal_mm).map(f64::from),
        focal35_mm: shot.and_then(|e| e.focal_35mm).map(f64::from),
        aperture: shot.and_then(|e| e.f_number).map(f64::from),
        distance_m: None,
        lens_model: meta
            .as_ref()
            .and_then(|m| m.lens.as_ref())
            .and_then(|l| l.model.clone()),
        cam_maker: meta.as_ref().map(|m| m.make.clone()).unwrap_or_default(),
        cam_model: meta.map(|m| m.model).unwrap_or_default(),
    }
}

/// What the decode makes for the renderer.
struct Chain {
    executor: Mutex<DevelopExecutor>,
    tap: Arc<NodeTap>,
    color: Arc<ColorBaseSource>,
    source: Arc<DemosaicSource>,
    /// Globally unique base key; `source_key_base + level` identifies each pyramid level on GPU.
    source_key_base: u64,
}

fn next_source_key() -> u64 {
    static NEXT_SOURCE_KEY: AtomicU64 = AtomicU64::new(1);
    NEXT_SOURCE_KEY.fetch_add(8, Ordering::Relaxed)
}

/// The preview levels of the demosaic and stage H that the params select.
struct SettledSeed {
    key: [u8; 32],
    source_key_base: u64,
    pyramid: Arc<PreviewPyramid>,
}

/// The half-size levels with N02 applied.
struct VignetteSeed {
    key: [u32; 7],
    source_key_base: u64,
    pyramid: Arc<PreviewPyramid>,
}

/// The map carries the calibration already resolved from this snapshot, EXIF and lens DB, at the
/// size of the level. Its radius scales with the source diagonal; N02 runs on sensor pixels.
fn sensor_vignette(map: &GeomMap, size: (u32, u32)) -> VignetteParamsGpu {
    let mut lens = map.lens.clone();
    if let Some(lens) = &mut lens {
        let diagonal = |(w, h)| f64::from(w).hypot(f64::from(h));
        lens.r_norm_vig_px *= diagonal(size) / diagonal(map.src_size);
    }
    VignetteParamsGpu::of_lens(lens.as_ref(), size)
}

fn vignette_seed<'a>(
    cached: &'a mut Option<VignetteSeed>,
    source: &DemosaicSource,
    v: &VignetteParamsGpu,
    cancel: &CancellationToken,
) -> Result<Option<&'a VignetteSeed>, ExecError> {
    if v.enabled == 0 || v.v == 0.0 {
        *cached = None;
        return Ok(None);
    }
    let [k1, k2, k3, _] = v.k.map(f32::to_bits);
    let key = [
        source.width,
        source.height,
        v.r_norm.to_bits(),
        v.v.to_bits(),
        k1,
        k2,
        k3,
    ];
    if cached.as_ref().is_none_or(|seed| seed.key != key) {
        let pyramid = build_from_mosaic_with_vignette(&source.raw_mosaic(), Some(v))
            .map_err(|e| ExecError::Other(e.to_string()))?;
        if cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        *cached = Some(VignetteSeed {
            key,
            source_key_base: next_source_key(),
            pyramid: Arc::new(pyramid),
        });
    }
    Ok(cached.as_ref())
}

/// Renders the jobs of one session. Lives on its render thread, so dropping it is the last thing
/// that happens to the image.
struct Renderer {
    held: Held,
    image_id: String,
    sessions: SessionRegistry,
    queue: Arc<FrameQueue>,
    ctx: RenderCtx,
    chain: Arc<OnceLock<Chain>>,
    vignette_seed: Option<VignetteSeed>,
    demosaic: Option<DemosaicNode>,
    settled: Option<SettledSeed>,
    /// The last Auto WB estimate of the image, for `dev_wb_info`.
    auto_wb: Option<WbResolved>,
    /// Last installed retouch analysis revision `(analysis.key, faces_ptr)`.
    retouch_analysis_key: Option<([u8; 32], usize)>,
    lut_missing: LutMissingGate,
    /// `ai_unavailable` is reported once per session.
    ai_reported: bool,
    scene_render_key: (Vec<String>, u32),
    scene_context: Option<([u8; 32], [u8; 32])>,
}

/// Frees the frames and cache entries of a session once nothing can publish more of them.
struct Held {
    id: String,
    previews: Previews,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.previews.release(&self.id);
    }
}

impl Renderer {
    fn new(
        id: String,
        image_id: String,
        sessions: SessionRegistry,
        previews: &Previews,
        channel: Channel<Bin>,
        ctx: RenderCtx,
    ) -> Self {
        let queue = previews.connect(&id, channel);
        Self {
            held: Held {
                id,
                previews: previews.clone(),
            },
            image_id,
            sessions,
            queue,
            ctx,
            chain: Arc::default(),
            vignette_seed: None,
            demosaic: None,
            settled: None,
            auto_wb: None,
            retouch_analysis_key: None,
            lut_missing: LutMissingGate::new(),
            ai_reported: false,
            scene_render_key: Default::default(),
            scene_context: None,
        }
    }

    #[allow(clippy::too_many_lines)] // Keep per-frame state, rendering and publication together.
    fn render(
        &mut self,
        pyramid: &PreviewPyramid,
        job: &FrameJob<'_>,
    ) -> Result<RenderOutcome, ExecError> {
        let chain = self
            .chain
            .get()
            .ok_or_else(|| ExecError::Other("image not decoded".into()))?;
        if job.cancel.is_cancelled() {
            return Err(ExecError::Cancelled);
        }
        let is_final = job.req.quality == Quality::Settled;
        let source = &chain.source;
        let vignette = sensor_vignette(job.map, (source.width, source.height));
        let node = self
            .demosaic
            .get_or_insert_with(|| DemosaicNode::after_open(Arc::clone(source)));
        node.set_vignette(vignette);
        let (quality, level) = (job.req.quality, job.req.level);
        let key = demosaic_seed_key(&self.ctx, node, job.params, quality, level);
        let mut executor = chain
            .executor
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((service, jobs)) = &self.held.previews.scene_masks {
            let session = self
                .sessions
                .get(&self.held.id)
                .map_err(|_| ExecError::Cancelled)?;
            // Use the session's committed context. Before/After and preset previews can use
            // a different snapshot and must not start regeneration themselves.
            let context = super::scene_masks::SceneSegState::context(&session);
            if self.scene_context != context {
                self.scene_context = context;
                service.regenerate(&session, jobs);
            }
            let key = (
                super::scene_masks::scene_digests(job.params),
                session.scene_revision.load(Ordering::Acquire),
            );
            if self.scene_render_key != key {
                executor.set_scene_masks(service.render_masks(&key.0));
                self.scene_render_key = key;
            }
        }
        if is_final && self.settled.as_ref().is_none_or(|seed| seed.key != key) {
            // One set of levels per session, and L0 only while they are built.
            self.settled = None;
            let mut l0 = demosaic_l0(node, job.params, quality, level, job.cancel)?;
            executor.set_noise_model(estimate_l0_noise(key, &l0, source.wb_ref));
            // shortcut: no clip mask in the preview levels, like the half-size ones; OR the N04
            // bits down the levels when a preview node needs them.
            for px in &mut l0.data {
                px[3] = 0.0;
            }
            let mut levels = PreviewPyramid::new(l0.w, l0.h);
            levels
                .build_from(0, &l0)
                .map_err(|e| ExecError::Other(e.to_string()))?;
            self.settled = Some(SettledSeed {
                key,
                source_key_base: next_source_key(),
                pyramid: Arc::new(levels),
            });
        }
        // Each patch cancels the interactive frame before it, so those never wait for a full
        // demosaic: until the settled one is ready they show the half-size levels.
        let settled = self.settled.as_ref().filter(|seed| seed.key == key);
        let auto_wb = job.params.wb.mode == WbMode::Auto;
        let fast = if settled.is_none() || auto_wb {
            vignette_seed(&mut self.vignette_seed, source, &vignette, job.cancel)?
        } else {
            self.vignette_seed = None;
            None
        };
        // Auto WB, the selected renderer, and its sampling taps use the same profile.
        let profile = (self.held.previews.profile_loader)(&job.params.profile.id);
        executor.set_profile_loader(Some(Arc::new(move |_| profile.clone())));
        let active_color = executor
            .effective_color_source(job.params)?
            .unwrap_or_else(|| ColorBaseSource::clone(&chain.color));
        if auto_wb {
            // Always from the half-size levels, which export measures too.
            let levels = fast.map_or(pyramid, |seed| &*seed.pyramid);
            let auto = seed_auto_wb(&self.ctx, &active_color, Some(&vignette), || {
                Ok::<_, ExecError>(levels)
            })?;
            executor.set_auto_wb(Some(auto));
            self.auto_wb = Some(auto);
        }
        let (corrected, pyramid_gen) = match (settled, fast) {
            (Some(seed), _) => (Some(Arc::clone(&seed.pyramid)), seed.source_key_base),
            (None, Some(seed)) => (Some(Arc::clone(&seed.pyramid)), seed.source_key_base),
            (None, None) => (None, chain.source_key_base),
        };
        let pyramid = corrected.as_deref().unwrap_or(pyramid);
        let need_taps = is_final && job.variant == FrameVariant::After;
        let req = PreviewRequest {
            params: job.params,
            map: job.map,
            ctx: &self.ctx,
            session: &self.held.id,
            level: job.req.level,
            quality,
            pyramid_gen,
            output: None,
            cancel: job.cancel,
        };
        if !self.ai_reported && DevelopExecutor::ai_denoise_unavailable(req.params) {
            self.ai_reported = true;
            (self.held.previews.emit)(DevEvent::Degraded(DevDegraded {
                session_id: self.held.id.clone(),
                reason: DegradeReason::AiUnavailable,
                path: None,
            }));
        }
        if let Some(retouch) = self.held.previews.retouch_analysis.get(&self.image_id) {
            let key = (retouch.analysis.key, Arc::as_ptr(&retouch.faces) as usize);
            if self.retouch_analysis_key != Some(key) {
                executor.set_feature_analysis((*retouch.analysis).clone());
                executor.set_face_set(Arc::clone(&retouch.faces));
                self.retouch_analysis_key = Some(key);
            }
        } else if self.retouch_analysis_key.take().is_some() {
            executor.clear_retouch_analysis();
        }
        if DevelopExecutor::needs_skin_context(req.params) {
            let session = self
                .sessions
                .get(&self.held.id)
                .map_err(|_| ExecError::Cancelled)?;
            executor.set_max_delta_l(session.max_delta_l());
        }
        let look = self.lut_missing.resolve_and_emit(
            req.session,
            &req.params.look,
            |id| {
                self.held
                    .previews
                    .lut_loader
                    .as_ref()
                    .and_then(|load| load(id))
            },
            |event| (self.held.previews.emit)(DevEvent::Degraded(event)),
        );
        let start = Instant::now();
        let rendered = self.try_gpu(pyramid, job, &req, need_taps, &executor);
        let gpu = rendered.is_some();
        let (width, height, rgba8, out_of_bounds, gpu_taps) = if let Some(rendered) = rendered {
            let (w, h) = job.map.out_size;
            (w, h, rendered.rgba8, rendered.out_of_bounds, rendered.taps)
        } else {
            chain.tap.clear();
            let frame = executor.render_preview_with_look(pyramid, &req, look)?;
            (
                frame.width,
                frame.height,
                frame.rgba8,
                frame.out_of_bounds,
                None,
            )
        };
        tracing::debug!(
            session = self.held.id,
            gpu,
            level,
            is_final,
            width,
            height,
            ms = start.elapsed().as_secs_f32() * 1000.0,
            "frame rendered"
        );
        // Closed: neither the UI nor the sampling commands want this frame.
        let session = self
            .sessions
            .get(&self.held.id)
            .map_err(|_| ExecError::Cancelled)?;
        // Settled frames show the params of the session; interactive ones may be a preset preview.
        if need_taps {
            self.publish(
                chain,
                &active_color,
                &session,
                job,
                gpu_taps,
                corrected.as_ref(),
            );
        }
        self.queue.push(OwnedFrame {
            generation: job.generation,
            variant: job.variant,
            params_version: job.req.rev,
            level: job.req.level,
            is_final,
            width,
            height,
            rgba8,
        });
        Ok(RenderOutcome { out_of_bounds })
    }

    /// Runs the shared CPU N04N before passing camera RGB to the GPU when it is ready;
    /// returns `None` to fall back to CPU (and discards the device on failure/loss).
    fn try_gpu(
        &self,
        pyramid: &PreviewPyramid,
        job: &FrameJob<'_>,
        req: &PreviewRequest<'_>,
        need_taps: bool,
        executor: &DevelopExecutor,
    ) -> Option<Rendered> {
        if job.cancel.is_cancelled() {
            return None;
        }
        let level_img = pyramid.level(req.level)?;
        let gpu_frame = match executor.gpu_frame_after_n04n_at_l0(req, pyramid.dims(0)) {
            Ok(Some(frame)) => frame,
            Ok(None) => return None,
            Err(err) => {
                tracing::warn!(session = self.held.id, error = %err, "GPU frame params failed");
                return None;
            }
        };
        let choice = self.held.previews.gpu_choice();
        let Some(shared) = self.held.previews.gpu.get(&choice) else {
            if self.held.previews.gpu.take_open_failure() {
                (self.held.previews.emit)(DevEvent::Degraded(DevDegraded {
                    session_id: self.held.id.clone(),
                    reason: DegradeReason::CpuFallback,
                    path: None,
                }));
            }
            return None;
        };
        let denoised = match executor.gpu_camera_input(level_img, req) {
            Ok(data) => data,
            Err(err) => {
                tracing::debug!(error = %err, "GPU camera input not prepared");
                return None;
            }
        };
        let (key, rgba) = denoised.as_ref().map_or_else(
            || {
                (
                    req.pyramid_gen + u64::from(req.level),
                    level_img.data.as_slice(),
                )
            },
            |(key, data)| {
                // Keep processed uploads distinct from the unfiltered levels.
                let key = u64::from_le_bytes(key.0.as_chunks::<8>().0[0]) | (1 << 63);
                (key, data.as_chunks::<4>().0)
            },
        );
        let src = DevelopSource {
            key,
            width: level_img.w,
            height: level_img.h,
            rgba,
        };
        let result = shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .render(&src, &gpu_frame, need_taps);
        match result {
            Ok(rendered) => Some(rendered),
            Err(DevelopError::Limit(limit)) => {
                tracing::warn!(
                    session = self.held.id,
                    limit,
                    "frame exceeds GPU limit; falling back to CPU"
                );
                None
            }
            Err(err) => {
                let reason = match err {
                    DevelopError::Lost => DegradeReason::GpuLost,
                    _ => DegradeReason::CpuFallback,
                };
                tracing::warn!(
                    session = self.held.id,
                    error = %err,
                    "GPU render failed; falling back to CPU"
                );
                self.held.previews.gpu.discard(&shared);
                (self.held.previews.emit)(DevEvent::Degraded(DevDegraded {
                    session_id: self.held.id.clone(),
                    reason,
                    path: None,
                }));
                None
            }
        }
    }

    /// Hands the node outputs of the frame just rendered to the sampling commands.
    fn publish(
        &self,
        chain: &Chain,
        active_color: &ColorBaseSource,
        session: &EditSession,
        job: &FrameJob<'_>,
        gpu_taps: Option<Taps>,
        corrected: Option<&Arc<PreviewPyramid>>,
    ) {
        let (Some(pixels), Some(map)) = (session.pixels(), session.preset_map(job.params)) else {
            return;
        };
        let (id, previews) = (&self.held.id, &self.held.previews);
        let pyramid = corrected.unwrap_or(&pixels.pyramid);
        let level = job.req.level;
        let (width, height) = pyramid.dims(level);
        let base = Exposure {
            ev: 0.0,
            ..job.params.exposure.clone()
        };
        let base_gain = ExposureResolved::from_params(&base, active_color.base_ev).gain;
        if let Some(taps) = gpu_taps {
            previews.samples.publish(
                id,
                SampleFrame {
                    n08: Arc::from(taps.tone),
                    width,
                    height,
                    map,
                },
            );
            let total_gain =
                ExposureResolved::from_params(&job.params.exposure, active_color.base_ev).gain;
            let scale = if total_gain > 0.0 {
                base_gain / total_gain
            } else {
                0.0
            };
            let rgba = analysis_rgba(&taps.base, pyramid, level, scale);
            previews.auto_tone.publish(
                id,
                AutoToneFrame {
                    rgba: rgba.into(),
                    width: pyramid.dims(level.max(ANALYSIS_LEVEL)).0 as usize,
                    faces: Vec::new(),
                },
            );
        } else {
            let [n06, n08] = chain.tap.take();
            if let Some(CachePayload::Cpu(n08)) = n08 {
                previews.samples.publish(
                    id,
                    SampleFrame {
                        n08,
                        width,
                        height,
                        map,
                    },
                );
            }
            if let Some(CachePayload::Cpu(n06)) = n06 {
                let rgba = analysis_rgba(&n06, pyramid, level, base_gain);
                previews.auto_tone.publish(
                    id,
                    AutoToneFrame {
                        rgba: rgba.into(),
                        width: pyramid.dims(level.max(ANALYSIS_LEVEL)).0 as usize,
                        faces: Vec::new(),
                    },
                );
            }
        }
        session.set_as_shot_wb(wb::resolve(
            &Wb::default(),
            active_color.wb_as_shot,
            &active_color.model,
            None,
        ));
        previews.wb.publish(
            id,
            WbFrame {
                pyramid: Arc::clone(pyramid),
                src_size: pyramid.dims(0),
                model: active_color.model,
                as_shot: active_color.wb_as_shot,
                auto: self.auto_wb,
            },
        );
    }
}

/// Level Auto Tone measures (`AutoToneFrame`).
const ANALYSIS_LEVEL: u8 = 3;

/// N06 RGB of `level` × `gain`, averaged down to [`ANALYSIS_LEVEL`] (a coarser level stays as it
/// is), with the clip mask of the pyramid in A.
#[allow(clippy::cast_precision_loss)] // at most 4 × 4 pixels per block
fn analysis_rgba(n06: &[f32], pyramid: &PreviewPyramid, level: u8, gain: f32) -> Vec<[f32; 4]> {
    let out_level = level.max(ANALYSIS_LEVEL);
    let block = 1usize << (out_level - level);
    let (w, h) = pyramid.dims(level);
    let (w, h) = (w as usize, h as usize);
    let clip = pyramid.level(out_level).map(|l| l.data.as_slice());
    let mut out = Vec::with_capacity(w.div_ceil(block) * h.div_ceil(block));
    for y in (0..h).step_by(block) {
        for x in (0..w).step_by(block) {
            let mut sum = [0.0f32; 3];
            let mut count = 0usize;
            for row in y..(y + block).min(h) {
                let end = (x + block).min(w);
                for px in n06[(row * w + x) * 3..(row * w + end) * 3].chunks_exact(3) {
                    for (s, v) in sum.iter_mut().zip(px) {
                        *s += v;
                    }
                    count += 1;
                }
            }
            let mean = sum.map(|s| s / count as f32 * gain);
            let mask = clip.and_then(|c| c.get(out.len())).map_or(0.0, |p| p[3]);
            out.push([mean[0], mean[1], mean[2], mask]);
        }
    }
    out
}

/// The node cache, noting what N06 and N08 gave in the current render. The executor returns only
/// the finished frame, and running those nodes again would be a second chain (CHG-0085).
struct NodeTap {
    cache: Arc<dyn NodeCache>,
    seen: Mutex<[Option<CachePayload>; 2]>,
}

impl NodeTap {
    fn seen(&self) -> MutexGuard<'_, [Option<CachePayload>; 2]> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn clear(&self) {
        *self.seen() = [None, None];
    }

    /// Outputs of N06 and N08.
    fn take(&self) -> [Option<CachePayload>; 2] {
        std::mem::take(&mut *self.seen())
    }

    fn note(&self, node: NodeId, payload: &CachePayload) {
        let mut seen = self.seen();
        if node.0 == "N06" {
            seen[0] = Some(payload.clone());
        }
        // A neutral N07 or N08 does not run: its output is that of the node before it.
        if matches!(node.0, "N06" | "N07" | "N08") {
            seen[1] = Some(payload.clone());
        }
    }
}

impl NodeCache for NodeTap {
    fn get(&self, key: &CacheKey) -> Option<Arc<CacheEntry>> {
        let entry = self.cache.get(key)?;
        self.note(entry.node, &entry.payload);
        Some(entry)
    }

    fn insert(&self, key: CacheKey, entry: CacheEntry) -> Result<Arc<CacheEntry>, CacheError> {
        self.note(entry.node, &entry.payload);
        self.cache.insert(key, entry)
    }

    fn evict_to(&self, target_bytes: u64) {
        self.cache.evict_to(target_bytes);
    }

    fn relieve(&self) {
        self.cache.relieve();
    }

    fn set_ai_vram_reserved(&self, ai_bytes: u64) {
        self.cache.set_ai_vram_reserved(ai_bytes);
    }

    fn stats(&self) -> CacheStats {
        self.cache.stats()
    }

    fn clear_session(&self, session: &str) {
        self.cache.clear_session(session);
    }
}
