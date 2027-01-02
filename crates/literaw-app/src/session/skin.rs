//! SPEC-R01 T-R01-10: transactions of the `ret_*` commands (`contracts/ipc-retouch-skin.md`),
//! the skin metrics of the current params and the viewer-only observation layer.
//!
//! Every edit builds the whole `/retouch/layers` array and commits it as one params change, so
//! History, autosave and the render follow the usual path.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use literaw_ai::face::{Face, FaceId, FaceSet};
use literaw_ai::parsing::{Capability, MaskClass, MaskSet};
use literaw_core::mask::stroke_codec::decode as decode_points;
use literaw_core::params::heal::other_section_stroke_bytes;
use literaw_core::params::mask::STROKE_BUDGET_MAX;
use literaw_core::params::{ChangeSource, DevelopParams};
use literaw_retouch::features::FeatureMetrics;
use literaw_retouch::features::metrics::{FeatureCrop, FeatureMeter};
use literaw_retouch::guard::{
    FaceInputs, GuardInputs, LimitItem, LimitParams, LimitReport, LimitSource, ProposedLayer,
    ResolvedContext, limit, plastic_score, resolve,
};
use literaw_retouch::liquify::{EmbedConfig, FaceEmbedder, ImageLiquifyMetrics, LiquifyMetrics};
use literaw_retouch::skin::metrics::SkinMetrics;
use literaw_retouch::skin::{
    DnbManualParams, SkinLayer, SkinMode, SkinSmoothParams, decode_layer, level_defaults,
};
use literaw_retouch::tone::TonePreset;
use serde_json::{Map, Value, json};

use super::edit_session::EditSession;

mod features;
mod liquify;
mod production;
mod tone;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::retouch_blemish::{BlemishPlanes, Detection, fill_metrics};
use crate::ipc::retouch_faces::{format_face_id, parse_face_id};
use crate::ipc::retouch_liquify::{LiquifyMetricsDto, LiquifyNoticeDto};
use crate::ipc::retouch_skin::{
    ApplyAutoResult, FeatureMetricsDto, FeatureNoticeDto, LayerInput, LayerUpserted, OverlayKind,
    RemovedLayers, SkinLevel, SkinMetricsDto, SkinMetricsResp, SkinSkipReason, SkinToneWire,
    SkippedFace,
};
pub(crate) use features::feature_kind;
use features::{auto_features, insert_layer, write_auto_features};
use liquify::{ActiveLiquifyStroke, measure_liquify};
pub use liquify::{
    LiquifyConfirmSummary, LiquifyLineData, LiquifySource, LiquifySyncDecision,
    face_ineligible_reason,
};
pub(crate) use liquify::{LiquifyLayerKind, liquify_kind};
pub(super) use production::install_retouch;
pub(crate) use production::{RetouchReady, SessionRetouch};
pub(crate) use tone::tone_kind;
use tone::{plan_auto_tone, tone_requested, upsert_auto_layer, write_auto_tone};

