//! `ret_*` skin commands (SPEC-R01 `contracts/ipc-retouch-skin.md`, T-R01-10); the work is in
//! [`crate::session::skin`]. Arguments and metrics are never logged: they describe faces.

use std::sync::Arc;

use literaw_io::context::canonical_id;
use literaw_retouch::features::{CapHit, FeatureLayer, FeatureMetrics, FeatureNotice, FeatureSkip};
use literaw_retouch::guard::resolve;
use literaw_retouch::skin::SkinMode;
use literaw_retouch::skin::metrics::SkinMetrics;
use literaw_retouch::tone::TonePreset;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::retouch_faces::FaceIpcState;
use super::retouch_liquify::{LiquifyMetricsDto, LiquifyNoticeDto};
use super::version::SessionRegistry;
use crate::batch::resolve_context;
use crate::session::commands::ParamsJson;
use crate::session::skin::{LiquifyLayerKind, feature_kind, liquify_kind, tone_kind};

/// Automatic levels 1–3 (spec §6.1); level 0 deletes the automatic layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SkinLevel {
    Light,
    Natural,
    Studio,
}

impl SkinLevel {
    #[must_use]
    pub fn number(self) -> u8 {
        match self {
            Self::Light => 1,
            Self::Natural => 2,
            Self::Studio => 3,
        }
    }
}

/// Wire values of `skinTone` in `ret_apply_auto` (`contracts/ipc-retouch-tone.md` §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SkinToneWire {
    Keep,
    Cool,
    Warm,
    Cream,
    Honey,
}

impl SkinToneWire {
    /// Maps the IPC wire token to the stored R03/L01 preset id.
    #[must_use]
    pub const fn to_preset(self) -> TonePreset {
        match self {
            Self::Keep => TonePreset::Keep,
            Self::Cool => TonePreset::CoolWhite,
            Self::Warm => TonePreset::WarmWhite,
            Self::Cream => TonePreset::Cream,
            Self::Honey => TonePreset::Honey,
        }
    }

    /// Maps an L01 `retouch_recipe.skin_tone` stored id to the wire token.
    #[must_use]
    pub fn from_recipe_id(id: &str) -> Option<Self> {
        match id {
            "keep" => Some(Self::Keep),
            "cool_white" => Some(Self::Cool),
            "warm_white" => Some(Self::Warm),
            "cream" => Some(Self::Cream),
            "honey" => Some(Self::Honey),
            _ => None,
        }
    }
}

/// Decode the value inside the command so invalid input uses the F04 error envelope.
#[derive(Debug, Deserialize, Type)]
#[serde(transparent)]
#[specta(transparent)]
pub struct SkinToneArg(#[specta(type = SkinToneWire)] serde_json::Value);

impl SkinToneArg {
    fn parse(self) -> Result<SkinToneWire, IpcError> {
        serde_json::from_value(self.0)
            .map_err(|_| IpcError::new(ErrorCode::InvalidArg).with_param("path", "/skinTone"))
    }
}

/// Reason for an R03 info notice (`contracts/ipc-retouch-tone.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ToneNoticeReasonDto {
    CtxBlocked,
    BodyMaskUnavailable,
    AiLowConfidence,
}

