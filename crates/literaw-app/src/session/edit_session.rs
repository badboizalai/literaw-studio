//! One edit session: params, their revision and render requests (SPEC-P02 REQ-P02-06), and the
//! render side: settle timer + `dev://render-state` (REQ-P02-16).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use literaw_ai::face::Face;
use literaw_core::compare::{
    CompareBase, CompareInput, CompareMode, CompareState, SourceFrame, ViewCrop, geom_view_map,
};
use literaw_core::geom::GeomMap;
use literaw_core::graph::{
    ExecError, Job, Quality, RenderRequest, RenderScheduler, RequestKind, Roi,
};
use literaw_core::guard::{
    Action, ActionDiff, ActionMeasurements, ActionPlan, DefaultGuardrailEngine, FaceInputs,
    GuardInputs, GuardState, GuardrailEngine, LimitItem, LimitReport, ResolvedContext, Rule,
    Warning, dismiss_active, plan_action,
};
use literaw_core::nodes::wb::WbResolved;
use literaw_core::optics::{ExifLensQuery, resolve::ImageLens};
use literaw_core::params::{
    ChangeSource, DevelopParams, ParamChange, ParamStore, ResetScope, SourceKind,
};
use literaw_core::pyramid::PreviewPyramid;
use literaw_io::sidecar::{
    History, PatchError, PatchOp, SidecarDoc, SnapshotError, SourceInfo, UndoBatchOutcome,
    WritePolicy,
};
use literaw_retouch::guard::meter_for_face;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::close::FLUSH_TIMEOUT;
use super::commands::{GetParamsResp, ParamsJson};
use super::frames::level_that_fits;
use super::heal::HealState;
use super::lens_db::LensDbHandle;
use super::open::{Autosave, history_persist};
use super::skin::SkinState;
use super::thumbnail::PriorityGate;
use crate::batch::{autosync::AutoSync, resolve_context, sidecar_code};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{
    DevGuardChanged, DevGuardLimit, DevGuardMeter, DevParamsChanged, DevRenderState, ParamsVersion,
    RenderPhase, RenderQuality,
};
use crate::ipc::mask::{ActiveStroke, MaskWatch};
use crate::ipc::retouch_guardrails::{
    GuardEvent, GuardLimitReport, GuardListResp, GuardMeter, GuardSink, GuardWarning, fit,
};
use crate::ipc::retouch_skin::SkinLevel;
use crate::preset::plan::Active;

/// Finest level of a preset preview (REQ-L01-18).
const PREVIEW_LEVEL: u8 = 3;

/// View of a session opened before the size of the image is known: all of it.
pub(super) const WHOLE: Roi = Roi {
    x: 0,
    y: 0,
    w: 0,
    h: 0,
};

/// A frame of params that are not the session's (`preset_preview`).
struct Preview {
    /// Generation of its job in the scheduler, and `gen` of its frame.
    job: u32,
    generation: u32,
    params: DevelopParams,
}

#[derive(Default)]
struct Frames {
    /// Last `gen` handed out, over both variants (CHG-0044).
    generation: u32,
    /// Counts preview calls and edits: a preview call overtaken by one shows nothing.
    ticket: u64,
    preview: Option<Preview>,
}

impl Frames {
    fn next(&mut self) -> u32 {
        self.generation += 1;
        self.generation
    }
}

/// What a decode leaves for the thumbnails of this image.
#[derive(Clone)]
pub(crate) struct Pixels {
    pub(crate) pyramid: Arc<PreviewPyramid>,
    /// Fires when the session is closed.
    pub(crate) closed: CancellationToken,
}

#[derive(Default)]
struct GuardSession {
    state: GuardState,
    observation: Option<Arc<GuardObservation>>,
    preview: Option<GuardPreview>,
    limit: Option<PendingLimit>,
    /// Warnings of the last `dev://guard-changed`.
    sent: Vec<GuardWarning>,
}

/// A report "Áp đủ mức" can still apply (REQ-R06-20).
struct PendingLimit {
    id: String,
    version: u32,
    context_id: Option<String>,
    items: Vec<LimitItem>,
}

#[derive(Clone)]
struct GuardObservation {
    version: u32,
    context: ResolvedContext,
    faces: Vec<FaceInputs>,
    warnings: Vec<Warning>,
}

struct GuardPreview {
    rule: Rule,
    face_id: Option<String>,
    action: Action,
    plan: ActionPlan,
}

/// Parameter changes shown for confirmation, and the version they were built from.
#[derive(Debug)]
pub struct GuardActionPreview {
    pub diff: Vec<ActionDiff>,
    pub params_version: u32,
}

/// Outcome of [`EditSession::commit_context`].
pub(crate) enum ContextCommit {
    /// Id of the History entry, `None` if no param changed.
    Done(Option<u32>),
    /// The params or the context changed since the candidate was built.
    Stale,
}

/// Owner of the params of an open image. Changes run one at a time under the store lock (about
/// 0.1 ms per patch, 1 ms with 1000 heal ops), so History, events and renders all see them in
/// `paramsVersion` order.
pub struct EditSession {
    id: String,
    image_id: String,
    store: Mutex<ParamStore>,
    /// Settled view: region and pyramid level. Locked after `store`.
    view: Mutex<(Roi, u8)>,
    /// Fires when the session is closed or dropped.
    pub(crate) closed: CancellationToken,
    scheduler: RenderScheduler,
    /// Locked after `store`.
    compare: Mutex<CompareState>,
    /// Known once the image is decoded.
    source: OnceLock<SourceFrame>,
    pub(super) lens: OnceLock<(LensDbHandle, ExifLensQuery)>,
    /// As-shot WB of the image, known from its first settled frame.
    as_shot_wb: Mutex<Option<WbResolved>>,
    pub(super) scene_image: super::scene_masks::SceneImageSlot,
    pub(crate) scene_revision: AtomicU32,
    pub(super) pixels: OnceLock<Pixels>,
    /// Locked after `store`.
    frames: Mutex<Frames>,
    /// The Crop tool is open: frames show frame P, before the crop (REQ-U04-19).
    uncropped: AtomicBool,
    /// Locked after the store. Undo/redo or other edits force a rescan of applied History.
    preset: Mutex<Option<Active>>,
    /// Open brush strokes by number.
    strokes: Mutex<BTreeMap<u32, ActiveStroke>>,
    /// Numbers strokes and History entries that must not coalesce.
    mask_op: AtomicU32,
    pub(crate) mask_watch: OnceLock<MaskWatch>,
    pub(crate) heal: HealState,
    pub(crate) skin: SkinState,
    /// Locked after the store.
    guard: Mutex<GuardSession>,
    history: Sender<ParamChange>,
    pub(crate) auto_sync: Arc<OnceLock<Weak<AutoSync>>>,
    pub(crate) guard_sink: Arc<OnceLock<GuardSink>>,
    pub(crate) gate: Arc<PriorityGate>,
    emit: Box<dyn Fn(DevParamsChanged) + Send + Sync>,
    /// Image whose sidecar holds these params.
    image: Option<PathBuf>,
    /// Why mutations are refused (REQ-P13-06).
    readonly: Option<ErrorCode>,
    /// Sidecar document with the History; `None` without a writable sidecar.
    pub(super) autosave: Option<Arc<Mutex<Autosave>>>,
}

