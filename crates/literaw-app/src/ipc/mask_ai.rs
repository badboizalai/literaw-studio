//! SPEC-M04 A03-backed mask jobs and reference-only M01 edits.

use std::sync::Arc;

use literaw_ai::face::{AnalysisSource, Face, FaceId, FaceSet, RectN, match_faces};
use literaw_ai::parsing::{Capability, MaskClass, MaskSet, ParseError};
use literaw_core::analysis::parsing::{PersonParsingPipeline, run_person_parsing};
use literaw_core::graph::{AiCachePort, cache::ANALYSIS_LONG_EDGE};
use literaw_core::mask::ai_ref::AI_MASK_JOB_KIND;
use literaw_core::params::DevelopParams;
use literaw_core::params::mask::{AiCapability, AiRef, Shape};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use super::error::{ErrorCode, IpcError};
use super::guard::{ipc_guard, ipc_guard_with_request};
use super::jobs::{JobId, JobKind, JobRegistry};
use super::retouch_faces::{face_error_to_ipc, format_face_id, parse_face_id};
use super::version::SessionRegistry;
use crate::session::edit_session::EditSession;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MaskAiTask {
    FaceParts,
    Person,
}

impl MaskAiTask {
    const fn name(self) -> &'static str {
        match self {
            Self::FaceParts => "face_parts",
            Self::Person => "person",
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

#[derive(Debug, Clone, Copy, Serialize, Type)]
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

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MaskAiStarted {
    pub job_id: JobId,
}

/// Local A01/A02 input and A03 cache for one open image.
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

fn classes() -> impl Iterator<Item = MaskClass> {
    (1..MaskClass::Protect.as_u8()).map_while(MaskClass::from_u8)
}

fn selected_classes(task: MaskAiTask, options: &MaskAiOptions) -> Result<Vec<MaskClass>, IpcError> {
    let Some(names) = &options.classes else {
        return Ok(vec![match task {
            MaskAiTask::Person => MaskClass::Person,
            MaskAiTask::FaceParts => MaskClass::FaceSkin,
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
    .map_err(|error| match error {
        ParseError::Cancelled => IpcError::new(ErrorCode::Cancelled),
        ParseError::NoFace => IpcError::new(ErrorCode::NoFace),
        ParseError::Ai(literaw_ai::runtime::AiError::Gate(_)) => model_required("license_gate"),
        ParseError::Ai(error) => face_error_to_ipc(&literaw_ai::face::FaceError::Ai(error)),
        ParseError::BadCache(_) => {
            IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime")
        }
    })
}

fn maskset_hash(set: &MaskSet) -> Result<String, IpcError> {
    let payload = set.to_bytes();
    if payload.is_empty() {
        return Err(IpcError::new(ErrorCode::AiFailed).with_param("reason", "runtime"));
    }
    Ok(format!("blake3:{}", blake3::hash(&payload)))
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
            let result = (|| {
                let input = load_input(&cancel)?;
                let face = match task {
                    MaskAiTask::FaceParts => Some(face_for(&input.faces, face_ref.as_ref())?),
                    MaskAiTask::Person => None,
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
/// Unknown session, disabled parsing, or an error starting the local job.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn mask_ai_generate(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    jobs: State<'_, JobRegistry>,
    session_id: String,
    task: MaskAiTask,
    options: MaskAiOptions,
) -> Result<MaskAiStarted, IpcError> {
    ipc_guard_with_request(
        "mask_ai_generate",
        &(&session_id, task, &options),
        || async {
            let session = super::mask::session(&app, &sessions, &session_id)?;
            let state = app
                .try_state::<ParsingState>()
                .ok_or_else(|| model_required("license_gate"))?;
            let load = Arc::clone(&state.load_input);
            let target = Arc::clone(&session);
            start_mask_job(session, &jobs, task, &options, move |cancel| {
                load(&target, cancel)
            })
            .map(|job_id| MaskAiStarted { job_id })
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
