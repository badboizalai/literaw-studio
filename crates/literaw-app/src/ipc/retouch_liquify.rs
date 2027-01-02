//! `ret_liquify_*` IPC commands and wire DTOs (SPEC-R05 T-R05-08, REQ-R05-09/15/16/22/26).
//!
//! Privacy (REQ-R05-26): dabs, landmarks, and overlay coordinates are never logged (custom `Debug`
//! redacts them; commands use `ipc_guard` and log only counts and timings).

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use literaw_retouch::liquify::{Limited, LiquifyBrushTool, LiquifyDab, LiquifyMetrics};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard;
use super::retouch_faces::FaceIpcState;
use super::version::SessionRegistry;
use crate::session::edit_session::EditSession;

/// Wire copy of [`Limited`] (`literaw-retouch` has no specta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LimitedDto {
    Fold,
    Identity,
}

impl From<Limited> for LimitedDto {
    fn from(value: Limited) -> Self {
        match value {
            Limited::Fold => Self::Fold,
            Limited::Identity => Self::Identity,
        }
    }
}

/// Wire copy of [`LiquifyMetrics`] (`liquify-models.md` §4).
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyMetricsDto {
    pub face_id: String,
    pub active: bool,
    pub eye_pct: [f32; 3],
    pub eye_distance_pct: f32,
    pub face_width_pct: f32,
    pub jaw_pct: f32,
    pub chin_pct: f32,
    pub nose_width_pct: f32,
    pub nose_length_pct: f32,
    pub mouth_pct: f32,
    pub smile_pct: f32,
    pub disp_max_pct: f32,
    pub id_drift: f32,
    pub asym_pct: f32,
    pub embed_sim: Option<f32>,
    pub line_bend_max_px: f32,
    pub line_bend_count: u32,
    pub lambda_eff: f32,
    pub limited: Vec<LimitedDto>,
}

impl LiquifyMetricsDto {
    /// `None` if any number is non-finite: the wire never carries NaN or infinity.
    #[must_use]
    pub fn new(m: &LiquifyMetrics) -> Option<Self> {
        let scalars = [
            m.eye_distance_pct,
            m.face_width_pct,
            m.jaw_pct,
            m.chin_pct,
            m.nose_width_pct,
            m.nose_length_pct,
            m.mouth_pct,
            m.smile_pct,
            m.disp_max_pct,
            m.id_drift,
            m.asym_pct,
            m.line_bend_max_px,
            m.lambda_eff,
        ];
        scalars
            .iter()
            .chain(&m.eye_pct)
            .chain(m.embed_sim.iter())
            .all(|v| v.is_finite())
            .then(|| Self {
                face_id: m.face_id.clone(),
                active: m.active,
                eye_pct: m.eye_pct,
                eye_distance_pct: m.eye_distance_pct,
                face_width_pct: m.face_width_pct,
                jaw_pct: m.jaw_pct,
                chin_pct: m.chin_pct,
                nose_width_pct: m.nose_width_pct,
                nose_length_pct: m.nose_length_pct,
                mouth_pct: m.mouth_pct,
                smile_pct: m.smile_pct,
                disp_max_pct: m.disp_max_pct,
                id_drift: m.id_drift,
                asym_pct: m.asym_pct,
                embed_sim: m.embed_sim,
                line_bend_max_px: m.line_bend_max_px,
                line_bend_count: m.line_bend_count,
                lambda_eff: m.lambda_eff,
                limited: m.limited.iter().map(|&l| l.into()).collect(),
            })
    }
}

/// Reason a liquify face layer is disabled/unbound or a manual grid is near its size limit
/// (`REQ-R05-15`, `REQ-R05-17`, spec §6.2 `common.liquify.*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LiquifyNoticeReasonDto {
    FaceProfile,
    FaceTooSmall,
    FaceCutByFrame,
    NoLandmarks,
    Unbound,
    ManualSizeWarn,
}

/// Status notice for one face or manual liquify layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyNoticeDto {
    pub face_id: Option<String>,
    pub reason: LiquifyNoticeReasonDto,
}

/// Wire copy of [`LiquifyBrushTool`] (`contracts/liquify_types.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LiquifyBrushToolDto {
    Push,
    Pucker,
    Bloat,
    Reconstruct,
}

impl From<LiquifyBrushToolDto> for LiquifyBrushTool {
    fn from(value: LiquifyBrushToolDto) -> Self {
        match value {
            LiquifyBrushToolDto::Push => Self::Push,
            LiquifyBrushToolDto::Pucker => Self::Pucker,
            LiquifyBrushToolDto::Bloat => Self::Bloat,
            LiquifyBrushToolDto::Reconstruct => Self::Reconstruct,
        }
    }
}

/// Wire copy of [`LiquifyDab`]. Custom `Debug` omits coordinates (`REQ-R05-26`).
#[derive(Clone, Copy, PartialEq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyDabDto {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
}

impl fmt::Debug for LiquifyDabDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LiquifyDabDto(<redacted>)")
    }
}

impl From<LiquifyDabDto> for LiquifyDab {
    fn from(d: LiquifyDabDto) -> Self {
        Self {
            x: d.x,
            y: d.y,
            dx: d.dx,
            dy: d.dy,
        }
    }
}

/// Response of `ret_liquify_brush_begin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyStrokeStarted {
    pub stroke_id: String,
}

