//! `dev_open_image`, `dev_close_image`, `dev_set_viewport`, `dev_frame_consumed` (SPEC-P11
//! T-P11-20) and `dev_get_params`, `dev_set_params`, `dev_reset_params` (SPEC-P02 REQ-P02-06, -07, -08).

use std::sync::Arc;

use literaw_core::graph::Quality;
use literaw_core::params::{ParamError, ParamMeta, ResetScope, SourceKind, param_catalog};
use literaw_core::pyramid::level::{
    GpuTier, LevelChoice, LevelInput, PreviewQuality, select_level,
};
use literaw_io::sidecar::SidecarWriter;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tauri::State;
use tauri::ipc::Channel;

use super::close::close_session;
use super::frames::Previews;
use super::lens_db::LensDbHandle;
use super::open::{OpenImageResp, open_library_image};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{ParamsVersion, RenderQuality};
use crate::ipc::frames::Bin;
use crate::ipc::guard::{ipc_guard, ipc_guard_with_request};
use crate::ipc::version::SessionRegistry;
use crate::library::Library;

/// Params or a patch of them, with the `snake_case` keys of the sidecar. `unknown` in TypeScript:
/// specta refuses `Value` because its numbers may be 64-bit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct ParamsJson(#[specta(type = specta_typescript::Unknown)] pub Value);

/// Response of `dev_get_params`; `params` is sparse.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GetParamsResp {
    pub params: ParamsJson,
    pub params_version: u32,
    pub source_kind: SourceKind,
}

/// `scope` of `dev_reset_params`; `section` needs a `path`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ResetScopeDto {
    All,
    Section,
}

impl ResetScopeDto {
    /// Accepts `tone` and JSON Pointers (`/tone`, `/tone/shadows`).
    ///
    /// # Errors
    /// `E_INVALID_ARG{path:"path"}` for `section` without a `path`.
    pub fn with_path(self, path: Option<&str>) -> Result<ResetScope, IpcError> {
        match (self, path) {
            (Self::All, _) => Ok(ResetScope::All),
            (Self::Section, Some(p)) => {
                Ok(ResetScope::Path(format!("/{}", p.trim_start_matches('/'))))
            }
            (Self::Section, None) => {
                Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "path"))
            }
        }
    }
}

/// `E_INVALID_ARG{path, expected?, min?, max?, rule?}` (REQ-P02-07).
impl From<ParamError> for IpcError {
    fn from(e: ParamError) -> Self {
        let new = |path: String| Self::new(ErrorCode::InvalidArg).with_param("path", path.as_str());
        match e {
            ParamError::UnknownPath { path } => new(path),
            ParamError::Type { path, expected } => new(path).with_param("expected", expected),
            ParamError::Range { path, min, max } => {
                new(path).with_param("min", min).with_param("max", max)
            }
            ParamError::NonFinite { path } => new(path).with_param("expected", "finite number"),
            ParamError::Constraint { path, rule } => new(path).with_param("rule", rule),
        }
    }
}

/// Canvas size in device pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CanvasPx {
    pub w: u32,
    pub h: u32,
}

/// Runs `f` where it may wait for the disk.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// Opens an image of the library; returns before the RAW is decoded (REQ-P11-02). Each message of
/// `channel` is one frame (`SPEC-F02` `contracts/preview-sink.md` §2) and is followed by its
/// `dev://preview-frame`. The UI answers every frame with `dev_frame_consumed`.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown image or a missing file; `E_SIDECAR_CORRUPT`, `E_SIDECAR_WRITE`.
/// Decode errors arrive as `dev://open-failed`.
#[tauri::command]
pub async fn dev_open_image(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Library>,
    writer: State<'_, Arc<SidecarWriter>>,
    lens_db: State<'_, LensDbHandle>,
    previews: State<'_, Previews>,
    image_id: String,
    channel: Channel<Bin>,
) -> Result<OpenImageResp, IpcError> {
    let (sessions, library) = (sessions.inner().clone(), library.inner().clone());
    let (writer, lens_db) = (writer.inner().clone(), lens_db.inner().clone());
    let previews = previews.inner().clone();
    ipc_guard_with_request("dev_open_image", &image_id.clone(), || {
        blocking(move || {
            open_library_image(
                &sessions, &library, &writer, lens_db, &previews, image_id, channel,
            )
        })
    })
    .await
}

