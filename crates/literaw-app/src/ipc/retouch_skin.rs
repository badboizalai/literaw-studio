//! `ret_*` skin commands (SPEC-R01 `contracts/ipc-retouch-skin.md`, T-R01-10); the work is in
//! [`crate::session::skin`]. Arguments and metrics are never logged: they describe faces.

use std::sync::Arc;

use literaw_retouch::skin::SkinMode;
use literaw_retouch::skin::metrics::SkinMetrics;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::retouch_faces::FaceIpcState;
use super::version::SessionRegistry;
use crate::session::commands::ParamsJson;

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LayerUpserted {
    pub layer_id: String,
    pub params_version: u32,
    pub metrics: Vec<SkinMetricsDto>,
    pub scale_fallback: bool,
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
    pub faces: Vec<SkinMetricsDto>,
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
) -> Result<ApplyAutoResult, IpcError> {
    ipc_guard("ret_apply_auto", || async {
        let session = sessions.get(&session_id)?;
        let faces = app
            .try_state::<Arc<FaceIpcState>>()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .require_faces(&session_id)?;
        // shortcut: no context profile resolver yet, so `contextId` gives the level default
        // (the contract's answer for an unresolved profile); read its percentage here later.
        let _ = context_id;
        session.skin_apply_auto(&faces.faces, level, face_ids.as_deref(), None)
    })
    .await
}

/// # Errors
/// See [`skin_layer_upsert`](crate::session::edit_session::EditSession::skin_layer_upsert).
#[tauri::command]
pub async fn ret_layer_upsert(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    layer: LayerInput,
) -> Result<LayerUpserted, IpcError> {
    ipc_guard("ret_layer_upsert", || async {
        sessions.get(&session_id)?.skin_layer_upsert(&layer)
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
