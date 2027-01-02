//! SPEC-R02 T-R02-07: `ret_blemish_detect`/`ret_blemish_apply` and the R02 share of
//! `ret_apply_auto`, `ret_layer_upsert` and `SkinMetrics` (`contracts/ipc-blemish.md`).
//! Coordinates and planes stay in session memory and are never logged (REQ-R02-25).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, PoisonError};

use literaw_ai::face::{Face, FaceId};
use literaw_core::params::DevelopParams;
use literaw_retouch::blemish::detect::{BlemishFace, detect};
use literaw_retouch::blemish::kinds::{ClassificationOptions, classify};
use literaw_retouch::blemish::source::{FaceGrid, SourceFace, choose_source};
use literaw_retouch::blemish::{
    BlemishKind, BlemishLayerParams, BlemishProposal, BlemishSpot, DarkCircleParams, SpotSource,
    level_defaults,
};
use literaw_retouch::guard::ResolvedContext;
use literaw_retouch::skin::gauss::fine_gaussian;
use literaw_retouch::skin::metrics::SkinMetrics;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::jobs::{JobId, JobKind, JobRegistry};
use super::retouch_faces::{FaceIpcState, format_face_id};
use super::retouch_skin::{LayerInput, LayerUpserted, SkinMetricsDto, SkinSkipReason, SkippedFace};
use super::version::SessionRegistry;
use crate::session::edit_session::EditSession;
use crate::session::skin::{SkinBackend, bbox_norm, check_face_ref, new_layer_id};

const IMPL_VERSION: u32 = 1;
const MAX_SPOTS: usize = 1000;
const DEFAULT_SENSITIVITY: u8 = 50;

/// The analysis of one face at the detection level (face width 512–1024 px, or L0), row-major
/// over `grid`. The planes are the input of N15 before any skin layer.
pub struct BlemishPlanes {
    pub grid: FaceGrid,
    pub owner_index: u8,
    pub oklab: Vec<[f32; 3]>,
    /// CIELAB D50.
    pub lab: Vec<[f64; 3]>,
    pub face_skin: Vec<u8>,
    pub face_owner: Vec<u8>,
    pub protect: Vec<u8>,
    pub under_eye_l: Vec<u8>,
    pub under_eye_r: Vec<u8>,
    pub hair: Option<Vec<u8>>,
    pub low_confidence: bool,
    /// `model@version` and `capability` of the stored `ai` block.
    pub model: String,
    pub capability: String,
}