/// Closes an image: stops its decode and renders, writes its sidecar and frees its memory.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_SIDECAR_WRITE` if the sidecar is not written yet
/// (the image is closed even then, and the write is retried).
#[tauri::command]
pub async fn dev_close_image(
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    session_id: String,
) -> Result<(), IpcError> {
    let (sessions, writer) = (sessions.inner().clone(), writer.inner().clone());
    ipc_guard("dev_close_image", || {
        blocking(move || close_session(&sessions, &writer, &session_id))
    })
    .await
}

/// The UI is done with frame `generation` (`gen` of `dev://preview-frame`), drawn or dropped; the
/// next one is sent only then (ADR-012 C3). Ignored for a closed session or an older frame.
///
/// A command, not an event: Tauri can drop an event emitted while another thread emits.
///
/// # Errors
/// None of its own.
#[tauri::command]
pub async fn dev_frame_consumed(
    previews: State<'_, Previews>,
    session_id: String,
    generation: u32,
) -> Result<(), IpcError> {
    let previews = previews.inner().clone();
    ipc_guard("dev_frame_consumed", || async move {
        previews.consumed(&session_id, generation);
        Ok::<_, IpcError>(())
    })
    .await
}

/// Tells which part of frame V (L0 px) the canvas shows and at which `zoom` (1 = 100 % of device
/// pixels); picks the pyramid level to render (REQ-P11-06).
///
/// shortcut: a frame is always the whole image, L1 at the finest, so the region is only checked
/// and 100 % shows an enlarged L1; use it when L0 tiles are rendered (REQ-P11-07).
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path}` for an empty region or canvas,
/// or a zoom that is not positive.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // `05_API_CONTRACTS` §5
pub async fn dev_set_viewport(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    zoom: f32,
    canvas_px: CanvasPx,
    quality: RenderQuality,
) -> Result<(), IpcError> {
    let request = (&session_id, [x, y, w, h], zoom, canvas_px, quality);
    ipc_guard_with_request("dev_set_viewport", &request, || async {
        let session = sessions.get(&session_id)?;
        let invalid = |path| Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", path));
        if w == 0 || h == 0 {
            return invalid("w");
        }
        if canvas_px.w == 0 || canvas_px.h == 0 {
            return invalid("canvasPx");
        }
        if !(zoom.is_finite() && zoom > 0.0) {
            return invalid("zoom");
        }
        #[allow(clippy::cast_precision_loss)] // far below 2^24 px
        let level = select_level(&LevelInput {
            image_w: w,
            image_h: h,
            canvas_css_w: canvas_px.w as f32,
            canvas_css_h: canvas_px.h as f32,
            dpr: 1.0,
            zoom,
            // The scheduler makes drag-time frames coarser itself.
            quality: Quality::Settled,
            pref: PreviewQuality::Medium,
            tier: GpuTier::C,
        });
        let level = match level {
            LevelChoice::Pyramid(level) => level.max(1),
            LevelChoice::L0Tiles => 1,
        };
        session.set_level(
            level,
            match quality {
                RenderQuality::Interactive => Quality::Interactive,
                RenderQuality::Settled => Quality::Settled,
            },
        );
        Ok(())
    })
    .await
}
/// Current params of a session.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn dev_get_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<GetParamsResp, IpcError> {
    ipc_guard("dev_get_params", || async {
        Ok::<_, IpcError>(sessions.get(&session_id)?.params())
    })
    .await
}

/// Applies a JSON Merge Patch (RFC 7396) to the params, all or nothing; `null` means default.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path, …}` for the first bad path.
#[tauri::command]
pub async fn dev_set_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    patch: ParamsJson,
    label: Option<String>,
    coalesce_key: Option<String>,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("dev_set_params", &patch, || async {
        let session = sessions.get(&session_id)?;
        session.set_params(&patch.0, label, coalesce_key)
    })
    .await
}

/// Slider catalog for the session's source kind (REQ-P02-21).
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn dev_param_catalog(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<Vec<ParamMeta>, IpcError> {
    ipc_guard("dev_param_catalog", || async {
        let kind = sessions.get(&session_id)?.params().source_kind;
        Ok::<_, IpcError>(param_catalog(kind))
    })
    .await
}

/// Puts all params, or the section or leaf at `path`, back to default.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path}` for a missing or unknown path.
#[tauri::command]
pub async fn dev_reset_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    scope: ResetScopeDto,
    path: Option<String>,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("dev_reset_params", || async {
        let scope = scope.with_path(path.as_deref())?;
        sessions.get(&session_id)?.reset_params(&scope)
    })
    .await
}
