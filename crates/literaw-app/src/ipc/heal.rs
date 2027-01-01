//! `heal_*` commands (SPEC-M06 `contracts/ipc-heal.md`, T-M06-11); the work is in
//! [`crate::session::heal`]. Arguments are never logged: they hold image coordinates.

use std::sync::Arc;

use tauri::{AppHandle, State};

use super::error::IpcError;
use super::events::{ParamsVersion, emit_checked};
use super::guard::ipc_guard;
use super::version::SessionRegistry;
use crate::session::commands::ParamsJson;
use crate::session::edit_session::EditSession;
use crate::session::heal::{
    HealAddReq, HealAdded, HealCleared, HealList, HealMode, HealPicked, HealStrokeStarted,
    HealUpdated,
};

/// The open session `session_id`, sending `dev://heal-state` from now on.
fn session(
    app: &AppHandle,
    sessions: &SessionRegistry,
    session_id: &str,
) -> Result<Arc<EditSession>, IpcError> {
    let session = sessions.get(session_id)?;
    let app = app.clone();
    session.watch_heal(move |event| {
        if let Err(e) = emit_checked(&app, &event) {
            tracing::warn!(error = %e, "dev://heal-state not sent");
        }
    });
    Ok(session)
}

fn of_stroke(
    app: &AppHandle,
    sessions: &SessionRegistry,
    stroke_id: &str,
) -> Result<Arc<EditSession>, IpcError> {
    let id = stroke_id.rsplit_once('/').map_or("", |(id, _)| id);
    session(app, sessions, id)
}

/// # Errors
/// See [`EditSession::heal_add`].
#[tauri::command]
#[allow(clippy::too_many_arguments)] // the wire shape of the contract
pub async fn heal_add(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mode: HealMode,
    view_pt: [f32; 2],
    r: f32,
    feather: Option<f32>,
    opacity: Option<f32>,
    source_view_pt: Option<[f32; 2]>,
    engine: Option<String>,
) -> Result<HealAdded, IpcError> {
    ipc_guard("heal_add", || async {
        session(&app, &sessions, &session_id)?.heal_add(&HealAddReq {
            mode,
            view_pt,
            r,
            feather,
            opacity,
            source_view_pt,
            engine,
        })
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_stroke_begin`].
#[tauri::command]
#[allow(clippy::too_many_arguments)] // the wire shape of the contract
pub async fn heal_stroke_begin(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    mode: HealMode,
    r: f32,
    feather: Option<f32>,
    opacity: Option<f32>,
    source_view_pt: Option<[f32; 2]>,
    engine: Option<String>,
) -> Result<HealStrokeStarted, IpcError> {
    ipc_guard("heal_stroke_begin", || async {
        session(&app, &sessions, &session_id)?.heal_stroke_begin(&HealAddReq {
            mode,
            view_pt: [0.0; 2],
            r,
            feather,
            opacity,
            source_view_pt,
            engine,
        })
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_stroke_append`].
#[tauri::command]
pub async fn heal_stroke_append(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
    view_pts: Vec<[f32; 4]>,
) -> Result<(), IpcError> {
    ipc_guard("heal_stroke_append", || async {
        of_stroke(&app, &sessions, &stroke_id)?.heal_stroke_append(&stroke_id, &view_pts)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_stroke_end`].
#[tauri::command]
pub async fn heal_stroke_end(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<HealAdded, IpcError> {
    ipc_guard("heal_stroke_end", || async {
        of_stroke(&app, &sessions, &stroke_id)?.heal_stroke_end(&stroke_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_stroke_cancel`].
#[tauri::command]
pub async fn heal_stroke_cancel(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    stroke_id: String,
) -> Result<(), IpcError> {
    ipc_guard("heal_stroke_cancel", || async {
        of_stroke(&app, &sessions, &stroke_id)?.heal_stroke_cancel(&stroke_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_update`].
#[tauri::command]
pub async fn heal_update(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    op_id: String,
    patch: ParamsJson,
    coalesce_key: Option<String>,
) -> Result<HealUpdated, IpcError> {
    ipc_guard("heal_update", || async {
        session(&app, &sessions, &session_id)?.heal_update(&op_id, &patch.0, coalesce_key)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_pick_again`].
#[tauri::command]
pub async fn heal_pick_again(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    op_id: String,
) -> Result<HealPicked, IpcError> {
    ipc_guard("heal_pick_again", || async {
        session(&app, &sessions, &session_id)?.heal_pick_again(&op_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_remove_op`].
#[tauri::command]
pub async fn heal_remove_op(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    op_id: String,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("heal_remove_op", || async {
        session(&app, &sessions, &session_id)?.heal_remove_op(&op_id)
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_clear_all`].
#[tauri::command]
pub async fn heal_clear_all(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<HealCleared, IpcError> {
    ipc_guard("heal_clear_all", || async {
        session(&app, &sessions, &session_id)?.heal_clear_all()
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_list`].
#[tauri::command]
pub async fn heal_list(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<HealList, IpcError> {
    ipc_guard("heal_list", || async {
        session(&app, &sessions, &session_id)?.heal_list()
    })
    .await
}

/// # Errors
/// See [`EditSession::heal_cancel`].
#[tauri::command]
pub async fn heal_cancel(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    op_id: String,
) -> Result<(), IpcError> {
    ipc_guard("heal_cancel", || async {
        session(&app, &sessions, &session_id)?.heal_cancel(&op_id)
    })
    .await
}