fn guard_label(action: Action) -> Result<&'static str, IpcError> {
    match action {
        Action::Natural => Ok("common.history.guard_natural"),
        Action::RestoreTexture => Ok("common.history.guard_restore_texture"),
        Action::ReduceToLimit => Ok("common.history.guard_reduce_to_limit"),
        Action::ProtectLines => Ok("common.history.guard_protect_lines"),
        Action::Why | Action::Dismiss => Err(IpcError::new(ErrorCode::InvalidArg)),
    }
}

impl EditSession {
    /// `emit` sends `dev://params-changed`; it runs under the store lock and must not call back
    /// into the session.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        image_id: impl Into<String>,
        store: ParamStore,
        view: (Roi, u8),
        history: Sender<ParamChange>,
        emit: impl Fn(DevParamsChanged) + Send + Sync + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            image_id: image_id.into(),
            store: Mutex::new(store),
            view: Mutex::new(view),
            closed: CancellationToken::new(),
            scheduler: RenderScheduler::new(),
            compare: Mutex::default(),
            source: OnceLock::new(),
            lens: OnceLock::new(),
            as_shot_wb: Mutex::default(),
            scene_image: super::scene_masks::SceneImageSlot::default(),
            scene_revision: AtomicU32::new(0),
            pixels: OnceLock::new(),
            frames: Mutex::default(),
            uncropped: AtomicBool::new(false),
            preset: Mutex::default(),
            strokes: Mutex::default(),
            mask_op: AtomicU32::new(0),
            mask_watch: OnceLock::new(),
            heal: HealState::default(),
            skin: SkinState::default(),
            guard: Mutex::default(),
            history,
            auto_sync: Arc::default(),
            guard_sink: Arc::default(),
            gate: Arc::default(),
            emit: Box::new(emit),
            image: None,
            readonly: None,
            autosave: None,
        }
    }

    pub(crate) fn gate(&self) -> Arc<PriorityGate> {
        Arc::clone(&self.gate)
    }

    pub(super) fn bind_autosave(mut self, autosave: Arc<Mutex<Autosave>>) -> Self {
        self.autosave = Some(autosave);
        self
    }

    /// Ties the session to the sidecar of `image`; with `readonly`, every mutation fails with it.
    #[must_use]
    pub fn bind_sidecar(mut self, image: PathBuf, readonly: Option<ErrorCode>) -> Self {
        self.image = Some(image);
        self.readonly = readonly;
        self
    }

    #[must_use]
    pub fn image_path(&self) -> Option<&Path> {
        self.image.as_deref()
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn image_id(&self) -> &str {
        &self.image_id
    }

    #[must_use]
    pub fn scheduler(&self) -> &RenderScheduler {
        &self.scheduler
    }

    /// Stops the decode and the render thread, even while a command still holds the session.
    pub(crate) fn end(&self) {
        self.closed.cancel();
        self.skin.close_retouch(&self.id);
    }

    pub(super) fn view(&self) -> (Roi, u8) {
        *self.view.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shows the whole image at pyramid `level`, or at the finest coarser one whose frame fits the
    /// channel. Renders only when the level changes, because a frame covers the whole image.
    /// Before the decode the level is only remembered.
    pub(super) fn set_level(&self, level: u8, quality: Quality) {
        let store = self.store();
        let pixels = self.pixels.get();
        let new = pixels.map_or((WHOLE, level), |p| {
            let level = level_that_fits(&p.pyramid, level);
            let (w, h) = p.pyramid.dims(level);
            (Roi { x: 0, y: 0, w, h }, level)
        });
        let old = std::mem::replace(
            &mut *self.view.lock().unwrap_or_else(PoisonError::into_inner),
            new,
        );
        if pixels.is_none() || old.1 == new.1 {
            return;
        }
        if quality == Quality::Interactive {
            self.submit_render(store.rev());
        } else {
            self.scheduler.submit(self.settled_request(store.rev()));
        }
        self.compare().update(&self.compare_input(&store));
    }

    pub(crate) fn set_uncropped(&self, uncropped: bool) {
        if self.uncropped.swap(uncropped, Ordering::SeqCst) != uncropped {
            self.request_rerender();
        }
    }

    pub(super) fn uncropped(&self) -> bool {
        self.uncropped.load(Ordering::SeqCst)
    }

    /// Before frame of the session (SPEC-U04).
    pub fn compare(&self) -> MutexGuard<'_, CompareState> {
        self.compare.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn compare_input<'a>(&'a self, store: &'a ParamStore) -> CompareInput<'a> {
        CompareInput {
            session_id: &self.id,
            params: store.get(),
            kind: store.kind(),
            rev: store.rev(),
            view: self.view(),
        }
    }

    /// Chooses the Before frame (REQ-U04-12, -13). Changes neither params nor History.
    pub fn set_compare(&self, mode: CompareMode, base: CompareBase) {
        let store = self.store();
        self.compare().set(mode, base, &self.compare_input(&store));
    }

    /// Called once, when the decode tells the size of the image.
    pub fn set_source_frame(&self, source: SourceFrame) {
        let _ = self.source.set(source);
    }

    pub(super) fn source_frame(&self) -> Option<&SourceFrame> {
        self.source.get()
    }

    /// `wb` is `nodes::wb::resolve` in mode `as_shot`, for the camera profile in use.
    pub fn set_as_shot_wb(&self, wb: WbResolved) {
        *self
            .as_shot_wb
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(wb);
    }

    pub(crate) fn as_shot_wb(&self) -> Option<WbResolved> {
        *self
            .as_shot_wb
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// EXIF make and model, known once the image is decoded.
    pub(crate) fn camera(&self) -> Option<(&str, &str)> {
        self.lens
            .get()
            .map(|(_, shot)| (shot.cam_maker.as_str(), shot.cam_model.as_str()))
    }

    /// O → V matrix, crop and the `paramsVersion` they belong to.
    ///
    /// # Errors
    /// `E_INVALID_STATE` before the image is decoded.
    pub fn view_map(&self) -> Result<([f32; 9], ViewCrop, u32), IpcError> {
        let source = self
            .source
            .get()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let store = self.store();
        let (o_to_v, crop) = geom_view_map(&store.get().geometry, source);
        Ok((o_to_v, crop, store.rev()))
    }

    pub(crate) fn preset_map(&self, params: &DevelopParams) -> Option<GeomMap> {
        let source = self.source.get()?;
        let lens = self.lens.get().and_then(|(db, shot)| {
            ImageLens::new(db.get(), shot.clone()).resolve(&params.lens, source.size)
        });
        Some(GeomMap::of_image(&params.geometry, source, lens))
    }

    pub(crate) fn preset(&self) -> MutexGuard<'_, Option<Active>> {
        self.preset.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn with_history<T>(&self, read: impl FnOnce(&History) -> T) -> T {
        if let Some(save) = &self.autosave {
            read(
                &save
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .doc
                    .history,
            )
        } else {
            read(&History::default())
        }
    }

    pub(crate) fn store(&self) -> MutexGuard<'_, ParamStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn mask_strokes(&self) -> MutexGuard<'_, BTreeMap<u32, ActiveStroke>> {
        self.strokes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn next_mask_op(&self) -> u32 {
        self.mask_op.fetch_add(1, Ordering::Relaxed)
    }

    /// The read-only code of the session, if it has one.
    pub(crate) fn writable(&self) -> Result<(), IpcError> {
        self.readonly
            .map_or(Ok(()), |code| Err(IpcError::new(code)))
    }

    /// Current `paramsVersion`.
    #[must_use]
    pub fn version(&self) -> u32 {
        self.store().rev()
    }

    fn frames(&self) -> MutexGuard<'_, Frames> {
        self.frames.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn pixels(&self) -> Option<&Pixels> {
        self.pixels.get()
    }

    /// A new `gen`.
    pub(super) fn next_generation(&self) -> u32 {
        self.frames().next()
    }

    /// `gen` of the frame of scheduler job `job`: the one `preset_preview` returned, or a new one.
    pub(super) fn generation_of(&self, job: u32) -> u32 {
        let mut frames = self.frames();
        match &frames.preview {
            Some(preview) if preview.job == job => preview.generation,
            _ => frames.next(),
        }
    }

    /// Params `job` renders; `None` if a newer job overtook it.
    pub(super) fn params_of(&self, job: &Job) -> Option<DevelopParams> {
        if !self.scheduler.is_latest(job.generation) {
            return None;
        }
        if let Some(preview) = &self.frames().preview
            && preview.job == job_id(job.generation)
        {
            return Some(preview.params.clone());
        }
        self.params_at(job.req.rev)
    }

    /// Place of a preview call among the others; take it before any slow work.
    pub(crate) fn preview_ticket(&self) -> u64 {
        let mut frames = self.frames();
        frames.ticket += 1;
        frames.ticket
    }

    /// Renders the params `build` makes, without touching those of the session (REQ-L01-18).
    /// Returns the `gen` of the frame, which never comes if a newer call or edit overtook this one.
    ///
    /// # Errors
    /// `E_INVALID_STATE` before the image is decoded; those of `build`.
    pub(crate) fn preview(
        &self,
        ticket: u64,
        build: impl FnOnce(&ParamStore) -> Result<DevelopParams, IpcError>,
    ) -> Result<u32, IpcError> {
        if self.source.get().is_none() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let store = self.store();
        if self.frames().ticket != ticket {
            return Ok(self.next_generation());
        }
        let params = build(&store)?;
        let (Roi { x, y, w, h }, level) = self.view();
        let shift = PREVIEW_LEVEL.saturating_sub(level);
        let roi = Roi {
            x: x >> shift,
            y: y >> shift,
            w: (x + w).div_ceil(1 << shift) - (x >> shift),
            h: (y + h).div_ceil(1 << shift) - (y >> shift),
        };
        // Held over the submit, so the render thread finds the preview of the job it takes.
        let mut frames = self.frames();
        let generation = frames.next();
        let job = self.scheduler.submit(RenderRequest {
            kind: RequestKind::Render,
            session_id: self.id.clone(),
            rev: store.rev(),
            roi,
            level: level.max(PREVIEW_LEVEL),
            quality: Quality::Interactive,
            first_dirty: None,
        });
        frames.preview = Some(Preview {
            job: job_id(job),
            generation,
            params,
        });
        Ok(generation)
    }

    /// Renders the params of the session again if a preview is showing.
    pub(crate) fn end_preview(&self, ticket: u64) {
        let store = self.store();
        let mut frames = self.frames();
        let showing = frames.ticket == ticket && frames.preview.take().is_some();
        drop(frames);
        if showing {
            self.submit_render(store.rev());
        }
    }

    /// Params of revision `rev`, as the renderer needs them; `None` once a patch superseded it
    /// (REQ-P02-14). Every new revision submits its own render under the same lock.
    fn params_at(&self, rev: u32) -> Option<DevelopParams> {
        let store = self.store();
        (store.rev() == rev).then(|| store.get().clone())
    }

    /// Sparse params with the version they belong to.
    #[must_use]
    pub fn params(&self) -> GetParamsResp {
        let store = self.store();
        GetParamsResp {
            params: ParamsJson(store.get().to_sparse_json(store.kind())),
            params_version: store.rev(),
            source_kind: store.kind(),
        }
    }

    fn guard(&self) -> MutexGuard<'_, GuardSession> {
        self.guard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Install measurements from the current render. Late measurements are discarded.
    #[must_use]
    pub fn update_guard(
        &self,
        version: u32,
        context: ResolvedContext,
        inputs: &GuardInputs,
    ) -> bool {
        let store = self.store();
        if store.rev() != version || self.closed.is_cancelled() {
            return false;
        }
        let mut guard = self.guard();
        let (warnings, state) = DefaultGuardrailEngine.evaluate(inputs, &context, &guard.state);
        guard.state = state;
        if guard.observation.as_ref().is_some_and(|old| {
            old.version == version
                && old.context == context
                && old.warnings == warnings
                && old.faces.len() == inputs.faces.len()
                && old.faces.iter().zip(&inputs.faces).all(|(a, b)| {
                    a.face_id == b.face_id
                        && a.skin == b.skin
                        && a.features == b.features
                        && a.liquify == b.liquify
                        && a.skin_line_dev_deg == b.skin_line_dev_deg
                })
        }) {
            return true;
        }
        guard.observation = Some(Arc::new(GuardObservation {
            version,
            context,
            faces: inputs.faces.clone(),
            warnings,
        }));
        guard.preview = None;
        true
    }

    fn guard_observation(&self, store: &ParamStore) -> Option<Arc<GuardObservation>> {
        let guard = self.guard();
        guard
            .observation
            .as_ref()
            .filter(|current| current.version == store.rev() && !self.closed.is_cancelled())
            .cloned()
    }

    /// Warnings for the current revision, with unavailable reductions and line protection removed.
    #[must_use]
    pub fn guard_warnings(&self, measurements: &ActionMeasurements<'_>) -> Vec<Warning> {
        let (observation, layers) = {
            let store = self.store();
            let Some(observation) = self.guard_observation(&store) else {
                return Vec::new();
            };
            (observation, store.get().retouch.layers.clone())
        };
        let measurements = ActionMeasurements {
            observed: &observation.faces,
            ..*measurements
        };
        let mut warnings = observation.warnings.clone();
        for warning in &mut warnings {
            for action in [Action::ReduceToLimit, Action::ProtectLines] {
                if warning.actions.contains(&action)
                    && plan_action(
                        &layers,
                        warning,
                        action,
                        &observation.context,
                        &measurements,
                    )
                    .is_none()
                {
                    warning.actions.retain(|&offered| offered != action);
                }
            }
        }
        if self
            .guard_observation(&self.store())
            .is_some_and(|current| Arc::ptr_eq(&current, &observation))
        {
            warnings
        } else {
            Vec::new()
        }
    }

    /// Changes of the pending preview; empty without one.
    pub(crate) fn guard_preview_diff(&self) -> Vec<ActionDiff> {
        self.guard()
            .preview
            .as_ref()
            .map_or_else(Vec::new, |p| p.plan.diff.clone())
    }

    fn stored_context_id(&self) -> Option<String> {
        self.stored_context()
            .and_then(|(is_new, id)| (!is_new).then_some(id).flatten())
    }

    /// The context of `meta.context_id`, or `none`.
    pub(crate) fn guard_context(&self) -> ResolvedContext {
        resolve_context(self.stored_context_id().as_deref())
    }

    /// Warnings, bars and context of the current version; empty while it is not measured.
    #[must_use]
    pub fn guard_list(&self) -> GuardListResp {
        let observation = self.guard_observation(&self.store());
        let Some(observation) = observation else {
            return GuardListResp {
                warnings: Vec::new(),
                meter: Vec::new(),
                context: self.guard_context().into(),
            };
        };
        let warnings = self.guard_warnings(&ActionMeasurements::default());
        GuardListResp {
            warnings: warnings.iter().map(Into::into).collect(),
            meter: observation
                .faces
                .iter()
                .map(|face| {
                    let (bars, plastic) = meter_for_face(face, &observation.context);
                    GuardMeter {
                        face_id: face.face_id.clone(),
                        bars: bars.into(),
                        plastic,
                    }
                })
                .collect(),
            context: observation.context.clone().into(),
        }
    }

    /// Evaluates the measures of `version` and sends `dev://guard-changed` and `-meter`.
    pub(crate) fn refresh_guard(&self, version: u32, inputs: &GuardInputs) {
        if !self.update_guard(version, self.guard_context(), inputs) {
            return;
        }
        let Some(sink) = self.guard_sink.get() else {
            return;
        };
        let list = self.guard_list();
        let changed = {
            let mut guard = self.guard();
            let changed = guard.sent != list.warnings;
            guard.sent.clone_from(&list.warnings);
            changed
        };
        if changed {
            tracing::debug!(count = list.warnings.len(), "guard warnings changed");
            let mut event = DevGuardChanged {
                session_id: self.id.clone(),
                params_version: version,
                warnings: list.warnings,
            };
            fit(&mut event, |e| {
                e.warnings.pop();
            });
            sink(GuardEvent::Changed(event));
        }
        for meter in list.meter {
            sink(GuardEvent::Meter(DevGuardMeter {
                session_id: self.id.clone(),
                params_version: version,
                face_id: meter.face_id,
                bars: meter.bars,
                plastic: meter.plastic,
            }));
        }
    }

    /// Keeps the report of a committed automatic edit and sends `dev://guard-limit`.
    pub(crate) fn report_limit(&self, version: u32, report: LimitReport) {
        if report.items.is_empty() {
            return;
        }
        let id = format!("limit-{}-{}", self.id, self.next_mask_op());
        let context_id = self.stored_context_id();
        tracing::debug!(count = report.items.len(), "parameters limited");
        let wire = GuardLimitReport::from(&report);
        self.guard().limit = Some(PendingLimit {
            id: id.clone(),
            version,
            context_id,
            items: report.items,
        });
        if let Some(sink) = self.guard_sink.get() {
            let mut event = DevGuardLimit {
                session_id: self.id.clone(),
                params_version: version,
                report_id: id,
                report: wire,
            };
            fit(&mut event, |e| {
                e.report.items.pop();
            });
            sink(GuardEvent::Limit(event));
        }
    }

    /// Writes the requested values of report `report_id` as one History step.
    ///
    /// # Errors
    /// `E_INVALID_STATE` once the report, its version or its context is out of date, or it was
    /// applied; the read-only code of the session.
    pub fn guard_apply_full(&self, report_id: &str) -> Result<ParamsVersion, IpcError> {
        let invalid = || IpcError::new(ErrorCode::InvalidState);
        let context_id = self.stored_context_id();
        self.change(|store| {
            let items = {
                let guard = self.guard();
                guard
                    .limit
                    .as_ref()
                    .filter(|p| {
                        p.id == report_id
                            && p.version == store.rev()
                            && p.context_id == context_id
                            && !self.closed.is_cancelled()
                    })
                    .map(|p| p.items.clone())
                    .ok_or_else(invalid)?
            };
            let mut root = json!({"retouch": {"layers": store.get().retouch.layers}});
            for item in &items {
                let value = root.pointer_mut(&item.path).ok_or_else(invalid)?;
                *value = if value.is_boolean() {
                    json!(item.requested != 0)
                } else {
                    json!(item.requested)
                };
            }
            let change = store.apply_merge_patch(
                &root,
                Some("common.history.guard_apply_full".to_owned()),
                Some(format!("guard:{report_id}")),
                ChangeSource::Ui,
            )?;
            self.guard().limit = None;
            Ok::<_, IpcError>(change)
        })
    }

    /// Preview the complete action, running candidate measurements outside the edit lock.
    ///
    /// # Errors
    /// Rejects unsupported actions and warnings or measurements that are no longer current.
    pub fn preview_guard_action(
        &self,
        rule: Rule,
        face_id: Option<&str>,
        action: Action,
        measurements: &ActionMeasurements<'_>,
    ) -> Result<GuardActionPreview, IpcError> {
        guard_label(action)?;
        let invalid = || IpcError::new(ErrorCode::InvalidState);
        let (observation, layers) = {
            let store = self.store();
            (
                self.guard_observation(&store).ok_or_else(invalid)?,
                store.get().retouch.layers.clone(),
            )
        };
        let warning = observation
            .warnings
            .iter()
            .find(|w| w.rule == rule && w.face_id.as_deref() == face_id)
            .ok_or_else(invalid)?;
        if !warning.actions.contains(&action) {
            return Err(IpcError::new(ErrorCode::InvalidArg));
        }
        let measurements = ActionMeasurements {
            observed: &observation.faces,
            ..*measurements
        };
        let plan = plan_action(
            &layers,
            warning,
            action,
            &observation.context,
            &measurements,
        )
        .ok_or_else(invalid)?;

        let store = self.store();
        let mut guard = self.guard();
        if store.rev() != observation.version
            || self.closed.is_cancelled()
            || !guard
                .observation
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &observation))
        {
            return Err(invalid());
        }
        let diff = plan.diff.clone();
        guard.preview = Some(GuardPreview {
            rule,
            face_id: face_id.map(str::to_owned),
            action,
            plan,
        });
        Ok(GuardActionPreview {
            diff,
            params_version: store.rev(),
        })
    }

    /// Apply the exact preview through the normal History and autosave path.
    ///
    /// # Errors
    /// Rejects a stale or absent preview and propagates edit validation or read-only errors.
    pub fn commit_guard_action(
        &self,
        rule: Rule,
        face_id: Option<&str>,
        action: Action,
        expected_version: u32,
    ) -> Result<ParamsVersion, IpcError> {
        let label = guard_label(action)?;
        self.change(|store| {
            let plan = {
                let invalid = || IpcError::new(ErrorCode::InvalidState);
                let mut guard = self.guard();
                if store.rev() != expected_version
                    || self.closed.is_cancelled()
                    || guard
                        .observation
                        .as_ref()
                        .is_none_or(|o| o.version != expected_version)
                    || !guard.preview.as_ref().is_some_and(|p| {
                        p.rule == rule && p.face_id.as_deref() == face_id && p.action == action
                    })
                {
                    return Err(invalid());
                }
                guard.preview.take().ok_or_else(invalid)?.plan
            };
            store
                .apply_merge_patch(
                    &json!({"retouch": {"layers": plan.layers}}),
                    Some(label.to_owned()),
                    Some(format!("guard:{expected_version}")),
                    ChangeSource::Ui,
                )
                .map_err(IpcError::from)
        })
    }

    /// Hide the currently visible warning at its measured severity for this session.
    ///
    /// # Errors
    /// Returns `E_INVALID_STATE` when the warning is no longer current.
    pub fn dismiss_guard(&self, rule: Rule, face_id: Option<&str>) -> Result<(), IpcError> {
        let store = self.store();
        let mut guard = self.guard();
        let invalid = || IpcError::new(ErrorCode::InvalidState);
        let observation = guard
            .observation
            .as_ref()
            .filter(|current| current.version == store.rev() && !self.closed.is_cancelled())
            .ok_or_else(invalid)?;
        if !observation.warnings.iter().any(|w| {
            w.rule == rule
                && w.face_id.as_deref() == face_id
                && w.actions.contains(&Action::Dismiss)
        }) {
            return Err(invalid());
        }
        dismiss_active(&mut guard.state, rule, face_id).ok_or_else(invalid)?;
        if let Some(observation) = &mut guard.observation {
            Arc::make_mut(observation)
                .warnings
                .retain(|w| w.rule != rule || w.face_id.as_deref() != face_id);
        }
        if guard
            .preview
            .as_ref()
            .is_some_and(|p| p.rule == rule && p.face_id.as_deref() == face_id)
        {
            guard.preview = None;
        }
        Ok(())
    }

    /// Applies a user patch (REQ-P02-06).
    ///
    /// # Errors
    /// `E_INVALID_ARG` for the first bad path (REQ-P02-07), or the read-only code of the session;
    /// nothing changes then.
    pub fn set_params(
        &self,
        patch: &Value,
        label: Option<String>,
        coalesce_key: Option<String>,
    ) -> Result<ParamsVersion, IpcError> {
        self.change(|store| store.apply_merge_patch(patch, label, coalesce_key, ChangeSource::Ui))
    }

    /// Puts `scope` back to default (REQ-P02-08).
    ///
    /// # Errors
    /// `E_INVALID_ARG` if the path does not exist, or the read-only code of the session.
    pub fn reset_params(&self, scope: &ResetScope) -> Result<ParamsVersion, IpcError> {
        self.change(|store| store.reset(scope))
    }

    /// Updates only the `ai` reference of an existing mask after automatic regeneration
    /// (REQ-M05-10): preserves user components/adjustments, skips History, and defers disk write
    /// until the next save. Returns `Ok(None)` if the mask was deleted or its `ai` ref changed.
    ///
    /// # Errors
    /// `E_CANCELLED` if cancelled/closed, or `E_INVALID_ARG` if the resulting mask fails validation.
    pub(crate) fn refresh_ai_ref(
        &self,
        mask_id: &str,
        expected_ai: &Value,
        new_ai: &Value,
        cancel: &CancellationToken,
    ) -> Result<Option<u32>, IpcError> {
        let mut store = self.store();
        if cancel.is_cancelled() || self.closed.is_cancelled() {
            return Err(IpcError::new(ErrorCode::Cancelled));
        }
        let current = store.get();
        let Some(at) = current.masks.iter().position(|m| m["id"] == mask_id) else {
            return Ok(None);
        };
        if &current.masks[at]["ai"] != expected_ai {
            return Ok(None);
        }
        if expected_ai == new_ai {
            return Ok(Some(store.rev()));
        }
        let mut next = current.clone();
        next.masks[at]["ai"] = new_ai.clone();
        serde_json::from_value::<literaw_core::params::mask::Mask>(next.masks[at].clone())
            .map_err(|_| IpcError::new(ErrorCode::InvalidArg))?
            .validate()
            .map_err(|_| IpcError::new(ErrorCode::InvalidArg))?;
        let change = store
            .replace_all(next.clone(), ChangeSource::Auto)
            .map_err(IpcError::from)?;
        if self.readonly.is_none()
            && let Some(autosave) = &self.autosave
        {
            let mut autosave = autosave.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(slot) = autosave
                .doc
                .params
                .masks
                .iter_mut()
                .find(|m| m["id"] == mask_id && &m["ai"] == expected_ai)
            {
                slot["ai"] = new_ai.clone();
            }
        }
        if let Some(change) = change {
            self.publish_change(&store, change.rev, change.source);
        }
        Ok(Some(store.rev()))
    }

    /// Runs `edit` and publishes what it changed: History, `dev://params-changed`, render.
    pub(crate) fn change<E>(
        &self,
        edit: impl FnOnce(&mut ParamStore) -> Result<Option<ParamChange>, E>,
    ) -> Result<ParamsVersion, IpcError>
    where
        IpcError: From<E>,
    {
        Ok(self.change_entry(edit)?.0)
    }

    /// [`Self::change`] that also returns the id of the History entry it recorded.
    fn change_entry<E>(
        &self,
        edit: impl FnOnce(&mut ParamStore) -> Result<Option<ParamChange>, E>,
    ) -> Result<(ParamsVersion, Option<u32>), IpcError>
    where
        IpcError: From<E>,
    {
        if let Some(code) = self.readonly {
            return Err(IpcError::new(code));
        }
        let mut store = self.store();
        let mut entry = None;
        if let Some(change) = edit(&mut store)? {
            let (version, source) = (change.rev, change.source);
            if source != ChangeSource::Preset {
                let mut cache = self.preset();
                if !cache.as_ref().is_some_and(|a| a.keep_pending(&change)) {
                    *cache = None;
                }
            }
            if let Some(auto_sync) = self.auto_sync.get().and_then(Weak::upgrade) {
                auto_sync.record(&self.image_id, store.kind(), &change);
            }
            if self.history.send(change).is_err() {
                tracing::warn!(session = %self.id, "history is gone, change not recorded");
            }
            if let Some(autosave) = &self.autosave {
                autosave
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .save();
            }
            entry = self.with_history(|h| h.entries.back().map(|e| e.i));
            if source == ChangeSource::Preset
                && let Some(active) = self.preset().as_mut()
            {
                self.with_history(|h| active.after_record(h));
            }
            self.publish_change(&store, version, source);
        }
        let version = ParamsVersion {
            params_version: store.rev(),
        };
        Ok((version, entry.map(|i| u32::try_from(i).unwrap_or(u32::MAX))))
    }

    /// Commits `next`, built from `base` while the context was `stored`, as one entry.
    pub(crate) fn commit_context(
        &self,
        base: &ParamStore,
        stored: &(bool, Option<String>),
        next: &DevelopParams,
        context_id: &str,
    ) -> Result<ContextCommit, IpcError> {
        let mut stale = false;
        let (_, entry) = self.change_entry(|store| {
            stale = store.rev() != base.rev() || self.stored_context().as_ref() != Some(stored);
            if stale {
                return Ok(None);
            }
            let mut change = store.replace_all(next.clone(), ChangeSource::Auto)?;
            if let Some(change) = &mut change {
                change.label = Some("common.history.context_apply".to_owned());
                change.label_params = Some(
                    [("context_id".to_owned(), json!(context_id))]
                        .into_iter()
                        .collect(),
                );
                change.coalesce_key = Some(format!("context:{}", self.next_mask_op()));
            }
            Ok::<_, IpcError>(change)
        })?;
        Ok(if stale {
            ContextCommit::Stale
        } else {
            ContextCommit::Done(entry)
        })
    }

    /// `store` with the automatic layers `ret_apply_auto` makes for `context` (level 1–3), at the
    /// smoothing of the context. Runs that command's transaction on a detached session, so this
    /// session, its History and its sidecar stay as they are.
    pub(crate) fn with_auto_retouch(
        &self,
        store: ParamStore,
        faces: &[Face],
        context: &ResolvedContext,
    ) -> Result<ParamStore, IpcError> {
        let invalid = || IpcError::new(ErrorCode::InvalidState);
        let level = match context.retouch_level {
            1 => SkinLevel::Light,
            2 => SkinLevel::Natural,
            3 => SkinLevel::Studio,
            _ => return Err(invalid()),
        };
        let backend = self.skin_backend().ok_or_else(invalid)?;
        let (history, _recorded) = channel();
        let detached = Self::new(
            self.id.clone(),
            self.image_id.clone(),
            store,
            self.view(),
            history,
            |_| {},
        );
        // Not `set_skin_backend`: that starts a thread to measure the metrics.
        let _ = detached.skin.backend.set((backend, channel().0));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // R06 clamps to 0..=70
        let smoothing = context.smoothing_pct as u8;
        // No `skinTone`: an automatic source never picks or changes a skin tone (REQ-R03-14).
        let applied = detached.retouch_apply_auto(faces, level, None, Some(smoothing), context)?;
        if applied.layer_ids.is_empty() {
            return Err(IpcError::new(ErrorCode::NoFace));
        }
        let store = detached.store().clone();
        Ok(store)
    }

    pub(crate) fn stored_context(&self) -> Option<(bool, Option<String>)> {
        let autosave = self
            .autosave
            .as_ref()?
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Some((
            autosave.context_is_new,
            autosave.doc.meta.context_id.clone(),
        ))
    }

    pub(crate) fn select_context(
        &self,
        image: &Path,
        source: &SourceInfo,
        context: Option<&str>,
    ) -> Result<(), IpcError> {
        self.writable()?;
        let _store = self.store();
        let mut autosave = self
            .autosave
            .as_ref()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.image_path() != Some(image)
            || autosave.doc.source.fast_hash != source.fast_hash
            || autosave.doc.source.size != source.size
        {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let previous = std::mem::replace(
            &mut autosave.doc.meta.context_id,
            context.map(str::to_owned),
        );
        if let Err(error) = autosave.submit() {
            autosave.doc.meta.context_id = previous;
            return Err(IpcError::new(sidecar_code(&error)));
        }
        if let Err(error) = autosave.writer.flush(image, FLUSH_TIMEOUT) {
            autosave.doc.meta.context_id = previous;
            // Replace the failed pending write before the autosave writer retries it.
            if let Err(restore) = autosave.submit() {
                tracing::error!(error = %restore, "sidecar not serialized");
            }
            return Err(IpcError::new(sidecar_code(&error)));
        }
        autosave.context_is_new = false;
        if previous != autosave.doc.meta.context_id {
            let mut guard = self.guard();
            guard.observation = None;
            guard.preview = None;
            guard.limit = None;
            self.skin.changed();
        }
        Ok(())
    }

    pub(crate) fn batch_params(&self) -> Result<(DevelopParams, SourceKind), IpcError> {
        if let Some(code) = self.readonly {
            return Err(IpcError::new(code));
        }
        let store = self.store();
        Ok((store.get().clone(), store.kind()))
    }

    // Hold the store lock from validation through the write so autosave cannot replace the batch
    // with stale params. Publish the one committed revision through the usual scheduler.
    pub(crate) fn apply_batch(&self, patch: Vec<PatchOp>, batch_id: &str) -> Result<(), IpcError> {
        self.write_batch_change(ChangeSource::Ui, |doc| {
            doc.apply_history_batch(patch, batch_id)
                .map_err(|err| IpcError::new(sidecar_code(&err)))?;
            Ok(UndoBatchOutcome::Restored)
        })?;
        Ok(())
    }

    pub(crate) fn undo_batch(&self, batch_id: &str) -> Result<UndoBatchOutcome, IpcError> {
        self.write_batch_change(ChangeSource::Undo, |doc| {
            let Some(last_batch) = doc.meta.last_batch_id.as_deref() else {
                return Ok(UndoBatchOutcome::NotInBatch);
            };
            if last_batch != batch_id || applied_batch_id(doc) != Some(batch_id) {
                return Ok(UndoBatchOutcome::EditedAfterBatch);
            }
            match doc.undo() {
                Ok(true) => {
                    doc.meta.last_batch_id = applied_batch_id(doc).map(str::to_owned);
                    Ok(UndoBatchOutcome::Restored)
                }
                Ok(false) | Err(SnapshotError::Patch(PatchError::OldMismatch(_))) => {
                    Ok(UndoBatchOutcome::EditedAfterBatch)
                }
                Err(_) => Err(IpcError::new(ErrorCode::SidecarCorrupt)),
            }
        })
    }

    fn write_batch_change(
        &self,
        source: ChangeSource,
        edit: impl FnOnce(&mut SidecarDoc) -> Result<UndoBatchOutcome, IpcError>,
    ) -> Result<UndoBatchOutcome, IpcError> {
        if let Some(code) = self.readonly {
            return Err(IpcError::new(code));
        }
        let image = self
            .image_path()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let autosave = self
            .autosave
            .as_ref()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let mut store = self.store();
        let mut autosave = autosave.lock().unwrap_or_else(PoisonError::into_inner);
        let mut doc = autosave.doc.clone();
        let map_error = |err| IpcError::new(sidecar_code(&err));
        let outcome = edit(&mut doc)?;
        if outcome != UndoBatchOutcome::Restored {
            return Ok(outcome);
        }
        let mut next = store.clone();
        let change = next.replace_all(doc.params.clone(), source)?;
        if change.is_none() && source == ChangeSource::Ui {
            return Ok(outcome);
        }
        let history = std::mem::take(&mut doc.history);
        // REQ-P13-41/-42 persist History in the same write as params and meta.
        doc.history = history.persisted_history(history_persist().max(1));
        let mut bytes = doc
            .to_value()
            .and_then(|value| Ok(serde_json::to_vec_pretty(&value)?))
            .map_err(map_error)?;
        doc.history = history;
        bytes.push(b'\n');
        autosave
            .writer
            .submit(image, Arc::new(bytes), WritePolicy::Autosave);
        if let Err(error) = autosave.writer.flush(image, FLUSH_TIMEOUT) {
            // Restore the current session bytes before the writer retries the rejected patch.
            autosave.save();
            return Err(map_error(error));
        }
        *store = next;
        autosave.doc = doc;
        autosave.notify_history();
        drop(autosave);
        *self.preset() = None;
        if let Some(change) = change {
            self.publish_change(&store, change.rev, change.source);
        }
        Ok(outcome)
    }

    fn publish_change(&self, store: &ParamStore, version: u32, source: ChangeSource) {
        self.skin.invalidate_retouch(&self.id, store.get());
        {
            let mut guard = self.guard();
            guard.observation = None;
            guard.preview = None;
        }
        (self.emit)(DevParamsChanged {
            session_id: self.id.clone(),
            version,
            source,
        });
        let mut frames = self.frames();
        frames.ticket += 1;
        frames.preview = None;
        drop(frames);
        if let Some(watch) = self.mask_watch.get() {
            watch.publish(&self.id, version, store.get());
        }
        self.skin.changed();
        self.submit_render(version);
        self.compare().update(&self.compare_input(store));
    }

    /// Renders the current params again, e.g. after the GPU changed.
    pub fn request_rerender(&self) {
        let store = self.store();
        self.submit_render(store.rev());
    }

    /// Interactive render now, settled one later.
    fn submit_render(&self, rev: u32) {
        self.scheduler
            .on_patch(self.settled_request(rev), Instant::now());
    }

    fn settled_request(&self, rev: u32) -> RenderRequest {
        let (roi, level) = self.view();
        RenderRequest {
            kind: RequestKind::Render,
            session_id: self.id.clone(),
            rev,
            roi,
            level,
            quality: Quality::Settled,
            first_dirty: None,
        }
    }
}

impl Drop for EditSession {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}

/// Scheduler generation as `dev://render-state` carries it.
fn job_id(generation: u64) -> u32 {
    u32::try_from(generation).unwrap_or(u32::MAX)
}

fn applied_batch_id(doc: &SidecarDoc) -> Option<&str> {
    doc.history
        .head()
        .checked_sub(1)
        .and_then(|idx| doc.history.entries.get(idx))
        .and_then(|entry| entry.batch_id.as_deref())
}

/// Result of rendering one frame, carrying metadata for `dev://render-state`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RenderOutcome {
    /// `true` when N17 clamped out-of-source samples on this frame (REQ-P10-14, CHG-0060).
    pub out_of_bounds: bool,
}

/// Fires the settle timer if due, then renders at most one job, waiting up to `max_wait` (less if
/// the timer is due sooner). Emits `rendering`/`refining` at the start and `idle` when the frame
/// is still the latest; a superseded one emits nothing more.
///
/// # Errors
/// Any [`ExecError`] from `render` except `Cancelled`.
pub fn render_step(
    session_id: &str,
    scheduler: &RenderScheduler,
    now: Instant,
    max_wait: Duration,
    render: impl FnOnce(&Job) -> Result<RenderOutcome, ExecError>,
    mut emit: impl FnMut(DevRenderState),
) -> Result<(), ExecError> {
    scheduler.poll_settle(now);
    let wait = scheduler.settle_deadline().map_or(max_wait, |at| {
        max_wait.min(at.saturating_duration_since(now))
    });
    let Some(job) = scheduler.next(wait) else {
        return Ok(());
    };
    let (state, quality) = match job.req.quality {
        Quality::Interactive => (RenderPhase::Rendering, RenderQuality::Interactive),
        // Export does not go through the preview scheduler.
        Quality::Settled | Quality::Export => (RenderPhase::Refining, RenderQuality::Settled),
    };
    let mut event = DevRenderState {
        session_id: session_id.to_owned(),
        state,
        quality,
        generation: job_id(job.generation),
        version: job.req.rev,
        ms: 0,
        out_of_bounds: scheduler.out_of_bounds(),
    };
    emit(event.clone());
    let started = Instant::now();
    let out = render(&job);
    if matches!(out, Err(ExecError::Cancelled)) {
        return Ok(());
    }
    // A failed render also returns to idle, so the UI does not stay busy.
    if scheduler.is_latest(job.generation) {
        if let Ok(outcome) = &out {
            event.out_of_bounds =
                scheduler.record_out_of_bounds(job.req.quality, outcome.out_of_bounds);
        }
        event.state = RenderPhase::Idle;
        event.ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        emit(event);
    }
    out.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(rev: u32) -> RenderRequest {
        RenderRequest {
            kind: RequestKind::Render,
            session_id: "s".into(),
            rev,
            roi: Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            level: 1,
            quality: Quality::Settled,
            first_dirty: None,
        }
    }

    fn step(
        s: &RenderScheduler,
        now: Instant,
        render: impl FnOnce(&Job) -> Result<RenderOutcome, ExecError>,
    ) -> Vec<(RenderPhase, RenderQuality, u32)> {
        let mut seen = Vec::new();
        let _ = render_step("s", s, now, Duration::ZERO, render, |e| {
            seen.push((e.state, e.quality, e.version));
        });
        seen
    }

    // TC-UNIT-PIPE-012: `dev://render-state` reports interactive frames while patches arrive and a
    // settled one 120 ms after the last patch (fake clock).
    #[test]
    fn render_state_follows_the_settle_timer() {
        use RenderPhase::{Idle, Refining, Rendering};
        use RenderQuality::{Interactive, Settled};
        let s = RenderScheduler::new();
        let t0 = Instant::now();
        let mut last = t0;
        for r in 0..3 {
            last = t0 + Duration::from_millis(30) * r;
            s.on_patch(req(r), last);
            assert_eq!(
                step(&s, last, |_| Ok(RenderOutcome::default())),
                [(Rendering, Interactive, r), (Idle, Interactive, r)]
            );
        }
        let early = last + Duration::from_millis(119);
        assert!(step(&s, early, |_| Ok(RenderOutcome::default())).is_empty());
        assert_eq!(
            step(&s, last + Duration::from_millis(120), |_| Ok(
                RenderOutcome::default()
            )),
            [(Refining, Settled, 2), (Idle, Settled, 2)]
        );
    }

    // CHG-0060: only settled renders update `outOfBounds`; interactive renders keep the last settled value.
    #[test]
    fn render_state_out_of_bounds_tracks_settled_only() {
        let s = RenderScheduler::new();
        let t0 = Instant::now();
        let run = |now, oob| {
            let mut events = Vec::new();
            let _ = render_step(
                "s",
                &s,
                now,
                Duration::ZERO,
                |_| Ok(RenderOutcome { out_of_bounds: oob }),
                |e| events.push(e),
            );
            events
        };

        // Interactive render with out_of_bounds=true does not flip the flag from false.
        s.on_patch(req(1), t0);
        let interactive = run(t0, true);
        assert!(interactive.iter().all(|e| !e.out_of_bounds));
        assert!(!s.out_of_bounds());

        // Settled render sets out_of_bounds=true on its Idle event.
        let settled = run(t0 + Duration::from_millis(120), true);
        assert!(!settled[0].out_of_bounds);
        assert!(settled[1].out_of_bounds);
        assert!(s.out_of_bounds());

        // Next interactive render with out_of_bounds=false keeps the settled true.
        let t1 = t0 + Duration::from_millis(200);
        s.on_patch(req(2), t1);
        let interactive2 = run(t1, false);
        assert!(interactive2.iter().all(|e| e.out_of_bounds));

        // Next settled render with out_of_bounds=false clears it.
        let settled2 = run(t1 + Duration::from_millis(120), false);
        assert!(settled2[0].out_of_bounds);
        assert!(!settled2[1].out_of_bounds);
        assert!(!s.out_of_bounds());
    }

    #[test]
    fn superseded_render_stays_quiet_and_failed_render_goes_idle() {
        let s = RenderScheduler::new();
        s.submit(req(1));
        let seen = step(&s, Instant::now(), |_| {
            s.submit(req(2));
            Err(ExecError::Cancelled)
        });
        assert_eq!(seen.len(), 1);
        let seen = step(&s, Instant::now(), |_| Err(ExecError::Oom));
        assert_eq!(seen.last().map(|e| e.0), Some(RenderPhase::Idle));
    }
}