/// Face width of the observation crop (feature-color-math.md §6).
const FEATURE_CROP_W: f32 = 384.0;
const LABEL: &str = "common.history.skin_retouch";
/// Quiet time after the last edit before the metrics are measured.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// What each automatic layer of `ret_apply_auto` asks for before the context caps.
fn auto_requested<'a>(
    skin_faces: impl Iterator<Item = &'a str>,
    features: &[(&Face, LimitParams)],
    smooth: &SkinSmoothParams,
    tone: &[(&'static str, LimitParams)],
) -> Vec<(&'static str, String, LimitParams)> {
    let mut requested = Vec::new();
    for face_id in skin_faces {
        requested.push((
            "skin_smooth",
            face_id.to_owned(),
            LimitParams::SkinSmooth(smooth.clone()),
        ));
        for (kind, params) in tone {
            requested.push((*kind, face_id.to_owned(), params.clone()));
        }
    }
    for (face, params) in features {
        let kind = match params {
            LimitParams::EyeEnhance(_) => "eye_enhance",
            _ => "teeth_whiten",
        };
        requested.push((kind, format_face_id(face.face_id), params.clone()));
    }
    requested
}

/// Holds the requested values of the automatic layers to `context` (REQ-R06-20) and lists what
/// changed. Only `skin_smooth` is written here: the R03 and R04 writers already apply the same
/// caps.
fn limit_auto(
    layers: &mut [Value],
    requested: Vec<(&str, String, LimitParams)>,
    context: &ResolvedContext,
    source: LimitSource,
) -> Result<Vec<LimitItem>, IpcError> {
    let unknown = || IpcError::new(ErrorCode::Unknown);
    let proposed = requested
        .into_iter()
        .filter_map(|(kind, face_id, params)| {
            let index = layers.iter().position(|l| {
                l["type"] == kind && l["auto"] == true && l["face_ref"]["faceId"] == face_id
            })?;
            Some(ProposedLayer {
                index,
                face_id: Some(face_id),
                params,
            })
        })
        .collect();
    let (limited, report) = limit(source, proposed, context, None).map_err(|_| unknown())?;
    for layer in limited {
        if let LimitParams::SkinSmooth(p) = layer.params {
            layers[layer.index]["params"] = serde_json::to_value(p).map_err(|_| unknown())?;
        }
    }
    Ok(report.items)
}

/// The face-skin plane of one face.
#[derive(Debug, Clone)]
pub struct SkinPlane {
    pub low_confidence: bool,
    /// The `ai` block a layer on this plane stores (`task`, `classes`, `model`, `capability`).
    pub ai: Value,
}

/// What the analysis side of a session knows about skin.
pub trait SkinBackend: Send + Sync {
    /// `None` if the face has no face-skin plane.
    fn face_skin(&self, face: &Face) -> Option<SkinPlane>;

    /// Metrics of `params`, the largest face first.
    fn measure(&self, params: &DevelopParams) -> Vec<SkinMetrics>;

    /// The A04 masks of eyes, teeth and lips, if ready.
    fn feature_masks(&self) -> Option<Arc<MaskSet>> {
        None
    }

    /// Before/after pixels of one face at `face_width` for the R04 metrics.
    fn feature_crop(
        &self,
        _face_id: FaceId,
        _params: &DevelopParams,
        _face_width: f32,
    ) -> Option<FeatureCrop> {
        None
    }

    /// Key of the R02 detection input (N15 before the skin layers, and the masks); `None`
    /// while they are not ready.
    fn blemish_key(&self, _params: &DevelopParams) -> Option<[u8; 32]> {
        None
    }

    /// `None` if the face has no usable analysis.
    fn blemish_planes(&self, _params: &DevelopParams, _face: &Face) -> Option<BlemishPlanes> {
        None
    }

    /// Whether the R02 fairness gate allows automatic selection (REQ-R02-17).
    fn fairness_passed(&self) -> bool {
        false
    }

    /// Face-skin area in units of `W_f`², for `heal_area_pct`.
    fn skin_area(&self, _face_id: &str) -> Option<f32> {
        None
    }

    /// M03 faces used by R05 liquify metrics.
    fn liquify_faces(&self) -> Option<Arc<FaceSet>> {
        None
    }

    /// Cached background line segments and person-exclusion mask for R05.
    fn liquify_lines(&self) -> Option<LiquifyLineData> {
        None
    }

    /// Analysis/source image dimensions `(w, h)` for R05 manual grid and metrics.
    fn liquify_image_size(&self) -> Option<(u32, u32)> {
        None
    }

    /// Optional future face-embedding provider `(flag_enabled, provider)` (`REQ-R05-23`).
    /// Always `None` or `(false, _)` in v1.
    fn liquify_embedder(&self) -> Option<(bool, Arc<dyn FaceEmbedder>)> {
        None
    }

    /// Whether a `skin_tone` preset has passed the golden, Monk and BAP gates (`REQ-R03-17`).
    /// `TonePreset::Keep` is always allowed.
    fn tone_preset_allowed(&self, preset: TonePreset) -> bool {
        preset == TonePreset::Keep
    }

    /// Whether reliable `BodySkin` (and `Neck` when `needs_neck` is true) masks are available
    /// for `face` in a single-face photo (`REQ-R03-20`).
    fn body_skin_available(&self, face: &Face, needs_neck: bool) -> bool {
        let Some(masks) = self.feature_masks() else {
            return false;
        };
        if masks.capability <= Capability::Basic {
            return false;
        }
        let body_ok = masks
            .plane(MaskClass::BodySkin, None)
            .is_some_and(|p| !p.low_confidence && p.data.iter().any(|&a| a > 0));
        let neck_ok = !needs_neck
            || masks
                .plane(MaskClass::Neck, Some(&face.face_id))
                .is_some_and(|p| !p.low_confidence && p.data.iter().any(|&a| a > 0));
        body_ok && neck_ok
    }
}

type Installed = (Arc<dyn SkinBackend>, Sender<()>);

#[derive(Default)]
struct Measured {
    version: u32,
    skin: Vec<SkinMetrics>,
    features: Vec<FeatureMetrics>,
    liquify: Vec<LiquifyMetrics>,
    image_liquify: ImageLiquifyMetrics,
    liquify_notices: Vec<LiquifyNoticeDto>,
}

/// Per-session skin & retouch state.
#[derive(Default)]
pub(crate) struct SkinState {
    production: OnceLock<production::RetouchRegistration>,
    pub(super) backend: OnceLock<Installed>,
    /// `paramsVersion` measured last and its metrics.
    metrics: Mutex<Measured>,
    measurement_revision: AtomicU32,
    observe: AtomicBool,
    /// Latest R02 detection.
    pub(crate) detection: Mutex<Option<Arc<Detection>>>,
    liquify_strokes: Mutex<BTreeMap<u32, ActiveLiquifyStroke>>,
}

impl SkinState {
    fn metrics(&self) -> MutexGuard<'_, Measured> {
        self.metrics.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn liquify_strokes(&self) -> MutexGuard<'_, BTreeMap<u32, ActiveLiquifyStroke>> {
        self.liquify_strokes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The params changed. Runs under the store lock.
    pub(crate) fn changed(&self) {
        self.measurement_revision.fetch_add(1, Ordering::AcqRel);
        if let Some((_, wake)) = self.backend.get() {
            // The worker only ends with the session.
            let _ = wake.send(());
        }
    }
}

fn measure(session: &Weak<EditSession>, backend: &dyn SkinBackend, wake: &Receiver<()>) {
    let meter = FeatureMeter::new().ok();
    while wake.recv().is_ok() {
        while wake.recv_timeout(DEBOUNCE).is_ok() {}
        let Some(session) = session.upgrade() else {
            return;
        };
        if session.closed.is_cancelled() {
            return;
        }
        let (params, version, revision) = {
            let store = session.store();
            let revision = session.skin.measurement_revision.load(Ordering::Acquire);
            (store.get().clone(), store.rev(), revision)
        };
        let mut metrics = backend.measure(&params);
        fill_metrics(&mut metrics, backend, &params);
        let features = meter
            .as_ref()
            .map_or_else(Vec::new, |m| measure_features(m, backend, &params));
        let (liquify, image_liquify, liquify_notices) = if let Some(faces) = backend.liquify_faces()
        {
            let img_size = backend.liquify_image_size().unwrap_or((1024, 1024));
            let lines = backend.liquify_lines();
            let embed_holder = backend.liquify_embedder();
            let embed = match &embed_holder {
                Some((enabled, provider)) => EmbedConfig {
                    enabled: *enabled,
                    embedder: Some(provider.as_ref()),
                },
                None => EmbedConfig::default(),
            };
            measure_liquify(&params, &faces.faces, img_size, lines.as_ref(), embed)
        } else {
            (Vec::new(), ImageLiquifyMetrics::default(), Vec::new())
        };
        let inputs = guard_inputs(
            &params,
            &metrics,
            &features,
            &liquify,
            image_liquify.image_line_bend_count,
        );
        {
            let mut measured = session.skin.metrics();
            if session.closed.is_cancelled()
                || session.skin.measurement_revision.load(Ordering::Acquire) != revision
            {
                continue;
            }
            *measured = Measured {
                version,
                skin: metrics,
                features,
                liquify,
                image_liquify,
                liquify_notices,
            };
        }
        session.refresh_guard(version, &inputs);
    }
}

/// The R01..R05 measures of one version as SPEC-R06 inputs, faces in the order of the skin
/// metrics.
///
/// shortcut: no `skin_line_dev_deg` (G-06) until a backend gives skin chroma samples.
fn guard_inputs(
    params: &DevelopParams,
    skin: &[SkinMetrics],
    features: &[FeatureMetrics],
    liquify: &[LiquifyMetrics],
    bends: u32,
) -> GuardInputs {
    let mut seen = BTreeSet::new();
    let faces = skin
        .iter()
        .map(|m| &m.face_id)
        .chain(features.iter().map(|m| &m.face_id))
        .chain(liquify.iter().map(|m| &m.face_id))
        .filter(|id| seen.insert(id.as_str()))
        .map(|id| FaceInputs {
            face_id: id.clone(),
            skin: skin.iter().find(|m| &m.face_id == id).cloned(),
            features: features.iter().find(|m| &m.face_id == id).cloned(),
            liquify: liquify.iter().find(|m| &m.face_id == id).cloned(),
            skin_line_dev_deg: None,
        })
        .collect();
    GuardInputs {
        faces,
        grain_amount: u8::try_from(params.effects.grain.amount).ok(),
        image_line_bend_count: Some(bends),
        batch: None,
    }
}

fn measure_features(
    meter: &FeatureMeter,
    backend: &dyn SkinBackend,
    params: &DevelopParams,
) -> Vec<FeatureMetrics> {
    let Some(masks) = backend.feature_masks() else {
        return Vec::new();
    };
    masks
        .faces
        .iter()
        .filter_map(|face| {
            let crop = backend.feature_crop(face.face_id, params, FEATURE_CROP_W)?;
            meter.measure(format_face_id(face.face_id), &crop)
        })
        .collect()
}

fn bad(path: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
}

fn not_found() -> IpcError {
    IpcError::new(ErrorCode::NotFound)
}

pub(crate) fn new_layer_id(session: &str, n: u32, layers: &[Value]) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (0u32..=u32::MAX)
        .map(|salt| {
            let mut hash = blake3::Hasher::new();
            hash.update(session.as_bytes());
            hash.update(&n.to_le_bytes());
            hash.update(&salt.to_le_bytes());
            hash.update(&now.as_nanos().to_le_bytes());
            format!("r{}", &hash.finalize().to_hex()[..12])
        })
        .find(|id| layers.iter().all(|l| l["id"] != id.as_str()))
        .unwrap_or_default()
}