/// Per-face R03 info notice returned by `ret_apply_auto` and `ret_layer_upsert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ToneNoticeDto {
    pub face_id: String,
    pub reason: ToneNoticeReasonDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SkinSkipReason {
    AiLowConfidence,
    FaceTooSmall,
    NoFace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFace {
    pub face_id: String,
    pub reason: SkinSkipReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SkinModeDto {
    Highpass,
    Freqsep,
    NeutralGray,
    Ai,
}

/// `SkinMetrics` of skin-common.md §5.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkinMetricsDto {
    pub face_id: String,
    pub trs: f32,
    pub trs_reliable: bool,
    pub entropy_ratio: f32,
    pub chroma_var_ratio: f32,
    pub uneven_reduction: f32,
    pub mean_dl: f32,
    pub mean_dlab: [f32; 3],
    pub face_neck_de: Option<[f32; 2]>,
    pub smoothing_pct: u8,
    pub level_effective: u8,
    pub mode: Option<SkinModeDto>,
    pub blemish_healed: u32,
    pub heal_area_pct: f32,
    pub wrinkle_factor: f32,
    pub dark_circle_dl: f32,
    pub tone_preset: Option<String>,
    pub tone_amount: u8,
}

impl SkinMetricsDto {
    /// `None` if a number is not finite: the wire never carries NaN or infinity.
    #[must_use]
    pub fn new(m: &SkinMetrics) -> Option<Self> {
        let numbers = [
            m.trs,
            m.entropy_ratio,
            m.chroma_var_ratio,
            m.uneven_reduction,
            m.mean_dl,
            m.heal_area_pct,
            m.wrinkle_factor,
            m.dark_circle_dl,
        ];
        numbers
            .iter()
            .chain(&m.mean_dlab)
            .chain(m.face_neck_de.iter().flatten())
            .all(|v| v.is_finite())
            .then(|| Self {
                face_id: m.face_id.clone(),
                trs: m.trs,
                trs_reliable: m.trs_reliable,
                entropy_ratio: m.entropy_ratio,
                chroma_var_ratio: m.chroma_var_ratio,
                uneven_reduction: m.uneven_reduction,
                mean_dl: m.mean_dl,
                mean_dlab: m.mean_dlab,
                face_neck_de: m.face_neck_de,
                smoothing_pct: m.smoothing_pct,
                level_effective: m.level_effective,
                mode: m.mode.map(|mode| match mode {
                    SkinMode::Highpass => SkinModeDto::Highpass,
                    SkinMode::Freqsep => SkinModeDto::Freqsep,
                    SkinMode::NeutralGray => SkinModeDto::NeutralGray,
                    SkinMode::Ai => SkinModeDto::Ai,
                }),
                blemish_healed: m.blemish_healed,
                heal_area_pct: m.heal_area_pct,
                wrinkle_factor: m.wrinkle_factor,
                dark_circle_dl: m.dark_circle_dl,
                tone_preset: m.tone_preset.clone(),
                tone_amount: m.tone_amount,
            })
    }
}

/// Wire copy of [`FeatureLayer`] (literaw-retouch has no specta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FeatureLayerDto {
    EyeEnhance,
    TeethWhiten,
    LipColor,
}

impl From<FeatureLayer> for FeatureLayerDto {
    fn from(value: FeatureLayer) -> Self {
        match value {
            FeatureLayer::EyeEnhance => Self::EyeEnhance,
            FeatureLayer::TeethWhiten => Self::TeethWhiten,
            FeatureLayer::LipColor => Self::LipColor,
        }
    }
}

/// Wire copy of [`FeatureSkip`] (literaw-retouch has no specta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FeatureSkipDto {
    TeethNotVisible,
    AiLowConfidence,
    FaceProfile,
    FaceTooSmall,
}

impl From<FeatureSkip> for FeatureSkipDto {
    fn from(value: FeatureSkip) -> Self {
        match value {
            FeatureSkip::TeethNotVisible => Self::TeethNotVisible,
            FeatureSkip::AiLowConfidence => Self::AiLowConfidence,
            FeatureSkip::FaceProfile => Self::FaceProfile,
            FeatureSkip::FaceTooSmall => Self::FaceTooSmall,
        }
    }
}

/// Wire copy of [`CapHit`] (literaw-retouch has no specta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CapHitDto {
    ScleraLMax,
    ScleraCFloor,
    IrisContrast,
    TeethLMax,
    TeethBFloor,
    Gamut,
}

impl From<CapHit> for CapHitDto {
    fn from(value: CapHit) -> Self {
        match value {
            CapHit::ScleraLMax => Self::ScleraLMax,
            CapHit::ScleraCFloor => Self::ScleraCFloor,
            CapHit::IrisContrast => Self::IrisContrast,
            CapHit::TeethLMax => Self::TeethLMax,
            CapHit::TeethBFloor => Self::TeethBFloor,
            CapHit::Gamut => Self::Gamut,
        }
    }
}

/// Info notice of one R04 layer of one face.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FeatureNoticeDto {
    pub face_id: String,
    #[serde(rename = "type")]
    pub layer: FeatureLayerDto,
    pub reason: FeatureSkipDto,
}

impl FeatureNoticeDto {
    #[must_use]
    pub fn new(n: &FeatureNotice) -> Self {
        Self {
            face_id: n.face_id.clone(),
            layer: n.layer.into(),
            reason: n.reason.into(),
        }
    }
}