/// Response of `ret_liquify_brush_append`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyBrushAppendResp {
    pub fold_limited: bool,
    pub clamped: bool,
}

/// Response of `ret_liquify_brush_end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyStrokeEnded {
    pub layer_id: String,
    pub params_version: u32,
    pub size_warning: bool,
}

/// Post-warp overlay geometry for `LandmarkOverlay.svelte` (`REQ-R05-22`).
/// Custom `Debug` omits coordinates (`REQ-R05-26`).
#[derive(Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyOverlayDto {
    pub face_id: String,
    pub control_points: Vec<[f32; 2]>,
    pub ellipse_points: Vec<[f32; 2]>,
}

impl fmt::Debug for LiquifyOverlayDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiquifyOverlayDto")
            .field("face_id", &self.face_id)
            .field("control_count", &self.control_points.len())
            .field("ellipse_count", &self.ellipse_points.len())
            .finish()
    }
}

fn session_of_stroke(
    sessions: &SessionRegistry,
    stroke_id: &str,
) -> Result<Arc<EditSession>, IpcError> {
    let session_id = stroke_id
        .rsplit_once('/')
        .map(|(id, _)| id)
        .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
    sessions.get(session_id)
}

/// Starts a manual liquify brush stroke (`REQ-R05-16`).
///
/// # Errors
/// `E_NOT_FOUND` for an unknown session; `E_INVALID_ARG` for invalid brush parameters; the
/// read-only code of the session.
#[tauri::command]
pub async fn ret_liquify_brush_begin(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    tool: LiquifyBrushToolDto,
    radius: f32,
    pressure: f32,
) -> Result<LiquifyStrokeStarted, IpcError> {
    ipc_guard("ret_liquify_brush_begin", || async {
        let start = Instant::now();
        let res = sessions
            .get(&session_id)?
            .liquify_brush_begin(tool.into(), radius, pressure);
        tracing::debug!(
            ms = start.elapsed().as_secs_f64() * 1000.0,
            ok = res.is_ok(),
            "ret_liquify_brush_begin"
        );
        res
    })
    .await
}

/// Appends a batch of dabs to an active manual liquify stroke (`REQ-R05-16`).
///
/// # Errors
/// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` for too many or non-finite dabs.
#[tauri::command]
pub async fn ret_liquify_brush_append(
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
    dabs: Vec<LiquifyDabDto>,
) -> Result<LiquifyBrushAppendResp, IpcError> {
    ipc_guard("ret_liquify_brush_append", || async {
        let start = Instant::now();
        let count = dabs.len();
        let converted: Vec<LiquifyDab> = dabs.into_iter().map(Into::into).collect();
        let res =
            session_of_stroke(&sessions, &stroke_id)?.liquify_brush_append(&stroke_id, &converted);
        tracing::debug!(
            dabs = count,
            ms = start.elapsed().as_secs_f64() * 1000.0,
            ok = res.is_ok(),
            "ret_liquify_brush_append"
        );
        res
    })
    .await
}

/// Commits an active manual liquify stroke as one History entry (`REQ-R05-16`, `REQ-R05-17`).
///
/// # Errors
/// `E_NOT_FOUND` for an unknown stroke; `E_INVALID_ARG` if the encoded grid exceeds 1 MiB.
#[tauri::command]
pub async fn ret_liquify_brush_end(
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<LiquifyStrokeEnded, IpcError> {
    ipc_guard("ret_liquify_brush_end", || async {
        let start = Instant::now();
        let res = session_of_stroke(&sessions, &stroke_id)?.liquify_brush_end(&stroke_id);
        tracing::debug!(
            ms = start.elapsed().as_secs_f64() * 1000.0,
            ok = res.is_ok(),
            "ret_liquify_brush_end"
        );
        res
    })
    .await
}

/// Cancels an active manual liquify stroke without committing (`REQ-R05-16`).
///
/// # Errors
/// `E_NOT_FOUND` for an unknown stroke.
#[tauri::command]
pub async fn ret_liquify_brush_cancel(
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<(), IpcError> {
    ipc_guard("ret_liquify_brush_cancel", || async {
        let start = Instant::now();
        let res = session_of_stroke(&sessions, &stroke_id)?.liquify_brush_cancel(&stroke_id);
        tracing::debug!(
            ms = start.elapsed().as_secs_f64() * 1000.0,
            ok = res.is_ok(),
            "ret_liquify_brush_cancel"
        );
        res
    })
    .await
}

/// Returns post-warp control points and influence ellipse for one face without changing
/// `paramsVersion` (`REQ-R05-22`).
///
/// # Errors
/// `E_NOT_FOUND` for an unknown session or face; `E_INVALID_STATE` when faces or landmarks are
/// unavailable.
#[tauri::command]
pub async fn ret_liquify_overlay(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    face_id: String,
) -> Result<LiquifyOverlayDto, IpcError> {
    ipc_guard("ret_liquify_overlay", || async {
        let start = Instant::now();
        let session = sessions.get(&session_id)?;
        let faces = app
            .try_state::<Arc<FaceIpcState>>()
            .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
            .require_faces(&session_id)?;
        let res = session.liquify_overlay(&faces.faces, &face_id);
        tracing::debug!(
            ms = start.elapsed().as_secs_f64() * 1000.0,
            ok = res.is_ok(),
            "ret_liquify_overlay"
        );
        res
    })
    .await
}