/// Each key of `params` must be a field of `defaults` that deserializes and passes `check`.
fn check_fields<T: serde::Serialize + serde::de::DeserializeOwned>(
    params: &Map<String, Value>,
    defaults: &T,
    check: impl Fn(&T) -> bool,
) -> Result<(), IpcError> {
    let base = serde_json::to_value(defaults).map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    for (key, value) in params {
        let mut one = base.clone();
        let known = one.get(key).is_some();
        one[key] = value.clone();
        if !known || !serde_json::from_value::<T>(one).is_ok_and(|p| check(&p)) {
            return Err(bad(&format!("/layer/params/{key}")));
        }
    }
    Ok(())
}

fn check_params(kind: &str, params: &Value, keeps_ai: bool) -> Result<(), IpcError> {
    let params = params.as_object().ok_or_else(|| bad("/layer/params"))?;
    let required: &[&str] = if kind == "skin_smooth" {
        &["mode", "amount", "texture"]
    } else {
        &["strokes"]
    };
    if let Some(name) = required.iter().find(|k| !params.contains_key(**k)) {
        return Err(bad(&format!("/layer/params/{name}")));
    }
    if kind == "skin_smooth" {
        if params["mode"] == "ai" && !keeps_ai {
            return Err(bad("/layer/params/mode"));
        }
        return check_fields(params, &SkinSmoothParams::default(), |p| {
            p.validate().is_ok()
        });
    }
    let none = DnbManualParams {
        skin_only: true,
        strokes: Vec::new(),
    };
    check_fields(params, &none, |p| p.validate().is_ok())?;
    for (i, stroke) in params["strokes"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let pts = stroke["pts"].as_str().unwrap_or_default();
        if decode_points(pts).is_err() {
            return Err(bad(&format!("/layer/params/strokes/{i}/pts")));
        }
    }
    Ok(())
}