/// `FeatureMetrics` of feature-color-math.md §6.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FeatureMetricsDto {
    pub face_id: String,
    pub sclera_l_star: Option<[f32; 2]>,
    pub sclera_dl_star: Option<f32>,
    pub sclera_c_ratio: Option<f32>,
    pub redness_reduction: Option<f32>,
    pub iris_dl_star: Option<f32>,
    pub iris_contrast_ratio: Option<f32>,
    pub teeth_l_star: Option<[f32; 2]>,
    pub teeth_l95: Option<f32>,
    pub teeth_b_star: Option<[f32; 2]>,
    pub yellow_reduction: Option<f32>,
    pub teeth_vs_sclera_dl: Option<f32>,
    pub lip_dh: Option<f32>,
    pub lip_c_ratio: Option<f32>,
    pub cap_hits: Vec<CapHitDto>,
}

impl FeatureMetricsDto {
    #[must_use]
    pub fn new(m: &FeatureMetrics) -> Self {
        Self {
            face_id: m.face_id.clone(),
            sclera_l_star: m.sclera_l_star,
            sclera_dl_star: m.sclera_dl_star,
            sclera_c_ratio: m.sclera_c_ratio,
            redness_reduction: m.redness_reduction,
            iris_dl_star: m.iris_dl_star,
            iris_contrast_ratio: m.iris_contrast_ratio,
            teeth_l_star: m.teeth_l_star,
            teeth_l95: m.teeth_l95,
            teeth_b_star: m.teeth_b_star,
            yellow_reduction: m.yellow_reduction,
            teeth_vs_sclera_dl: m.teeth_vs_sclera_dl,
            lip_dh: m.lip_dh,
            lip_c_ratio: m.lip_c_ratio,
            cap_hits: m.cap_hits.iter().map(|&c| c.into()).collect(),
        }
    }
}

