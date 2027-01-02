//! SPEC-M04 (A03) and SPEC-M05 (A05) AI mask jobs and reference-only M01 edits.

use std::sync::Arc;

use literaw_ai::face::{AnalysisSource, Face, FaceId, FaceSet, RectN, match_faces};
use literaw_ai::parsing::{
    Capability, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError, PersonSegmenter,
};
use literaw_ai::runtime::ProviderClass;
use literaw_ai::service::fallback::{ChangeReason, RuntimeChanged};
use literaw_core::analysis::parsing::{PersonParsingPipeline, run_person_parsing};
use literaw_core::analysis::seg::{
    CLASSIC_SKY_IMPL_VERSION, SceneSegmentationPipeline, SegSchedule, SegTask, a05_cache_key,
    run_scene_segmentation,
};
use literaw_core::graph::{AiCachePort, NodeId, cache::ANALYSIS_LONG_EDGE, default_registry};
use literaw_core::mask::ai_ref::AI_MASK_JOB_KIND;
use literaw_core::params::DevelopParams;
use literaw_core::params::mask::{AiCapability, AiRef, Shape};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tauri::{AppHandle, Manager, Runtime, State};
use tokio_util::sync::CancellationToken;

use super::ai::ipc_error as ai_ipc_error;
use super::error::{ErrorCode, IpcError};
use super::events::{AiChangeReason, AiRuntimeChanged, emit_checked};
use super::guard::{ipc_guard, ipc_guard_with_request};
use super::jobs::{JobId, JobKind, JobRegistry};
use super::retouch_faces::{face_error_to_ipc, format_face_id, parse_face_id};
use super::version::SessionRegistry;
use crate::session::{edit_session::EditSession, scene_masks::SceneSegState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MaskAiTask {
    FaceParts,
    Person,
    Subject,
    Sky,
    Background,
}

impl MaskAiTask {
    const fn name(self) -> &'static str {
        match self {
            Self::FaceParts => "face_parts",
            Self::Person => "person",
            Self::Subject => "subject",
            Self::Sky => "sky",
            Self::Background => "background",
        }
    }

    const fn scene_task(self) -> Option<SegTask> {
        match self {
            Self::FaceParts => None,
            Self::Person => Some(SegTask::Person),
            Self::Subject | Self::Background => Some(SegTask::Subject),
            Self::Sky => Some(SegTask::Sky),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FaceRef {
    pub face_id: String,
    pub bbox_norm: [f32; 4],
}

#[derive(Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MaskAiOptions {
    pub classes: Option<Vec<String>>,
    pub face_ref: Option<FaceRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ParsingCapability {
    Full,
    Reduced,
    Basic,
    None,
}

impl From<Capability> for ParsingCapability {
    fn from(value: Capability) -> Self {
        match value {
            Capability::Full => Self::Full,
            Capability::Reduced => Self::Reduced,
            Capability::Basic => Self::Basic,
            Capability::None => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityReason {
    LicenseGate,
    ModelAbsent,
    Runtime,
}

#[derive(Clone, Serialize, Type)]
pub struct ParsingCapabilityInfo {
    pub capability: ParsingCapability,
    pub missing: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<CapabilityReason>,
}

impl ParsingCapabilityInfo {
    #[must_use]
    pub fn new(tier: Capability, reason: Option<CapabilityReason>) -> Self {
        let missing = classes()
            .filter(|&class| match tier {
                Capability::Full => false,
                Capability::Reduced => matches!(
                    class,
                    MaskClass::Hair | MaskClass::Clothes | MaskClass::Others
                ),
                Capability::Basic => matches!(
                    class,
                    MaskClass::BodySkin
                        | MaskClass::Neck
                        | MaskClass::Hair
                        | MaskClass::Clothes
                        | MaskClass::Others
                        | MaskClass::Person
                ),
                Capability::None => true,
            })
            .map(|class| class.as_snake_case().to_owned())
            .collect();
        Self {
            capability: tier.into(),
            missing,
            reason,
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MaskAiStarted {
    pub job_id: JobId,
}

/// Synchronous cache-hit payload of `mask_ai_generate` (`contracts/ipc-seg.md` §1).
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MaskAiReady {
    pub mask_id: String,
    pub params_version: u32,
    pub classes: Vec<String>,
    pub missing: Vec<String>,
    pub capability: ParsingCapability,
    pub low_confidence: bool,
    pub suggestion: bool,
}

/// Two-form return of `mask_ai_generate`: synchronous on cache hit, `{jobId}` on cache miss.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(untagged)]
pub enum MaskAiResult {
    Cached(MaskAiReady),
    Job(MaskAiStarted),
}

/// Local A01/A02 input and A03 cache for one open image (SPEC-M04).
pub struct ParsingInput {
    pub source: Arc<dyn AnalysisSource>,
    pub faces: Arc<FaceSet>,
    pub pipeline: Arc<PersonParsingPipeline>,
    pub cache: Arc<dyn AiCachePort>,
}

type LoadInput =
    dyn Fn(&EditSession, &CancellationToken) -> Result<ParsingInput, IpcError> + Send + Sync;

/// Managed by a host that enables person_parsing and supplies its local analysis worker.
pub struct ParsingState {
    pub capability: ParsingCapabilityInfo,
    pub load_input: Arc<LoadInput>,
}

/// Local A01/A02 input, optional gate-approved Segmenter, and A05 cache for one open image (SPEC-M05).
pub struct SceneSegInput {
    pub source: Arc<dyn AnalysisSource>,
    /// `None` when A02 has not run / failed; `Some(faces)` when A02 succeeded (may be empty).
    pub faces: Option<Arc<FaceSet>>,
    /// Gate-approved `PersonSegmenter` + version string, or `None` when unavailable.
    pub segmenter: Option<(Arc<dyn PersonSegmenter>, String)>,
    pub cache: Arc<dyn AiCachePort>,
    /// Optional A01 `ctx_hash` for synchronous cache-hit lookup before spawning a background job.
    pub ctx_hash: Option<[u8; 32]>,
}

/// Converts M02's [`RuntimeChanged`] fallback notification into the typed `ai://runtime-changed`
/// IPC event (`contracts/ipc-seg.md` §2).
#[must_use]
pub fn runtime_changed_event(change: &RuntimeChanged) -> AiRuntimeChanged {
    AiRuntimeChanged {
        provider: match change.provider {
            ProviderClass::Gpu => "directml".to_owned(),
            ProviderClass::Cpu => "cpu".to_owned(),
        },
        adapter_name: None,
        reason: match change.reason {
            ChangeReason::CpuFallback => AiChangeReason::CpuFallback,
            ChangeReason::DeviceLost => AiChangeReason::DeviceLost,
        },
        model_id: Some(change.model_id.clone()),
    }
}

fn classes() -> impl Iterator<Item = MaskClass> {
    (1..MaskClass::Protect.as_u8()).map_while(MaskClass::from_u8)
}

fn is_single_person_class(options: &MaskAiOptions) -> bool {
    options
        .classes
        .as_deref()
        .is_some_and(|list| list.len() == 1 && list[0] == "person")
}

fn selected_classes(task: MaskAiTask, options: &MaskAiOptions) -> Result<Vec<MaskClass>, IpcError> {
    let Some(names) = &options.classes else {
        return Ok(vec![match task {
            MaskAiTask::Person => MaskClass::Person,
            MaskAiTask::FaceParts => MaskClass::FaceSkin,
            MaskAiTask::Subject | MaskAiTask::Background => MaskClass::Subject,
            MaskAiTask::Sky => MaskClass::Sky,
        }]);
    };
    let invalid = || IpcError::new(ErrorCode::InvalidArg).with_param("path", "/options/classes");
    if names.len() > 16 {
        return Err(invalid());
    }
    let mut selected = Vec::with_capacity(names.len());
    for name in names {
        // AC-M04-11 uses the group name. Persist the canonical plane names.
        if name == "lips" {
            for class in [MaskClass::LipUpper, MaskClass::LipLower] {
                if !selected.contains(&class) {
                    selected.push(class);
                }
            }
        } else {
            let class = classes()
                .find(|class| class.as_snake_case() == name)
                .ok_or_else(invalid)?;
            if !selected.contains(&class) {
                selected.push(class);
            }
        }
    }
    if selected.len() > 16 {
        return Err(invalid());
    }
    Ok(selected)
}

fn validate_scene_options(task: MaskAiTask, options: &MaskAiOptions) -> Result<SegTask, IpcError> {
    let seg_task = task
        .scene_task()
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidArg).with_param("path", "/task"))?;
    if options.face_ref.is_some() {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "/options/faceRef"));
    }
    if let Some(names) = &options.classes {
        let expected = seg_class(seg_task).as_snake_case();
        if names.len() != 1 || names[0] != expected {
            return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "/options/classes"));
        }
    }
    Ok(seg_task)
}

const fn seg_class(task: SegTask) -> MaskClass {
    match task {
        SegTask::Person => MaskClass::Person,
        SegTask::Subject => MaskClass::Subject,
        SegTask::Sky => MaskClass::Sky,
    }
}

const fn seg_task_name(task: SegTask) -> &'static str {
    match task {
        SegTask::Person => "person",
        SegTask::Subject => "subject",
        SegTask::Sky => "sky",
    }
}

const fn seg_stage_name(task: SegTask) -> &'static str {
    seg_task_name(task)
}

const fn scene_name_key(task: MaskAiTask) -> Option<&'static str> {
    match task {
        MaskAiTask::Sky => Some("edit.mask.sky.label"),
        MaskAiTask::Subject => Some("edit.mask.subject.label"),
        MaskAiTask::Background => Some("edit.mask.background.label"),
        MaskAiTask::FaceParts | MaskAiTask::Person => None,
    }
}