fn is_face_id(id: &str) -> bool {
    let hex =
        (16..=32).contains(&id.len()) && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let legacy = id
        .strip_prefix("legacy:")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    hex || legacy
}

/// The `face_ref` of the sidecar schema.
pub(crate) fn check_face_ref(face: &Value) -> Result<(), IpcError> {
    let id = face["faceId"].as_str().filter(|id| is_face_id(id));
    let legacy = id.is_some_and(|id| id.starts_with("legacy:"));
    let bbox_ok = match face.get("bboxNorm") {
        Some(Value::Null) => legacy,
        Some(Value::Array(b)) => {
            !legacy
                && b.len() == 4
                && b.iter()
                    .all(|v| v.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v)))
        }
        _ => false,
    };
    (id.is_some() && bbox_ok)
        .then_some(())
        .ok_or_else(|| bad("/layer/faceRef"))
}

/// The `ai_mask_ref` of the sidecar schema, for face skin.
fn check_ai(ai: &Value) -> Result<(), IpcError> {
    let ok = ai["task"] == "face_parts"
        && ai["classes"] == json!(["face_skin"])
        && ai["model"].as_str().is_some_and(|m| m.contains('@'))
        && matches!(ai["capability"].as_str(), Some("full" | "lite" | "cpu"));
    ok.then_some(()).ok_or_else(|| bad("/layer/ai"))
}