/// `layer` of `ret_layer_upsert`.
#[derive(Debug, Clone, PartialEq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LayerInput {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    /// Layer params with the names of `skin_smooth.schema.json`.
    pub params: ParamsJson,
    pub face_ref: Option<ParamsJson>,
    pub ai: Option<ParamsJson>,
    pub mask_ref: Option<String>,
    pub opacity: Option<u8>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplyAutoResult {
    pub layer_ids: Vec<String>,
    pub params_version: u32,
    pub metrics: Vec<SkinMetricsDto>,
    pub skipped: Vec<SkippedFace>,
    pub feature_notices: Vec<FeatureNoticeDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tone_notices: Vec<ToneNoticeDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LayerUpserted {
    pub layer_id: String,
    pub params_version: u32,
    pub metrics: Vec<SkinMetricsDto>,
    pub scale_fallback: bool,
    pub feature_notices: Vec<FeatureNoticeDto>,
    pub liquify_notices: Vec<LiquifyNoticeDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tone_notices: Vec<ToneNoticeDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovedLayers {
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkinMetricsResp {
    pub trs: Option<f32>,
    /// Of the largest face; 0 while not measured (REQ-R06-23).
    pub plastic: f32,
    /// Highest effective level of all faces; 0 without one.
    pub level: u8,
    pub faces: Vec<SkinMetricsDto>,
    pub features: Vec<FeatureMetricsDto>,
    pub liquify: Vec<LiquifyMetricsDto>,
    pub image_line_bend_max_px: f32,
    pub image_line_bend_count: u32,
    pub liquify_notices: Vec<LiquifyNoticeDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    None,
    DnbObserve,
}

/// # Errors
/// As `require_faces` (SPEC-M03) and
/// [`skin_apply_auto`](crate::session::edit_session::EditSession::skin_apply_auto).
#[tauri::command]
pub async fn ret_apply_auto(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    level: SkinLevel,
    face_ids: Option<Vec<String>>,
    context_id: Option<String>,
    skin_tone: Option<SkinToneArg>,
) -> Result<ApplyAutoResult, IpcError> {
    ret_apply_auto_for(
        &app,
        &sessions,
        &session_id,
        level,
        face_ids.as_deref(),
        context_id.as_deref(),
        skin_tone,
    )
    .await
}

/// Shared handler for the desktop and the mock-runtime integration test.
///
/// # Errors
/// See `ret_apply_auto`.
pub async fn ret_apply_auto_for<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    sessions: &SessionRegistry,
    session_id: &str,
    level: SkinLevel,
    face_ids: Option<&[String]>,
    context_id: Option<&str>,
    skin_tone: Option<SkinToneArg>,
) -> Result<ApplyAutoResult, IpcError> {
    ipc_guard("ret_apply_auto", || async {
        let skin_tone = skin_tone.map(SkinToneArg::parse).transpose()?;
        let session = sessions.get(session_id)?;
        let faces = app
            .try_state::<Arc<FaceIpcState>>()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .require_faces(session_id)?;
        // The profile's caps hold the level the user picked (REQ-R06-20); without a profile the
        // level itself is the only cap.
        let context = context_id
            .and_then(canonical_id)
            .map(|id| resolve_context(Some(id)))
            .or_else(|| Some(session.guard_context()).filter(|c| c.id != "none"))
            .unwrap_or_else(|| resolve("none", None, Some(level.number())).context);
        session.retouch_apply_auto_with_tone(
            &faces.faces,
            level,
            face_ids,
            None,
            &context,
            skin_tone,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-INT-SKIN-070
    #[test]
    fn malformed_skin_tone_returns_an_ipc_error_with_path() -> Result<(), serde_json::Error> {
        for value in [serde_json::json!("porcelain"), serde_json::json!(42)] {
            let arg: SkinToneArg = serde_json::from_value(value)?;
            let err = arg.parse().expect_err("invalid skinTone");
            assert_eq!(err.code, ErrorCode::InvalidArg);
            assert_eq!(serde_json::to_value(err)?["params"]["path"], "/skinTone");
        }
        Ok(())
    }
}

/// # Errors
/// See [`skin_layer_upsert`](crate::session::edit_session::EditSession::skin_layer_upsert).
#[tauri::command]
pub async fn ret_layer_upsert(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    layer: LayerInput,
) -> Result<LayerUpserted, IpcError> {
    ipc_guard("ret_layer_upsert", || async {
        let session = sessions.get(&session_id)?;
        if let Some(kind) = liquify_kind(&layer.kind) {
            return match kind {
                LiquifyLayerKind::Manual => session.liquify_layer_upsert(&layer, &[]),
                LiquifyLayerKind::Face => {
                    let faces = app
                        .try_state::<Arc<FaceIpcState>>()
                        .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
                        .require_faces(&session_id)?;
                    session.liquify_layer_upsert(&layer, &faces.faces)
                }
            };
        }
        if tone_kind(&layer.kind) {
            let faces = app
                .try_state::<Arc<FaceIpcState>>()
                .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
                .require_faces(&session_id)?;
            return session.tone_layer_upsert(&layer, &faces.faces);
        }
        if feature_kind(&layer.kind).is_none() {
            return session.skin_layer_upsert(&layer);
        }
        let faces = app
            .try_state::<Arc<FaceIpcState>>()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .require_faces(&session_id)?;
        session.feature_layer_upsert(&layer, &faces.faces)
    })
    .await
}

/// # Errors
/// See [`skin_layer_delete`](crate::session::edit_session::EditSession::skin_layer_delete).
#[tauri::command]
pub async fn ret_layer_delete(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    layer_ids: Vec<String>,
) -> Result<RemovedLayers, IpcError> {
    ipc_guard("ret_layer_delete", || async {
        sessions.get(&session_id)?.skin_layer_delete(&layer_ids)
    })
    .await
}

/// # Errors
/// `E_NOT_FOUND` for an unknown session.
#[tauri::command]
pub async fn ret_get_metrics(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<SkinMetricsResp, IpcError> {
    ipc_guard("ret_get_metrics", || async {
        Ok::<_, IpcError>(sessions.get(&session_id)?.skin_metrics())
    })
    .await
}

/// # Errors
/// `E_NOT_FOUND` for an unknown session.
#[tauri::command]
pub async fn ret_set_overlay(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    overlay: OverlayKind,
) -> Result<(), IpcError> {
    ipc_guard("ret_set_overlay", || async {
        sessions.get(&session_id)?.skin_set_overlay(overlay);
        Ok::<_, IpcError>(())
    })
    .await
}