fn scene_models(
    segmenter: Option<&(Arc<dyn PersonSegmenter>, String)>,
    task: SegTask,
) -> Vec<String> {
    segmenter
        .into_iter()
        .filter(|_| task != SegTask::Sky)
        .map(|(model, version)| format!("{}@{version}", model.model_id()))
        .collect()
}

fn scene_parse_error(error: &ParseError) -> IpcError {
    match error {
        ParseError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        ParseError::NoFace => IpcError::new(ErrorCode::NoFace),
        ParseError::Ai(ai_err) => ai_ipc_error(ai_err, ""),
        ParseError::BadCache(_) => {
            IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime")
        }
    }
}

fn scene_plane_suggestion(task: SegTask, plane: &MaskPlane) -> bool {
    match task {
        SegTask::Subject => plane.source == MaskSource::Classic || plane.low_confidence,
        SegTask::Sky | SegTask::Person => plane.low_confidence,
    }
}

fn scene_ai_ref(seg_task: SegTask, set: &MaskSet) -> Result<(AiRef, bool, bool), IpcError> {
    let class = seg_class(seg_task);
    let plane = set
        .plane(class, None)
        .ok_or_else(|| IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"))?;
    let model = if plane.source == MaskSource::Classic {
        format!("classic@{CLASSIC_SKY_IMPL_VERSION}")
    } else {
        set.models
            .first()
            .cloned()
            .ok_or_else(|| IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"))?
    };
    let capability = match set.capability {
        Capability::Full => AiCapability::Full,
        Capability::Reduced | Capability::Basic => AiCapability::Lite,
        Capability::None => {
            return Err(IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"));
        }
    };
    let reference = AiRef {
        task: seg_task_name(seg_task).to_owned(),
        classes: vec![class.as_snake_case().to_owned()],
        model,
        capability: Some(capability),
        maskset_hash: Some(maskset_hash(set)?),
    };
    let suggestion = scene_plane_suggestion(seg_task, &plane);
    Ok((reference, plane.low_confidence, suggestion))
}

pub(crate) fn lookup_cached_scene(
    input: &SceneSegInput,
    seg_task: SegTask,
    params: &DevelopParams,
) -> Option<MaskSet> {
    let ctx_hash = input.ctx_hash?;
    let node = default_registry().get(NodeId("A05"))?;
    let models = scene_models(input.segmenter.as_ref(), seg_task);
    let model_refs: Vec<_> = models.iter().map(String::as_str).collect();
    let key = a05_cache_key(
        node,
        params,
        &ctx_hash,
        seg_task,
        input.faces.as_deref(),
        &model_refs,
    );
    input
        .cache
        .get(&key)
        .and_then(|bytes| MaskSet::from_bytes(&bytes).ok())
        .filter(|set| set.models == models && set.global.contains_key(&seg_class(seg_task)))
}

fn commit_scene_mask(
    session: &EditSession,
    task: MaskAiTask,
    seg_task: SegTask,
    set: &MaskSet,
    cache: &dyn AiCachePort,
    cancel: Option<&CancellationToken>,
) -> Result<MaskAiReady, IpcError> {
    let class = seg_class(seg_task);
    let plane = set
        .plane(class, None)
        .ok_or_else(|| IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"))?;
    if task == MaskAiTask::Background && !plane.data.iter().any(|&a| a > 0) {
        return Err(IpcError::new(ErrorCode::AiFailed).with_param("reason", "empty_subject"));
    }
    let (reference, low_confidence, suggestion) = scene_ai_ref(seg_task, set)?;
    store_scene_reference(cache, set, &reference);
    session
        .scene_revision
        .fetch_add(1, std::sync::atomic::Ordering::Release);
    let mut mask = json!({ "type": "ai", "ai": reference });
    if let Some(name_key) = scene_name_key(task) {
        mask["name_key"] = json!(name_key);
    }
    if task == MaskAiTask::Background {
        mask["invert"] = json!(true);
    }
    let created = session.mask_insert(cancel, || Ok(mask))?;
    Ok(MaskAiReady {
        mask_id: created.mask_id,
        params_version: created.params_version,
        classes: reference.classes,
        missing: Vec::new(),
        capability: ParsingCapability::from(set.capability),
        low_confidence,
        suggestion,
    })
}

fn scene_done_summary(
    session_id: &str,
    task_name: &str,
    ready: &MaskAiReady,
    regenerated: bool,
) -> Value {
    json!({
        "kind": AI_MASK_JOB_KIND,
        "sessionId": session_id,
        "maskId": ready.mask_id,
        "paramsVersion": ready.params_version,
        "task": task_name,
        "classes": ready.classes,
        "missing": ready.missing,
        "capability": ready.capability,
        "lowConfidence": ready.low_confidence,
        "suggestion": ready.suggestion,
        "regenerated": regenerated,
    })
}

fn run_a05(
    session: &EditSession,
    input: &SceneSegInput,
    seg_task: SegTask,
    cancel: &CancellationToken,
) -> Result<MaskSet, IpcError> {
    let params = session.store().get().clone();
    if let Some(set) = lookup_cached_scene(input, seg_task, &params) {
        return Ok(set);
    }
    let schedule = SegSchedule::for_gate(session.gate());
    let image = schedule
        .run(cancel, || {
            input
                .source
                .analysis_image(ANALYSIS_LONG_EDGE, cancel)
                .map_err(|error| match error {
                    literaw_ai::face::FaceError::Cancelled => ParseError::Cancelled,
                    literaw_ai::face::FaceError::Ai(ai) => ParseError::Ai(ai),
                    literaw_ai::face::FaceError::Source(msg) => {
                        ParseError::Ai(literaw_ai::runtime::AiError::Runtime(msg))
                    }
                })
        })
        .map_err(|error| scene_parse_error(&error))?;
    let pipeline = SceneSegmentationPipeline::new(input.segmenter.clone());
    schedule
        .run(cancel, || {
            run_scene_segmentation(
                input.source.as_ref(),
                &image,
                input.faces.as_deref(),
                seg_task,
                &pipeline,
                &params,
                input.cache.as_ref(),
                cancel,
            )
        })
        .map(|out| out.masks)
        .map_err(|error| scene_parse_error(&error))
}

/// Runs SPEC-M05 A05 mask generation: returns [`MaskAiResult::Cached`] synchronously on cache hit,
/// or starts a background [`JobKind::Ai`] job and returns [`MaskAiResult::Job`] (`contracts/ipc-seg.md` §1).
///
/// # Errors
/// Read-only session, invalid options, empty subject on `background` cache hit, or thread spawn failure.
pub fn generate_scene_mask(
    session: Arc<EditSession>,
    jobs: &JobRegistry,
    task: MaskAiTask,
    options: &MaskAiOptions,
    input: SceneSegInput,
) -> Result<MaskAiResult, IpcError> {
    session.writable()?;
    let seg_task = validate_scene_options(task, options)?;
    let params = session.store().get().clone();
    if let Some(cached) = lookup_cached_scene(&input, seg_task, &params) {
        let ready = commit_scene_mask(
            &session,
            task,
            seg_task,
            &cached,
            input.cache.as_ref(),
            None,
        )?;
        return Ok(MaskAiResult::Cached(ready));
    }

    start_scene_job(session, jobs, task, seg_task, |_| Ok(input))
}

fn start_scene_job(
    session: Arc<EditSession>,
    jobs: &JobRegistry,
    task: MaskAiTask,
    seg_task: SegTask,
    load_input: impl FnOnce(&CancellationToken) -> Result<SceneSegInput, IpcError> + Send + 'static,
) -> Result<MaskAiResult, IpcError> {
    let mut job = jobs.start(JobKind::Ai);
    let id = job.id().clone();
    let cancel = job.token().clone();
    let finished = cancel_on_close(&session, &cancel);
    std::thread::Builder::new()
        .name("scene-seg".into())
        .spawn(move || {
            let _finished = finished;
            let result: Result<Value, IpcError> = (|| {
                job.progress_detail(0, 2, None, Some(seg_stage_name(seg_task).into()));
                let input = load_input(&cancel)?;
                let set = run_a05(&session, &input, seg_task, &cancel)?;
                job.progress_detail(1, 2, None, Some("refine".into()));
                let ready = commit_scene_mask(
                    &session,
                    task,
                    seg_task,
                    &set,
                    input.cache.as_ref(),
                    Some(&cancel),
                )?;
                Ok(scene_done_summary(session.id(), task.name(), &ready, false))
            })();
            match result {
                Ok(summary) => job.done(summary),
                Err(error) if error.code == ErrorCode::Cancelled || cancel.is_cancelled() => {
                    job.cancelled();
                }
                Err(error) => job.fail(error),
            }
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(MaskAiResult::Job(MaskAiStarted { job_id: id }))
}

fn cancel_on_close(
    session: &EditSession,
    cancel: &CancellationToken,
) -> tokio_util::sync::DropGuard {
    let closed = session.closed.clone();
    let cancel = cancel.clone();
    let finished = CancellationToken::new();
    let done = finished.clone();
    tauri::async_runtime::spawn(async move {
        if let futures_util::future::Either::Left(_) = futures_util::future::select(
            std::pin::pin!(closed.cancelled()),
            std::pin::pin!(done.cancelled()),
        )
        .await
        {
            cancel.cancel();
        }
    });
    finished.drop_guard()
}

/// Regenerates an existing saved M05 AI mask reference in the background (REQ-M05-10, AC-M05-06).
/// Preserves user components/adjustments, skips History, defers sidecar persistence until the next
/// save, and sets `summary.regenerated = true` when the model/algorithm version changed.
///
/// # Errors
/// `E_NOT_FOUND` if `mask_id` is absent, `E_INVALID_ARG` if it is not an M05 reference, or spawn error.
pub fn regenerate_scene_mask_job(
    session: Arc<EditSession>,
    jobs: &JobRegistry,
    mask_id: String,
    load_input: impl FnOnce(&CancellationToken) -> Result<SceneSegInput, IpcError> + Send + 'static,
) -> Result<JobId, IpcError> {
    let (seg_task, expected_ai, expected_model) = {
        let store = session.store();
        let mask_val = store
            .get()
            .masks
            .iter()
            .find(|m| m["id"] == mask_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
        let ai_val = mask_val
            .get("ai")
            .cloned()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidArg))?;
        let ai: AiRef = serde_json::from_value(ai_val.clone())
            .map_err(|_| IpcError::new(ErrorCode::InvalidArg))?;
        let seg_task = match ai.task.as_str() {
            "sky" => SegTask::Sky,
            "subject" => SegTask::Subject,
            "person" if ai.classes.len() == 1 && ai.classes[0] == "person" => SegTask::Person,
            _ => return Err(IpcError::new(ErrorCode::InvalidArg)),
        };
        (seg_task, ai_val, ai.model)
    };

    let mut job = jobs.start(JobKind::Ai);
    let id = job.id().clone();
    let cancel = job.token().clone();
    let finished = cancel_on_close(&session, &cancel);
    std::thread::Builder::new()
        .name("scene-seg-regen".into())
        .spawn(move || {
            let _finished = finished;
            let result: Result<Value, IpcError> = (|| {
                let input = load_input(&cancel)?;
                job.progress_detail(0, 2, None, Some(seg_stage_name(seg_task).into()));
                let set = run_a05(&session, &input, seg_task, &cancel)?;
                job.progress_detail(1, 2, None, Some("refine".into()));
                let (new_ref, low_confidence, suggestion) = scene_ai_ref(seg_task, &set)?;
                let version_changed = new_ref.model != expected_model;
                store_scene_reference(input.cache.as_ref(), &set, &new_ref);
                session
                    .scene_revision
                    .fetch_add(1, std::sync::atomic::Ordering::Release);
                let new_ai_val = serde_json::to_value(&new_ref)
                    .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
                let params_version = session
                    .refresh_ai_ref(&mask_id, &expected_ai, &new_ai_val, &cancel)?
                    .ok_or_else(|| IpcError::new(ErrorCode::Cancelled))?;
                if new_ai_val == expected_ai {
                    session.request_rerender();
                }
                let ready = MaskAiReady {
                    mask_id,
                    params_version,
                    classes: new_ref.classes,
                    missing: Vec::new(),
                    capability: ParsingCapability::from(set.capability),
                    low_confidence,
                    suggestion,
                };
                Ok(scene_done_summary(
                    session.id(),
                    seg_task_name(seg_task),
                    &ready,
                    version_changed,
                ))
            })();
            match result {
                Ok(summary) => job.done(summary),
                Err(error) if error.code == ErrorCode::Cancelled || cancel.is_cancelled() => {
                    job.cancelled();
                }
                Err(error) => job.fail(error),
            }
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(id)
}

fn face_for<'a>(faces: &'a FaceSet, face_ref: Option<&FaceRef>) -> Result<&'a Face, IpcError> {
    if faces.faces.is_empty() {
        return Err(IpcError::new(ErrorCode::NoFace));
    }
    let not_found = || IpcError::new(ErrorCode::NotFound);
    let Some(reference) = face_ref else {
        return faces
            .faces
            .iter()
            .max_by(|a, b| (a.bbox.w * a.bbox.h).total_cmp(&(b.bbox.w * b.bbox.h)))
            .ok_or_else(not_found);
    };
    let id = parse_face_id(&reference.face_id).ok_or_else(not_found)?;
    let [x, y, w, h] = reference.bbox_norm;
    if !reference.bbox_norm.iter().all(|v| (0.0..=1.0).contains(v)) || w == 0.0 || h == 0.0 {
        return Err(
            IpcError::new(ErrorCode::InvalidArg).with_param("path", "/options/faceRef/bboxNorm")
        );
    }
    let matched = match_faces(&[(id, RectN { x, y, w, h })], faces, 0.5)
        .first()
        .and_then(|&(_, id)| id)
        .ok_or_else(not_found)?;
    faces
        .faces
        .iter()
        .find(|face| face.face_id == matched)
        .ok_or_else(not_found)
}

fn model_required(reason: &'static str) -> IpcError {
    IpcError::new(ErrorCode::ModelRequired).with_param("reason", reason)
}

fn parse(
    session: &EditSession,
    input: &ParsingInput,
    cancel: &CancellationToken,
) -> Result<MaskSet, IpcError> {
    let image = input
        .source
        .analysis_image(ANALYSIS_LONG_EDGE, cancel)
        .map_err(|error| face_error_to_ipc(&error))?;
    let mut params = DevelopParams::default();
    params.ai.parsing = session.store().get().ai.parsing.clone();
    run_person_parsing(
        input.source.as_ref(),
        &image,
        &input.faces,
        &input.pipeline,
        &params,
        input.cache.as_ref(),
        cancel,
    )
    .map(|out| out.masks)
    .map_err(|error| parse_error_to_ipc(&error))
}

pub(crate) fn parse_error_to_ipc(error: &ParseError) -> IpcError {
    match error {
        ParseError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        ParseError::NoFace => IpcError::new(ErrorCode::NoFace),
        ParseError::Ai(literaw_ai::runtime::AiError::Gate(_)) => model_required("license_gate"),
        ParseError::Ai(error) => super::ai::ipc_error(error, ""),
        ParseError::BadCache(_) => {
            IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime")
        }
    }
}

fn maskset_hash(set: &MaskSet) -> Result<String, IpcError> {
    let payload = set.to_bytes();
    if payload.is_empty() {
        return Err(IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"));
    }
    Ok(format!("blake3:{}", blake3::hash(&payload)))
}

fn store_scene_reference(cache: &dyn AiCachePort, set: &MaskSet, reference: &AiRef) {
    if let Some(key) = reference.maskset_hash.as_deref().and_then(scene_digest)
        && cache.get(&key).is_none()
    {
        cache.put(key, &set.to_bytes());
    }
}

pub(crate) fn scene_digest(digest: &str) -> Option<literaw_core::graph::CacheKey> {
    let hash = blake3::Hash::from_hex(digest.strip_prefix("blake3:")?).ok()?;
    Some(literaw_core::graph::CacheKey(*hash.as_bytes()))
}

/// Recomputes A03 on cache miss and rebinds a saved M04 reference to the current face set.
///
/// # Errors
/// The shape is not an M04 reference, its face cannot be rebound, or A03 fails.
pub fn resolve_reference(
    session: &EditSession,
    shape: &Shape,
    input: &ParsingInput,
    cancel: &CancellationToken,
) -> Result<(MaskSet, Option<FaceId>), IpcError> {
    let Shape::Ai { ai, face_ref } = shape else {
        return Err(IpcError::new(ErrorCode::InvalidArg));
    };
    let face_id = match ai.task.as_str() {
        "person" => None,
        "face_parts" => {
            let reference: FaceRef = serde_json::from_value(
                face_ref
                    .clone()
                    .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?,
            )
            .map_err(|_| IpcError::new(ErrorCode::NotFound))?;
            Some(face_for(&input.faces, Some(&reference))?.face_id)
        }
        _ => return Err(IpcError::new(ErrorCode::InvalidArg)),
    };
    let set = parse(session, input, cancel)?;
    if let Some(saved_hash) = &ai.maskset_hash
        && *saved_hash != maskset_hash(&set)?
    {
        tracing::info!("AI mask recomputed");
    }
    Ok((set, face_id))
}

fn commit(
    session: &EditSession,
    task: MaskAiTask,
    face: Option<&Face>,
    requested: &[MaskClass],
    set: &MaskSet,
    cancel: &CancellationToken,
) -> Result<Value, IpcError> {
    let id = face.map(|f| f.face_id);
    let mut available = Vec::new();
    let mut missing = Vec::new();
    let mut low_confidence = false;
    for &class in requested {
        let name = class.as_snake_case();
        if let Some(plane) = set.plane(class, id.as_ref()) {
            available.push(name.to_owned());
            low_confidence |= plane.low_confidence;
        } else {
            missing.push(name);
        }
    }
    if available.is_empty() {
        return Err(model_required("classes_unavailable"));
    }
    let capability = match set.capability {
        Capability::Full => AiCapability::Full,
        Capability::Reduced | Capability::Basic => AiCapability::Lite,
        Capability::None => return Err(model_required("model_absent")),
    };
    let model = set
        .models
        .first()
        .ok_or_else(|| model_required("model_absent"))?;
    let reference = AiRef {
        task: task.name().to_owned(),
        classes: available,
        model: model.clone(),
        capability: Some(capability),
        maskset_hash: Some(maskset_hash(set)?),
    };
    let mut mask = json!({"type": "ai", "ai": reference});
    if let Some(face) = face {
        let RectN { x, y, w, h } = face.bbox;
        let bbox_norm = [x, y, w, h].map(|value| value.clamp(0.0, 1.0));
        mask["face_ref"] = json!({
            "faceId": format_face_id(face.face_id),
            "bboxNorm": bbox_norm,
        });
    }
    let created = session.mask_insert(Some(cancel), || Ok(mask))?;
    Ok(json!({
        "kind": AI_MASK_JOB_KIND,
        "sessionId": session.id(),
        "maskId": created.mask_id,
        "paramsVersion": created.params_version,
        "task": task,
        "classes": reference.classes,
        "missing": missing,
        "capability": ParsingCapability::from(set.capability),
        "lowConfidence": low_confidence,
    }))
}

/// Starts a local A03 job. A03 reuses a valid LRMK entry and M01 owns History and autosave.
///
/// # Errors
/// Invalid classes, a read-only session, or failure to start the worker.
pub fn start_mask_job(
    session: Arc<EditSession>,
    jobs: &JobRegistry,
    task: MaskAiTask,
    options: &MaskAiOptions,
    load_input: impl FnOnce(&CancellationToken) -> Result<ParsingInput, IpcError> + Send + 'static,
) -> Result<JobId, IpcError> {
    session.writable()?;
    let requested = selected_classes(task, options)?;
    let face_ref = options.face_ref.clone();
    let mut job = jobs.start(JobKind::Ai);
    let id = job.id().clone();
    let cancel = job.token().clone();
    std::thread::Builder::new()
        .name("person-parsing".into())
        .spawn(move || {
            let result: Result<Value, IpcError> = (|| {
                let input = load_input(&cancel)?;
                let face = match task {
                    MaskAiTask::FaceParts => Some(face_for(&input.faces, face_ref.as_ref())?),
                    MaskAiTask::Person
                    | MaskAiTask::Subject
                    | MaskAiTask::Sky
                    | MaskAiTask::Background => None,
                };
                job.progress_detail(0, 2, None, Some("multiclass".into()));
                let set = parse(&session, &input, &cancel)?;
                job.progress_detail(1, 2, None, Some("refine".into()));
                commit(&session, task, face, &requested, &set, &cancel)
            })();
            match result {
                Ok(summary) => job.done(summary),
                Err(error) if error.code == ErrorCode::Cancelled || cancel.is_cancelled() => {
                    job.cancelled();
                }
                Err(error) => job.fail(error),
            }
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(id)
}

/// # Errors
/// Unknown session, disabled parsing/segmentation, invalid options, or an error starting the local job.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn mask_ai_generate(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    jobs: State<'_, JobRegistry>,
    session_id: String,
    task: MaskAiTask,
    options: Option<MaskAiOptions>,
) -> Result<MaskAiResult, IpcError> {
    mask_ai_generate_for(&app, &sessions, &jobs, session_id, task, options).await
}

/// Runtime-independent command implementation, also used with Tauri's mock webview.
///
/// # Errors
/// Unknown session, invalid options, or an error starting the local job.
pub async fn mask_ai_generate_for<R: Runtime>(
    app: &AppHandle<R>,
    sessions: &SessionRegistry,
    jobs: &JobRegistry,
    session_id: String,
    task: MaskAiTask,
    options: Option<MaskAiOptions>,
) -> Result<MaskAiResult, IpcError> {
    let options = options.unwrap_or_default();
    ipc_guard_with_request(
        "mask_ai_generate",
        &(&session_id, task, &options),
        || async {
            let session = sessions.get(&session_id)?;
            let handle = app.clone();
            session.watch_masks(move |event| {
                if let Err(e) = emit_checked(&handle, &event) {
                    tracing::warn!(error = %e, "dev://mask-state not sent");
                }
            });
            let use_scene = matches!(
                task,
                MaskAiTask::Subject | MaskAiTask::Sky | MaskAiTask::Background
            ) || (task == MaskAiTask::Person && is_single_person_class(&options));
            if use_scene {
                session.writable()?;
                let seg_task = validate_scene_options(task, &options)?;
                let state = app.try_state::<Arc<SceneSegState>>().ok_or_else(|| {
                    IpcError::new(ErrorCode::AiFailed).with_param("reason", "license_gate")
                })?;
                let state = Arc::clone(&state);
                let jobs = jobs.clone();
                return tauri::async_runtime::spawn_blocking(move || {
                    if let Some(set) = state.cached_result(&session, seg_task) {
                        let ready =
                            commit_scene_mask(&session, task, seg_task, &set, state.cache(), None)?;
                        return Ok(MaskAiResult::Cached(ready));
                    }
                    let target = Arc::clone(&session);
                    start_scene_job(session, &jobs, task, seg_task, move |cancel| {
                        state.load_input(
                            &target,
                            seg_task,
                            literaw_ai::service::Priority::Interactive,
                            cancel,
                        )
                    })
                })
                .await
                .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
            }
            let state = app
                .try_state::<ParsingState>()
                .ok_or_else(|| model_required("license_gate"))?;
            let load = Arc::clone(&state.load_input);
            let target = Arc::clone(&session);
            start_mask_job(session, jobs, task, &options, move |cancel| {
                load(&target, cancel)
            })
            .map(|job_id| MaskAiResult::Job(MaskAiStarted { job_id }))
        },
    )
    .await
}

/// # Errors
/// Reports an unexpected failure at the IPC boundary.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn ai_parsing_capability(app: AppHandle) -> Result<ParsingCapabilityInfo, IpcError> {
    ipc_guard("ai_parsing_capability", || async {
        Ok::<_, IpcError>(app.try_state::<ParsingState>().map_or_else(
            || ParsingCapabilityInfo::new(Capability::None, Some(CapabilityReason::LicenseGate)),
            |state| state.capability.clone(),
        ))
    })
    .await
}