/// The stored layer `input` makes of `old`, without its id.
fn build_layer(
    input: &LayerInput,
    old: Option<&Value>,
    params: &DevelopParams,
) -> Result<Map<String, Value>, IpcError> {
    let kind = input.kind.as_str();
    if !matches!(kind, "skin_smooth" | "dnb_manual") || old.is_some_and(|o| o["type"] != kind) {
        return Err(bad("/layer/type"));
    }
    let keeps_ai = old.is_some_and(
        |o| matches!(decode_layer(o), Ok(SkinLayer::SkinSmooth(Some(p))) if p.mode == SkinMode::Ai),
    );
    check_params(kind, &input.params.0, keeps_ai)?;
    if input.opacity.is_some_and(|o| o > 100) {
        return Err(bad("/layer/opacity"));
    }

    // Unknown fields of the stored layer survive (REQ-P13-04); the mask source is replaced.
    let mut layer = old.and_then(Value::as_object).cloned().unwrap_or_default();
    for key in ["face_ref", "ai", "mask", "algo"] {
        layer.remove(key);
    }
    layer.insert("type".into(), kind.into());
    layer.insert("params".into(), input.params.0.clone());
    if let Some(face) = &input.face_ref {
        check_face_ref(&face.0)?;
        layer.insert("face_ref".into(), face.0.clone());
    }
    if let Some(ai) = &input.ai {
        check_ai(&ai.0)?;
        layer.insert("ai".into(), ai.0.clone());
    }
    if let Some(mask) = &input.mask_ref {
        if !params.masks.iter().any(|m| m["id"] == mask.as_str()) {
            return Err(bad("/layer/maskRef"));
        }
        layer.insert("mask".into(), json!({"ref": mask}));
    }
    if let Some(opacity) = input.opacity {
        layer.insert("opacity".into(), opacity.into());
    }
    if let Some(enabled) = input.enabled {
        layer.insert("enabled".into(), enabled.into());
    }
    // What is left is the mask source: `ai` xor `mask`, `face_ref` with `ai`.
    decode_layer(&Value::Object(layer.clone())).map_err(|_| bad("/layer"))?;
    Ok(layer)
}