impl BlemishPlanes {
    fn ai(&self, classes: [&str; 2]) -> Value {
        json!({"task": "face_parts", "classes": classes,
            "model": self.model, "capability": self.capability})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum BlemishKindDto {
    Acne,
    DarkSpot,
    Mole,
    Scar,
    FreckleField,
}

impl From<BlemishKind> for BlemishKindDto {
    fn from(kind: BlemishKind) -> Self {
        match kind {
            BlemishKind::Acne => Self::Acne,
            BlemishKind::DarkSpot => Self::DarkSpot,
            BlemishKind::Mole => Self::Mole,
            BlemishKind::Scar => Self::Scar,
            BlemishKind::FreckleField => Self::FreckleField,
        }
    }
}

/// Wire copy of [`BlemishProposal`] (literaw-retouch has no specta).
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlemishProposalDto {
    pub id: String,
    pub face_id: String,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: BlemishKindDto,
    pub score: f32,
    pub keep_default: bool,
    pub selected: bool,
}

impl std::fmt::Debug for BlemishProposalDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlemishProposalDto")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlemishDetection {
    pub detection_id: String,
    pub proposals: Vec<BlemishProposalDto>,
    pub skipped: Vec<SkippedFace>,
}

/// The payload on a cache hit, else the `JobKind::Ai` job whose summary is the payload.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(untagged)]
pub enum BlemishDetectResponse {
    Ready(BlemishDetection),
    Job {
        #[serde(rename = "jobId")]
        job_id: JobId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum AllProposals {
    All,
}

/// `proposalIds`: `'all'` means every proposal the detection selected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(untagged)]
pub enum ProposalIds {
    All(AllProposals),
    Ids(Vec<String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SpotSkipReason {
    NoSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SkippedSpot {
    pub id: String,
    pub reason: SpotSkipReason,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlemishApplied {
    pub layer_ids: Vec<String>,
    pub params_version: u32,
    pub applied: u32,
    pub skipped_spots: Vec<SkippedSpot>,
    pub metrics: Vec<SkinMetricsDto>,
}

#[derive(Debug, Clone, Copy)]
pub struct DetectOptions {
    pub sensitivity: u8,
    pub keep_moles: bool,
    pub keep_freckles: bool,
}

struct DetectedFace {
    face: Face,
    planes: BlemishPlanes,
    proposals: Vec<BlemishProposal>,
}

/// The latest detection of a session.
pub(crate) struct Detection {
    id: String,
    /// Analysis input key, to refuse a result of an older input.
    key: [u8; 32],
    options: DetectOptions,
    faces: Vec<DetectedFace>,
    skipped: Vec<SkippedFace>,
}

fn invalid_state() -> IpcError {
    IpcError::new(ErrorCode::InvalidState)
}

fn unknown() -> IpcError {
    IpcError::new(ErrorCode::Unknown)
}

fn bad(path: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
}

fn skip(face: &Face, reason: SkinSkipReason) -> SkippedFace {
    SkippedFace {
        face_id: format_face_id(face.face_id),
        reason,
    }
}

fn too_small(face: &Face) -> bool {
    face.face_w_px < 96.0 || face.quality.too_small
}

fn detect_face(
    face_id: FaceId,
    planes: &BlemishPlanes,
    options: DetectOptions,
    auto_kinds: &[BlemishKind],
    fairness_passed: bool,
) -> Result<Vec<BlemishProposal>, IpcError> {
    let luminance: Vec<f32> = planes.oklab.iter().map(|p| p[0]).collect();
    #[allow(clippy::cast_possible_truncation)] // a* is within ±128
    let redness: Vec<f32> = planes.lab.iter().map(|p| p[1] as f32).collect();
    let grid = planes.grid;
    let input = BlemishFace {
        face_id,
        face_width: grid.face_width,
        owner_index: planes.owner_index,
        origin: grid.origin,
        size: grid.size,
        frame_size: grid.frame_size,
        luminance: &luminance,
        redness: &redness,
        face_skin: &planes.face_skin,
        face_owner: &planes.face_owner,
        protect: &planes.protect,
        under_eye_l: &planes.under_eye_l,
        under_eye_r: &planes.under_eye_r,
        hair: planes.hair.as_deref(),
    };
    let candidates = detect(&[input], options.sensitivity).map_err(|_| unknown())?;
    let classify_with = ClassificationOptions {
        sensitivity: options.sensitivity,
        keep_moles: options.keep_moles,
        keep_freckles: options.keep_freckles,
        auto_kinds,
        fairness_passed,
    };
    classify(input, &planes.lab, &candidates, &classify_with).map_err(|_| unknown())
}

/// The readable `blemish` layer of a face, a manual one first.
fn blemish_layer(layers: &[Value], face_id: &str) -> Option<(usize, BlemishLayerParams)> {
    let of_face = |manual: bool| {
        layers.iter().position(|l| {
            l["type"] == "blemish"
                && l["face_ref"]["faceId"] == face_id
                && (l["auto"] != true) == manual
        })
    };
    let at = of_face(true).or_else(|| of_face(false))?;
    let params = BlemishLayerParams::deserialize(&layers[at]["params"]).ok()?;
    Some((at, params))
}

/// The proposal that stands for a saved spot.
fn proposal_of(spot: &BlemishSpot, face_id: &str) -> BlemishProposal {
    BlemishProposal {
        id: spot.id.clone(),
        face_id: face_id.to_owned(),
        x: spot.x,
        y: spot.y,
        r: spot.r,
        kind: spot.kind,
        score: 0.0,
        keep_default: false,
        selected: spot.selected,
    }
}

/// Proposals of a face with the saved spots in place of the candidates that hit them
/// (blemish-rules §2).
#[allow(clippy::cast_precision_loss)] // frame sides are far below 2^23
fn merged(face: &DetectedFace, layers: &[Value]) -> Vec<BlemishProposal> {
    let face_id = format_face_id(face.face.face_id);
    let mut out = face.proposals.clone();
    let Some((_, saved)) = blemish_layer(layers, &face_id) else {
        return out;
    };
    let grid = face.planes.grid;
    let [w, h] = grid.frame_size.map(|n| n as f32);
    for spot in &saved.spots {
        let hit = out.iter().position(|p| {
            let d = ((p.x - spot.x) * w).hypot((p.y - spot.y) * h);
            p.id == spot.id || d < p.r.max(spot.r) * grid.face_width
        });
        if let Some(i) = hit {
            out[i] = BlemishProposal {
                score: out[i].score,
                keep_default: out[i].keep_default,
                ..proposal_of(spot, &face_id)
            };
        }
    }
    out
}

fn payload(detection: &Detection, layers: &[Value]) -> BlemishDetection {
    BlemishDetection {
        detection_id: detection.id.clone(),
        proposals: detection
            .faces
            .iter()
            .flat_map(|face| merged(face, layers))
            .map(|p| BlemishProposalDto {
                id: p.id,
                face_id: p.face_id,
                x: p.x,
                y: p.y,
                r: p.r,
                kind: p.kind.into(),
                score: p.score,
                keep_default: p.keep_default,
                selected: p.selected,
            })
            .collect(),
        skipped: detection.skipped.clone(),
    }
}

/// Keeps `blemish`, then `dark_circle`, ahead of the other N15 layers.
fn insert(layers: &mut Vec<Value>, layer: Value) {
    let before: &[&str] = if layer["type"] == "blemish" {
        &["blemish"]
    } else {
        &["blemish", "dark_circle"]
    };
    let at = layers
        .iter()
        .position(|l| !before.contains(&l["type"].as_str().unwrap_or_default()))
        .unwrap_or(layers.len());
    layers.insert(at, layer);
}

fn new_layer(id: &str, kind: &str, auto: bool, face: &Face, ai: Value) -> Map<String, Value> {
    Map::from_iter([
        ("id".into(), json!(id)),
        ("type".into(), json!(kind)),
        ("auto".into(), json!(auto)),
        ("enabled".into(), json!(true)),
        (
            "face_ref".into(),
            json!({"faceId": format_face_id(face.face_id), "bboxNorm": bbox_norm(face)}),
        ),
        ("ai".into(), ai),
    ])
}

/// Picks a source for each of `targets` from the unchanged input of the face.
fn sources(
    planes: &BlemishPlanes,
    all: &[BlemishProposal],
    targets: &[&BlemishProposal],
) -> BTreeMap<String, SpotSource> {
    let luminance: Vec<f32> = planes.oklab.iter().map(|p| p[0]).collect();
    let support: Vec<f32> = planes
        .face_skin
        .iter()
        .map(|&a| f32::from(a) / 255.0)
        .collect();
    let [w, h] = planes.grid.size;
    let b1 = fine_gaussian(&luminance, &support, w, h, 0.016 * planes.grid.face_width);
    let source = SourceFace {
        grid: planes.grid,
        oklab: &planes.oklab,
        b1: &b1,
        owner_index: planes.owner_index,
        face_skin: &planes.face_skin,
        face_owner: &planes.face_owner,
        protect: &planes.protect,
    };
    targets
        .iter()
        .filter_map(|p| Some((p.id.clone(), choose_source(&source, p, all)?)))
        .collect()
}

fn spot_of(p: &BlemishProposal, selected: bool, src: Option<SpotSource>) -> BlemishSpot {
    BlemishSpot {
        id: p.id.clone(),
        x: p.x,
        y: p.y,
        r: p.r,
        kind: p.kind,
        selected,
        src,
    }
}

fn put_spot(spots: &mut Vec<BlemishSpot>, spot: BlemishSpot) {
    match spots.iter_mut().find(|s| s.id == spot.id) {
        Some(old) => *old = spot,
        None => spots.push(spot),
    }
}

/// What one face gets from `ret_blemish_apply`.
struct FaceChange<'a> {
    face: &'a DetectedFace,
    spots: Vec<BlemishSpot>,
}

impl EditSession {
    fn blemish_backend(&self) -> Result<Arc<dyn SkinBackend>, IpcError> {
        self.skin_backend().ok_or_else(invalid_state)
    }

    fn retouch_layers(&self) -> Vec<Value> {
        self.store().get().retouch.layers.clone()
    }

    fn cached_detection(&self) -> Option<Arc<Detection>> {
        self.skin
            .detection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn detection_id(&self, key: [u8; 32], options: DetectOptions, faces: &[&Face]) -> String {
        let mut hash = blake3::Hasher::new();
        hash.update(self.id().as_bytes())
            .update(&key)
            .update(&IMPL_VERSION.to_le_bytes())
            .update(&[
                options.sensitivity,
                u8::from(options.keep_moles),
                u8::from(options.keep_freckles),
            ]);
        for face in faces {
            hash.update(&face.face_id.0.to_le_bytes());
        }
        hash.finalize().to_hex()[..24].to_owned()
    }

    /// `None` once `cancel` fires.
    fn run_detection(
        &self,
        backend: &dyn SkinBackend,
        id: String,
        key: [u8; 32],
        options: DetectOptions,
        faces: &[Face],
        cancel: &CancellationToken,
    ) -> Result<Option<Detection>, IpcError> {
        let params: DevelopParams = self.store().get().clone();
        let (mut found, mut skipped) = (Vec::new(), Vec::new());
        for face in faces {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if too_small(face) {
                skipped.push(skip(face, SkinSkipReason::FaceTooSmall));
                continue;
            }
            let Some(planes) = backend.blemish_planes(&params, face) else {
                skipped.push(skip(face, SkinSkipReason::NoFace));
                continue;
            };
            // Direct detection proposes only; nothing is selected before the fairness gate.
            let proposals = detect_face(
                face.face_id,
                &planes,
                options,
                &[BlemishKind::Acne, BlemishKind::DarkSpot],
                backend.fairness_passed(),
            )?;
            found.push(DetectedFace {
                face: face.clone(),
                planes,
                proposals,
            });
        }
        Ok((!cancel.is_cancelled()).then_some(Detection {
            id,
            key,
            options,
            faces: found,
            skipped,
        }))
    }

    /// The cached payload of this detection key, else a cancellable `JobKind::Ai` job. Params,
    /// History and the sidecar do not change.
    ///
    /// # Errors
    /// `E_INVALID_STATE` before the masks are ready; `E_NO_FACE`; `E_INVALID_ARG` with `path`.
    pub fn blemish_detect(
        self: &Arc<Self>,
        jobs: &JobRegistry,
        faces: &[Face],
        options: DetectOptions,
        face_ids: Option<&[String]>,
    ) -> Result<BlemishDetectResponse, IpcError> {
        if options.sensitivity > 100 {
            return Err(bad("/sensitivity"));
        }
        if faces.is_empty() {
            return Err(IpcError::new(ErrorCode::NoFace));
        }
        let mut chosen: Vec<Face> = match face_ids {
            None => faces.to_vec(),
            Some(ids) => ids
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    faces
                        .iter()
                        .find(|f| format_face_id(f.face_id) == *id)
                        .cloned()
                        .ok_or_else(|| bad(&format!("/faceIds/{i}")))
                })
                .collect::<Result<_, _>>()?,
        };
        chosen.sort_by_key(|f| f.face_id.0);
        chosen.dedup_by_key(|f| f.face_id.0);
        let backend = self.blemish_backend()?;
        let key = backend
            .blemish_key(self.store().get())
            .ok_or_else(invalid_state)?;
        let id = self.detection_id(key, options, &chosen.iter().collect::<Vec<_>>());
        if let Some(hit) = self.cached_detection().filter(|d| d.id == id) {
            return Ok(BlemishDetectResponse::Ready(payload(
                &hit,
                &self.retouch_layers(),
            )));
        }
        let job = jobs.start(JobKind::Ai);
        let job_id = job.id().clone();
        let cancel = job.token().clone();
        let session = Arc::clone(self);
        std::thread::spawn(move || {
            match session.run_detection(backend.as_ref(), id, key, options, &chosen, &cancel) {
                Ok(Some(detection)) => {
                    let summary = payload(&detection, &session.retouch_layers());
                    tracing::debug!(
                        session_id = %session.id(),
                        proposals = summary.proposals.len(),
                        "ret_blemish_detect done"
                    );
                    *session
                        .skin
                        .detection
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(detection));
                    match serde_json::to_value(&summary) {
                        Ok(value) => job.done(value),
                        Err(_) => job.fail(unknown()),
                    }
                }
                Ok(None) => job.cancelled(),
                Err(error) => job.fail(error),
            }
        });
        Ok(BlemishDetectResponse::Job { job_id })
    }

    /// Selects and deselects spots of the latest detection as one History step.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for a foreign `detectionId`; `E_INVALID_STATE` for a stale one;
    /// `E_INVALID_ARG` with `path`; the read-only code of the session.
    #[allow(clippy::too_many_lines)] // one transaction: validate, choose, write
    pub fn blemish_apply(
        &self,
        detection_id: &str,
        proposal_ids: &ProposalIds,
        deselected_ids: &[String],
    ) -> Result<BlemishApplied, IpcError> {
        let detection = self
            .cached_detection()
            .filter(|d| d.id == detection_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
        let backend = self.blemish_backend()?;
        if backend.blemish_key(self.store().get()) != Some(detection.key) {
            return Err(invalid_state());
        }
        let layers = self.retouch_layers();
        let views: Vec<(Vec<BlemishProposal>, Vec<BlemishSpot>)> = detection
            .faces
            .iter()
            .map(|face| {
                let face_id = format_face_id(face.face.face_id);
                let saved = blemish_layer(&layers, &face_id).map_or_else(Vec::new, |l| l.1.spots);
                (merged(face, &layers), saved)
            })
            .collect();
        let known: BTreeSet<&str> = views
            .iter()
            .flat_map(|(view, saved)| {
                view.iter()
                    .map(|p| p.id.as_str())
                    .chain(saved.iter().map(|s| s.id.as_str()))
            })
            .collect();
        let off: BTreeSet<&str> = deselected_ids.iter().map(String::as_str).collect();
        for (i, id) in deselected_ids.iter().enumerate() {
            if !known.contains(id.as_str()) {
                return Err(bad(&format!("/deselectedIds/{i}")));
            }
        }
        if let ProposalIds::Ids(ids) = proposal_ids {
            for (i, id) in ids.iter().enumerate() {
                if !known.contains(id.as_str()) {
                    return Err(bad(&format!("/proposalIds/{i}")));
                }
                if off.contains(id.as_str()) {
                    return Err(bad("/deselectedIds"));
                }
            }
        }

        let mut skipped_spots = Vec::new();
        let mut applied = 0;
        let mut changes = Vec::new();
        for (face, (view, saved)) in detection.faces.iter().zip(&views) {
            let face_id = format_face_id(face.face.face_id);
            let mut all = view.clone();
            all.extend(
                saved
                    .iter()
                    .filter(|s| view.iter().all(|p| p.id != s.id))
                    .map(|s| proposal_of(s, &face_id)),
            );
            let is_on = |id: &str| saved.iter().any(|s| s.id == id && s.selected);
            let on: Vec<&BlemishProposal> = all
                .iter()
                .filter(|p| match proposal_ids {
                    ProposalIds::All(_) => p.selected && !off.contains(p.id.as_str()),
                    ProposalIds::Ids(ids) => ids.contains(&p.id),
                })
                .filter(|p| !is_on(&p.id))
                .collect();
            let found = sources(&face.planes, &all, &on);
            let mut spots = Vec::new();
            for p in &on {
                if let Some(&src) = found.get(&p.id) {
                    spots.push(spot_of(p, true, Some(src)));
                    applied += 1;
                } else {
                    skipped_spots.push(SkippedSpot {
                        id: p.id.clone(),
                        reason: SpotSkipReason::NoSource,
                    });
                }
            }
            for p in all.iter().filter(|p| off.contains(p.id.as_str())) {
                match saved.iter().find(|s| s.id == p.id) {
                    Some(s) if !s.selected => {}
                    Some(s) => spots.push(BlemishSpot {
                        selected: false,
                        ..s.clone()
                    }),
                    None => spots.push(spot_of(p, false, None)),
                }
            }
            if !spots.is_empty() {
                changes.push(FaceChange { face, spots });
            }
        }

        let options = detection.options;
        let (layer_ids, params_version) = self.skin_commit(|layers, _| {
            let mut ids = Vec::new();
            for FaceChange { face, spots } in changes {
                let face_id = format_face_id(face.face.face_id);
                let (at, mut params) = match blemish_layer(layers, &face_id) {
                    Some((at, params)) => (Some(at), params),
                    None => (
                        None,
                        BlemishLayerParams {
                            amount: 100,
                            sensitivity: options.sensitivity,
                            keep_moles: options.keep_moles,
                            keep_freckles: options.keep_freckles,
                            spots: Vec::new(),
                        },
                    ),
                };
                for spot in spots {
                    put_spot(&mut params.spots, spot);
                }
                if params.spots.len() > MAX_SPOTS {
                    return Err(bad("/proposalIds"));
                }
                let mut layer = if let Some(at) = at {
                    layers[at].as_object().cloned().unwrap_or_default()
                } else {
                    let id = new_layer_id(self.id(), self.next_mask_op(), layers);
                    let ai = face.planes.ai(["face_skin", "protect"]);
                    new_layer(&id, "blemish", false, &face.face, ai)
                };
                params.validate().map_err(|_| unknown())?;
                layer.insert("auto".into(), false.into());
                layer.insert(
                    "params".into(),
                    serde_json::to_value(&params).map_err(|_| unknown())?,
                );
                ids.push(layer["id"].as_str().unwrap_or_default().to_owned());
                match at {
                    Some(at) => layers[at] = Value::Object(layer),
                    None => insert(layers, Value::Object(layer)),
                }
            }
            Ok(ids)
        })?;
        Ok(BlemishApplied {
            layer_ids,
            params_version,
            applied,
            skipped_spots,
            metrics: self.skin_metrics_of(params_version),
        })
    }

    /// The R02 share of `ret_apply_auto`: what to write for each face, computed outside the
    /// params transaction.
    pub(crate) fn blemish_plan_auto(
        &self,
        backend: &dyn SkinBackend,
        faces: &[&Face],
        context: &ResolvedContext,
        skipped: &mut Vec<SkippedFace>,
    ) -> Result<Vec<AutoFace>, IpcError> {
        // shortcut: without the R02 analysis the command still does the R01/R04 part.
        let params: DevelopParams = self.store().get().clone();
        if backend.blemish_key(&params).is_none() {
            return Ok(Vec::new());
        }
        let defaults = level_defaults(context.retouch_level, Some(&context.id));
        let options = DetectOptions {
            sensitivity: DEFAULT_SENSITIVITY,
            keep_moles: true,
            keep_freckles: true,
        };
        let mut out = Vec::new();
        for &face in faces {
            let mut note = |reason| {
                let entry = skip(face, reason);
                if !skipped.iter().any(|s| s.face_id == entry.face_id) {
                    skipped.push(entry);
                }
            };
            if face.quality.profile || face.quality.occluded_partial {
                note(SkinSkipReason::AiLowConfidence);
                continue;
            }
            if too_small(face) {
                note(SkinSkipReason::FaceTooSmall);
                continue;
            }
            let Some(planes) = backend.blemish_planes(&params, face) else {
                note(SkinSkipReason::NoFace);
                continue;
            };
            if planes.low_confidence {
                note(SkinSkipReason::AiLowConfidence);
                continue;
            }
            let (mut spots, mut dark_circle) = (Vec::new(), None);
            // REQ-R02-17: nothing automatic before the fairness gate passes.
            if let Some(defaults) = defaults.as_ref().filter(|_| backend.fairness_passed()) {
                dark_circle = defaults.dark_circle;
                let proposals = detect_face(face.face_id, &planes, options, &defaults.kinds, true)?;
                let on: Vec<_> = proposals.iter().filter(|p| p.selected).collect();
                let found = sources(&planes, &proposals, &on);
                spots = on
                    .iter()
                    .filter_map(|p| Some(spot_of(p, true, Some(*found.get(&p.id)?))))
                    .collect();
            }
            out.push(AutoFace {
                face: face.clone(),
                ai: planes.ai(["face_skin", "protect"]),
                dark_ai: planes.ai(["under_eye_l", "under_eye_r"]),
                spots,
                dark_circle,
            });
        }
        Ok(out)
    }

    /// Replaces the automatic R02 layers of the planned faces; manual layers stay.
    pub(crate) fn blemish_write_auto(
        &self,
        layers: &mut Vec<Value>,
        plan: Vec<AutoFace>,
        ids: &mut Vec<String>,
    ) -> Result<(), IpcError> {
        for auto in plan {
            let face_id = format_face_id(auto.face.face_id);
            let of_face = |l: &Value, kind: &str| {
                l["type"] == kind && l["face_ref"]["faceId"] == face_id.as_str()
            };
            for kind in ["blemish", "dark_circle"] {
                if layers.iter().any(|l| of_face(l, kind) && l["auto"] != true) {
                    continue;
                }
                let at = layers.iter().position(|l| of_face(l, kind));
                let params = if kind == "blemish" {
                    let mut spots = auto.spots.clone();
                    if let Some((_, old)) = blemish_layer(layers, &face_id) {
                        for spot in old.spots.into_iter().filter(|s| !s.selected) {
                            put_spot(&mut spots, spot);
                        }
                    }
                    (!spots.is_empty()).then(|| {
                        serde_json::to_value(BlemishLayerParams {
                            amount: 100,
                            sensitivity: DEFAULT_SENSITIVITY,
                            keep_moles: true,
                            keep_freckles: true,
                            spots,
                        })
                    })
                } else {
                    auto.dark_circle
                        .map(|amount| serde_json::to_value(DarkCircleParams { amount }))
                };
                let Some(params) = params else {
                    if let Some(at) = at {
                        layers.remove(at);
                    }
                    continue;
                };
                let id = at
                    .and_then(|i| layers[i]["id"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
                let ai = if kind == "blemish" {
                    auto.ai.clone()
                } else {
                    auto.dark_ai.clone()
                };
                let mut layer = new_layer(&id, kind, true, &auto.face, ai);
                layer.insert("params".into(), params.map_err(|_| unknown())?);
                ids.push(id);
                match at {
                    Some(at) => layers[at] = Value::Object(layer),
                    None => insert(layers, Value::Object(layer)),
                }
            }
        }
        Ok(())
    }

    /// `ret_layer_upsert` of `blemish` (amount, opacity, enabled) and `dark_circle`. Spots only
    /// change through `ret_blemish_apply`.
    #[allow(clippy::too_many_lines)] // one transaction: field checks in order
    pub(crate) fn blemish_layer_upsert(
        &self,
        input: &LayerInput,
    ) -> Result<LayerUpserted, IpcError> {
        let dark = input.kind == "dark_circle";
        if input.opacity.is_some_and(|o| o > 100) {
            return Err(bad("/layer/opacity"));
        }
        if input.mask_ref.is_some() {
            return Err(bad("/layer/maskRef"));
        }
        let patch = input
            .params
            .0
            .as_object()
            .ok_or_else(|| bad("/layer/params"))?;
        let (layer_id, params_version) = self.skin_commit(|layers, _| {
            let at = input
                .id
                .as_ref()
                .map(|id| {
                    layers
                        .iter()
                        .position(|l| l["id"] == id.as_str())
                        .ok_or_else(|| IpcError::new(ErrorCode::NotFound))
                })
                .transpose()?;
            let mut layer = match at {
                Some(at) if layers[at]["type"] != input.kind.as_str() => {
                    return Err(bad("/layer/type"));
                }
                Some(at) => layers[at].as_object().cloned().unwrap_or_default(),
                // A blemish layer is born with its spots, in `ret_blemish_apply`.
                None if !dark => return Err(bad("/layer/id")),
                None => {
                    let id = new_layer_id(self.id(), self.next_mask_op(), layers);
                    Map::from_iter([
                        ("id".into(), id.into()),
                        ("type".into(), "dark_circle".into()),
                    ])
                }
            };
            let mut params = layer
                .get("params")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for (key, value) in patch {
                let allowed = key == "amount" || (!dark && params.get(key) == Some(value));
                if !allowed {
                    return Err(bad(&format!("/layer/params/{key}")));
                }
                params.insert(key.clone(), value.clone());
            }
            let params = Value::Object(params);
            let ok = if dark {
                DarkCircleParams::deserialize(&params).is_ok_and(|p| p.validate().is_ok())
            } else {
                BlemishLayerParams::deserialize(&params).is_ok_and(|p| p.validate().is_ok())
            };
            if !ok {
                return Err(bad("/layer/params/amount"));
            }
            layer.insert("params".into(), params);
            layer.insert("auto".into(), false.into());
            if let Some(face) = &input.face_ref {
                check_face_ref(&face.0)?;
                layer.insert("face_ref".into(), face.0.clone());
            }
            if let Some(ai) = &input.ai {
                let classes = if dark {
                    json!(["under_eye_l", "under_eye_r"])
                } else {
                    json!(["face_skin", "protect"])
                };
                if ai.0["task"] != "face_parts"
                    || ai.0["classes"] != classes
                    || !ai.0["model"].as_str().is_some_and(|m| m.contains('@'))
                {
                    return Err(bad("/layer/ai"));
                }
                layer.insert("ai".into(), ai.0.clone());
            }
            for required in ["face_ref", "ai"] {
                if !layer.contains_key(required) {
                    return Err(bad(if required == "ai" {
                        "/layer/ai"
                    } else {
                        "/layer/faceRef"
                    }));
                }
            }
            if let Some(opacity) = input.opacity {
                layer.insert("opacity".into(), opacity.into());
            }
            if let Some(enabled) = input.enabled {
                layer.insert("enabled".into(), enabled.into());
            }
            let id = layer["id"].as_str().unwrap_or_default().to_owned();
            match at {
                Some(at) => layers[at] = Value::Object(layer),
                None => insert(layers, Value::Object(layer)),
            }
            Ok(id)
        })?;
        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback: false,
            feature_notices: Vec::new(),
            liquify_notices: Vec::new(),
            tone_notices: Vec::new(),
        })
    }
}

/// One face of the R02 share of `ret_apply_auto`.
pub(crate) struct AutoFace {
    face: Face,
    ai: Value,
    dark_ai: Value,
    spots: Vec<BlemishSpot>,
    dark_circle: Option<u8>,
}

/// Fills the R02 fields of the metrics from the stored layers (REQ-R02-23). The healed area is
/// the sum of the 1.6 r disks (overlaps counted twice) over the face skin. `dark_circle_dl`
/// comes from the backend's measurement, which sees the pixels.
#[allow(clippy::cast_possible_truncation)] // at most MAX_SPOTS spots
pub(crate) fn fill_metrics(
    metrics: &mut [SkinMetrics],
    backend: &dyn SkinBackend,
    params: &DevelopParams,
) {
    for m in metrics {
        let mut radii = Vec::new();
        for layer in &params.retouch.layers {
            if layer["type"] != "blemish"
                || layer["face_ref"]["faceId"] != m.face_id.as_str()
                || layer["enabled"] == false
            {
                continue;
            }
            if let Ok(p) = BlemishLayerParams::deserialize(&layer["params"])
                && p.amount > 0
            {
                radii.extend(p.spots.iter().filter(|s| s.selected).map(|s| s.r));
            }
        }
        m.blemish_healed = radii.len() as u32;
        let area: f32 = radii
            .iter()
            .map(|r| std::f32::consts::PI * (1.6 * r).powi(2))
            .sum();
        m.heal_area_pct = backend
            .skin_area(&m.face_id)
            .filter(|a| *a > 0.0)
            .map_or(0.0, |skin| (100.0 * area / skin).min(100.0));
        m.wrinkle_factor = 0.0;
    }
}

/// # Errors
/// As `require_faces` (SPEC-M03) and [`EditSession::blemish_detect`].
#[tauri::command]
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)] // Tauri arguments.
pub async fn ret_blemish_detect(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    jobs: State<'_, JobRegistry>,
    session_id: String,
    sensitivity: u8,
    keep_moles: bool,
    keep_freckles: Option<bool>,
    face_ids: Option<Vec<String>>,
) -> Result<BlemishDetectResponse, IpcError> {
    ipc_guard("ret_blemish_detect", || async {
        let session = sessions.get(&session_id)?;
        let faces = app
            .try_state::<Arc<FaceIpcState>>()
            .ok_or_else(invalid_state)?
            .require_faces(&session_id)?;
        let options = DetectOptions {
            sensitivity,
            keep_moles,
            keep_freckles: keep_freckles.unwrap_or(true),
        };
        session.blemish_detect(&jobs, &faces.faces, options, face_ids.as_deref())
    })
    .await
}

/// # Errors
/// See [`EditSession::blemish_apply`].
#[tauri::command]
pub async fn ret_blemish_apply(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    detection_id: String,
    proposal_ids: ProposalIds,
    deselected_ids: Option<Vec<String>>,
) -> Result<BlemishApplied, IpcError> {
    ipc_guard("ret_blemish_apply", || async {
        sessions.get(&session_id)?.blemish_apply(
            &detection_id,
            &proposal_ids,
            deselected_ids.as_deref().unwrap_or_default(),
        )
    })
    .await
}
