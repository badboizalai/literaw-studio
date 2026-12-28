//! Opening an image: sidecar → [`EditSession`] → autosave (SPEC-P13 REQ-P13-06, -11; T-P13-08),
//! then decode and first frames in the background (SPEC-P11 REQ-P11-02…04; T-P11-04).

use std::cell::Cell;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use literaw_core::compare::{BeforeJob, SourceFrame};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{ExecError, Quality, RenderRequest, RequestKind, Roi};
use literaw_core::optics::ExifLensQuery;
use literaw_core::optics::resolve::ImageLens;
use literaw_core::params::{ChangeSource, DevelopParams, ParamChange, ParamStore, SourceKind};
use literaw_core::pyramid::PreviewPyramid;
use literaw_io::sidecar::{
    HISTORY_PERSIST_DEFAULT, HISTORY_PERSIST_MAX, History, LoadWarning, MAX_SIDECAR_BYTES, Meta,
    ParamChangeLite, SIDECAR_SCHEMA_VERSION, SidecarDoc, SidecarError, SidecarWriter, SourceInfo,
    WritePolicy, load_recovering, sidecar_path,
};
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use super::close::FLUSH_TIMEOUT;
use super::edit_session::{EditSession, Pixels, RenderOutcome, render_step};
use super::events::{DevSidecarState, SidecarReason, SidecarSaveState, watch_sidecar};
use super::frames::FrameVariant;
use super::history_commands::DevHistoryChanged;
use super::lens_db::LensDbHandle;
use super::thumbnail::PriorityGate;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{
    DevOpenFailed, DevParamsChanged, DevRenderState, RenderPhase, RenderQuality,
};
use crate::ipc::version::SessionRegistry;

/// Highest DRT/tone constant set this build renders (REQ-P13-43).
pub(crate) const PROCESS_VERSION: u32 = 1;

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

/// The part of an open that runs on the session's render thread.
///
/// shortcut: `decode` and `render` come from the caller; pass `LibRawDecoder` + `build_from_mosaic`
/// and the node graph + `PreviewSink` (T-P11-15) once those exist.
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
    let closed = CancellationToken::new();
    // The session owns `on_params`, so dropping the session drops the guard and fires `closed`.
    let guard = closed.clone().drop_guard();
    let on_params = move |event| {
        let _owned = &guard;
        on_params(event);
    };
    let opened = open_session(sessions, writer, request, on_params, on_state, on_history)?;
    let session = Arc::downgrade(&sessions.get(&id)?);
    let thread_id = id.clone();
    let gate = Arc::clone(sessions.gate());
    thread::Builder::new()
        .name("develop-render".into())
        .spawn(move || load_and_render(&thread_id, &session, &closed, exif, &gate, load))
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
    exif: u8,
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
    if let Some(session) = session.upgrade() {
        let _ = session.lens.set((lens_db.clone(), shot.clone()));
        let _ = session.pixels.set(Pixels {
            pyramid: Arc::clone(&pyramid),
            closed: closed.clone(),
        });
        session.set_source_frame(source);
    }
    let lens = timed(id, "lens_match", || ImageLens::new(lens_db.get(), shot));
    let geom_map = |params: &DevelopParams, level: u8| {
        let size = pyramid.dims(level);
        let source = SourceFrame { size, ..source };
        GeomMap::of_image(&params.geometry, &source, lens.resolve(&params.lens, size))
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
                let Some(params) = session.params_of(job) else {
                    return Err(ExecError::Cancelled);
                };
                let frame = FrameJob {
                    generation: generation.get(),
                    variant: FrameVariant::After,
                    params: &params,
                    map: &geom_map(&params, job.req.level),
                    req: &job.req,
                    cancel: &job.cancel,
                };
                render(&pyramid, &frame)
            },
            |state| {
                if state.state != RenderPhase::Idle {
                    generation.set(session.generation_of(state.generation));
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

        let idle = !rendered && session.scheduler().settle_deadline().is_none();
        render_before(session, &pyramid, &geom_map, idle, &mut render);
    };
    for (level, quality, name) in [
        (3, Quality::Interactive, "first_frame"),
        (2, Quality::Settled, "final_frame"),
    ] {
        let Some(session) = session.upgrade() else {
            return;
        };
        let (w, h) = pyramid.dims(level);
        submit_latest(&session, Roi { x: 0, y: 0, w, h }, level, quality);
        timed(id, name, || step(&session));
    }
    while let Some(session) = session.upgrade() {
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
        let history = std::mem::take(&mut self.doc.history);
        self.doc.history = history.persisted_history(history_persist());
        let bytes = self
            .doc
            .to_value()
            .and_then(|v| Ok(serde_json::to_vec_pretty(&v)?));
        self.doc.history = history;
        match bytes {
            Ok(mut bytes) => {
                bytes.push(b'\n');
                self.writer
                    .submit(&self.image, Arc::new(bytes), WritePolicy::Autosave);
            }
            Err(e) => tracing::error!(error = %e, "sidecar not serialized"),
        }
        self.notify_history();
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