fn check_stroke_budget(params: &DevelopParams, layers: &[Value]) -> Result<(), IpcError> {
    let mut candidate = params.clone();
    candidate.retouch.layers = layers.to_vec();
    let heal: usize = candidate
        .heal
        .ops
        .iter()
        .map(literaw_core::params::heal::json_stroke_bytes)
        .sum();
    if other_section_stroke_bytes(&candidate).saturating_add(heal) > STROKE_BUDGET_MAX {
        return Err(bad("/layer/params/strokes"));
    }
    Ok(())
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in [0, 1]
pub(crate) fn bbox_norm(face: &Face) -> [f64; 4] {
    let b = face.bbox;
    [b.x, b.y, b.w, b.h].map(|v| (f64::from(v).clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0)
}

impl EditSession {
    /// Installs the skin analysis of the session and measures in the background; the first one
    /// stays.
    pub fn set_skin_backend(self: &Arc<Self>, backend: Arc<dyn SkinBackend>) {
        let (wake, woken) = channel();
        if self.skin.backend.set((backend.clone(), wake)).is_err() {
            return;
        }
        self.skin.changed();
        let session = Arc::downgrade(self);
        std::thread::spawn(move || measure(&session, backend.as_ref(), &woken));
    }

    pub(crate) fn skin_backend(&self) -> Option<Arc<dyn SkinBackend>> {
        self.skin
            .backend
            .get()
            .map(|(backend, _)| Arc::clone(backend))
    }

    /// Commits what `edit` makes of `/retouch/layers` as one History entry, or nothing.
    pub(crate) fn skin_commit<T>(
        &self,
        edit: impl FnOnce(&mut Vec<Value>, &DevelopParams) -> Result<T, IpcError>,
    ) -> Result<(T, u32), IpcError> {
        self.retouch_commit(LABEL, edit)
    }

    /// Commits `/retouch/layers` with the given History label as one History entry, or nothing.
    pub(super) fn retouch_commit<T>(
        &self,
        label: &str,
        edit: impl FnOnce(&mut Vec<Value>, &DevelopParams) -> Result<T, IpcError>,
    ) -> Result<(T, u32), IpcError> {
        let key = format!("skin:op:{}", self.next_mask_op());
        let mut out = None;
        let version = self.change(|store| {
            let params = store.get();
            let mut layers = params.retouch.layers.clone();
            out = Some(edit(&mut layers, params)?);
            if layers == params.retouch.layers {
                return Ok(None);
            }
            store
                .apply_merge_patch(
                    &json!({"retouch": {"layers": layers}}),
                    Some(label.to_owned()),
                    Some(key),
                    ChangeSource::Ui,
                )
                .map_err(IpcError::from)
        })?;
        let out = out.ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
        Ok((out, version.params_version))
    }

    /// [`retouch_apply_auto`](Self::retouch_apply_auto) without a context profile.
    ///
    /// # Errors
    /// As `retouch_apply_auto`.
    pub fn skin_apply_auto(
        &self,
        faces: &[Face],
        level: SkinLevel,
        face_ids: Option<&[String]>,
        ctx_smoothing_pct: Option<u8>,
    ) -> Result<ApplyAutoResult, IpcError> {
        let context = resolve("none", None, Some(level.number())).context;
        self.retouch_apply_auto(faces, level, face_ids, ctx_smoothing_pct, &context)
    }

    /// Automatic `skin_smooth`, R03 (`skin_redness`, `skin_even`, optional `skin_tone`),
    /// `eye_enhance`, `teeth_whiten`, and R02 layers per eligible face in one History step;
    /// manual layers stay.
    ///
    /// # Errors
    /// `E_INVALID_STATE` before the skin planes are ready; `E_INVALID_ARG` for an ungated
    /// `skin_tone`; the read-only code of the session.
    pub fn retouch_apply_auto(
        &self,
        faces: &[Face],
        level: SkinLevel,
        face_ids: Option<&[String]>,
        ctx_smoothing_pct: Option<u8>,
        context: &ResolvedContext,
    ) -> Result<ApplyAutoResult, IpcError> {
        self.retouch_apply_auto_with_tone(faces, level, face_ids, ctx_smoothing_pct, context, None)
    }

    /// [`retouch_apply_auto`](Self::retouch_apply_auto) with an optional explicit `skinTone`
    /// (`contracts/ipc-retouch-tone.md` §1).
    ///
    /// # Errors
    /// As [`retouch_apply_auto`](Self::retouch_apply_auto).
    pub fn retouch_apply_auto_with_tone(
        &self,
        faces: &[Face],
        level: SkinLevel,
        face_ids: Option<&[String]>,
        ctx_smoothing_pct: Option<u8>,
        context: &ResolvedContext,
        skin_tone: Option<SkinToneWire>,
    ) -> Result<ApplyAutoResult, IpcError> {
        self.retouch_apply_auto_scaled(
            faces,
            level,
            face_ids,
            ctx_smoothing_pct,
            context,
            skin_tone,
            None,
            1.0,
            LimitSource::Auto,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn retouch_apply_auto_scaled(
        &self,
        faces: &[Face],
        level: SkinLevel,
        face_ids: Option<&[String]>,
        ctx_smoothing_pct: Option<u8>,
        context: &ResolvedContext,
        skin_tone: Option<SkinToneWire>,
        tone_amount_override: Option<u8>,
        scale: f32,
        source: LimitSource,
    ) -> Result<ApplyAutoResult, IpcError> {
        let (backend, _) = self
            .skin
            .backend
            .get()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
        let defaults = level_defaults(level.number(), ctx_smoothing_pct)
            .ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
        let params =
            serde_json::to_value(&defaults).map_err(|_| IpcError::new(ErrorCode::Unknown))?;

        let mut skipped = Vec::new();
        let mut skip = |face_id: String, reason| skipped.push(SkippedFace { face_id, reason });
        let chosen: Vec<&Face> = match face_ids {
            None => faces.iter().collect(),
            Some(ids) => {
                let mut seen = BTreeSet::new();
                ids.iter()
                    .filter_map(|id| {
                        let found = parse_face_id(id)
                            .and_then(|want| faces.iter().find(|f| f.face_id == want));
                        if let Some(face) = found {
                            seen.insert(face.face_id.0).then_some(face)
                        } else {
                            skip(id.clone(), SkinSkipReason::NoFace);
                            None
                        }
                    })
                    .collect()
            }
        };
        let masks = backend.feature_masks();
        let (feature_targets, feature_notices) =
            auto_features(&chosen, masks.as_deref(), level.number());
        let mut targets = Vec::new();
        for &face in &chosen {
            let id = format_face_id(face.face_id);
            if face.face_w_px < 64.0 {
                skip(id, SkinSkipReason::FaceTooSmall);
                continue;
            }
            match backend.face_skin(face) {
                None => skip(id, SkinSkipReason::NoFace),
                Some(plane) if plane.low_confidence => skip(id, SkinSkipReason::AiLowConfidence),
                Some(plane) => targets.push((face, id, bbox_norm(face), plane.ai)),
            }
        }

        let tone_plan = plan_auto_tone(
            backend.as_ref(),
            faces.len(),
            &targets,
            level,
            context,
            skin_tone,
            tone_amount_override,
            scale,
        )?;
        let tone_notices = tone_plan.notices.clone();
        let blemish = self.blemish_plan_auto(backend.as_ref(), &chosen, context, &mut skipped)?;

        let requested = auto_requested(
            targets.iter().map(|t| t.1.as_str()),
            &feature_targets,
            &defaults,
            &tone_requested(level, skin_tone, tone_amount_override, scale),
        );
        let mut report = LimitReport {
            source,
            items: Vec::new(),
        };

        let (layer_ids, params_version) = self.skin_commit(|layers, _| {
            let mut ids = Vec::new();
            for (_, face_id, bbox, ai) in targets {
                ids.push(upsert_auto_layer(
                    self,
                    layers,
                    "skin_smooth",
                    &face_id,
                    bbox,
                    &ai,
                    params.clone(),
                ));
            }
            write_auto_tone(self, layers, tone_plan, &mut ids)?;
            write_auto_features(self, layers, feature_targets, context, &mut ids)?;
            self.blemish_write_auto(layers, blemish, &mut ids)?;
            report.items = limit_auto(layers, requested, context, source)?;
            Ok(ids)
        })?;
        self.report_limit(params_version, report);
        Ok(ApplyAutoResult {
            layer_ids,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            skipped,
            feature_notices: feature_notices.iter().map(FeatureNoticeDto::new).collect(),
            tone_notices,
        })
    }

    /// Adds a layer, or replaces the one with the same id.
    ///
    /// # Errors
    /// `E_INVALID_ARG` with a JSON Pointer `path`; `E_NOT_FOUND` for an unknown id; the
    /// read-only code of the session.
    pub fn skin_layer_upsert(&self, input: &LayerInput) -> Result<LayerUpserted, IpcError> {
        // R04 layers need the faces of `feature_layer_upsert`; without them only validation runs.
        if feature_kind(&input.kind).is_some() {
            return self.feature_layer_upsert(input, &[]);
        }
        if tone_kind(&input.kind) {
            return self.tone_layer_upsert(input, &[]);
        }
        if matches!(input.kind.as_str(), "blemish" | "dark_circle") {
            return self.blemish_layer_upsert(input);
        }
        if liquify_kind(&input.kind).is_some() {
            return self.liquify_layer_upsert(input, &[]);
        }
        let scale_fallback = input.mask_ref.is_some() && input.face_ref.is_none();
        let (layer_id, params_version) = self.skin_commit(|layers, params| {
            let at = input
                .id
                .as_ref()
                .map(|id| {
                    layers
                        .iter()
                        .position(|l| l["id"] == id.as_str())
                        .ok_or_else(not_found)
                })
                .transpose()?;
            let mut layer = build_layer(input, at.map(|i| &layers[i]), params)?;
            let id = input
                .id
                .clone()
                .unwrap_or_else(|| new_layer_id(self.id(), self.next_mask_op(), layers));
            layer.insert("id".into(), id.clone().into());
            match at {
                Some(i) => layers[i] = Value::Object(layer),
                None => insert_layer(layers, Value::Object(layer), &input.kind),
            }
            check_stroke_budget(params, layers)?;
            Ok(id)
        })?;
        Ok(LayerUpserted {
            layer_id,
            params_version,
            metrics: self.skin_metrics_of(params_version),
            scale_fallback,
            feature_notices: Vec::new(),
            liquify_notices: Vec::new(),
            tone_notices: Vec::new(),
        })
    }

    /// Removes all of `layer_ids`, or none.
    ///
    /// # Errors
    /// `E_NOT_FOUND` for an unknown id; the read-only code of the session.
    pub fn skin_layer_delete(&self, layer_ids: &[String]) -> Result<RemovedLayers, IpcError> {
        let ((), params_version) = self.skin_commit(|layers, _| {
            let known = |id: &String| layers.iter().any(|l| l["id"] == id.as_str());
            if !layer_ids.iter().all(known) {
                return Err(not_found());
            }
            layers.retain(|l| !layer_ids.iter().any(|id| l["id"] == id.as_str()));
            Ok(())
        })?;
        Ok(RemovedLayers { params_version })
    }

    /// "Khôi phục kết cấu {pct}" (REQ-R01-12): raises `texture` of every `skin_smooth` layer of
    /// the face, up to 100, in one History step.
    ///
    /// # Errors
    /// `E_NOT_FOUND` if the face has no readable layer; the read-only code of the session.
    pub fn skin_restore_texture(&self, face_id: &str, pct: u8) -> Result<RemovedLayers, IpcError> {
        let ((), params_version) = self.skin_commit(|layers, _| {
            let mut found = false;
            for layer in layers
                .iter_mut()
                .filter(|l| l["type"] == "skin_smooth" && l["face_ref"]["faceId"] == face_id)
            {
                let Ok(SkinLayer::SkinSmooth(Some(p))) = decode_layer(layer) else {
                    continue;
                };
                found = true;
                // A legacy layer gets the canonical names it was read as.
                if layer["params"].get("mode").is_none() {
                    layer["params"]["mode"] = json!(p.mode);
                    layer["params"]["amount"] = json!(p.amount);
                    layer["params"]["dnb"] = json!(p.dnb);
                }
                layer["params"]["texture"] = json!(p.texture.saturating_add(pct).min(100));
            }
            found.then_some(()).ok_or_else(not_found)
        })?;
        Ok(RemovedLayers { params_version })
    }

    pub(crate) fn skin_metrics_of(&self, version: u32) -> Vec<SkinMetricsDto> {
        let metrics = self.skin.metrics();
        if metrics.version != version {
            return Vec::new();
        }
        metrics
            .skin
            .iter()
            .filter_map(SkinMetricsDto::new)
            .collect()
    }

    /// Metrics of the current version, empty while it is not measured.
    #[must_use]
    pub fn skin_metrics(&self) -> SkinMetricsResp {
        let version = self.version();
        let faces = self.skin_metrics_of(version);
        let measured = self.skin.metrics();
        let current = if measured.version == version {
            measured.skin.as_slice()
        } else {
            &[]
        };
        let plastic = current.first().map_or(0.0, plastic_score);
        let level = current.iter().map(|m| m.level_effective).max().unwrap_or(0);
        let (features, liquify, image_liquify, liquify_notices) = if measured.version == version {
            (
                measured
                    .features
                    .iter()
                    .map(FeatureMetricsDto::new)
                    .collect(),
                measured
                    .liquify
                    .iter()
                    .filter_map(LiquifyMetricsDto::new)
                    .collect(),
                measured.image_liquify,
                measured.liquify_notices.clone(),
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                ImageLiquifyMetrics::default(),
                Vec::new(),
            )
        };
        SkinMetricsResp {
            trs: faces.first().map(|f| f.trs),
            plastic,
            level,
            faces,
            features,
            liquify,
            image_line_bend_max_px: image_liquify.image_line_bend_max_px,
            image_line_bend_count: image_liquify.image_line_bend_count,
            liquify_notices,
        }
    }

    /// Viewer state only: params, History and export do not change.
    pub fn skin_set_overlay(&self, overlay: OverlayKind) {
        let observe = overlay == OverlayKind::DnbObserve;
        if self.skin.observe.swap(observe, Ordering::SeqCst) != observe {
            self.request_rerender();
        }
    }

    #[must_use]
    pub fn skin_overlay(&self) -> OverlayKind {
        if self.skin.observe.load(Ordering::SeqCst) {
            OverlayKind::DnbObserve
        } else {
            OverlayKind::None
        }
    }
}
