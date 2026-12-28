//! Hover preview of a preset (SPEC-L01 REQ-L01-18, IPC §1).

use std::sync::Arc;

use literaw_preset::{PresetGroup, PresetLibrary};
use serde::Serialize;
use specta::Type;
use tauri::State;

use super::commands::{checked_amount, load};
use super::library_commands::blocking;
use crate::ipc::guard::{IpcResult, ipc_guard};
use crate::ipc::version::SessionRegistry;

#[derive(Debug, Serialize, Type)]
pub struct PresetPreviewResponse {
    /// `gen` of the `dev://preview-frame` that shows the preset.
    #[serde(rename = "gen")]
    pub generation: u32,
}

/// Shows a preset on the open image without changing its params. The latest call wins.
///
/// # Errors
/// Invalid amount or preset, missing session or preset, or an image that is not decoded.
#[tauri::command]
pub async fn preset_preview(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    session_id: String,
    preset_id: String,
    amount: i32,
    groups: Option<Vec<PresetGroup>>,
) -> IpcResult<PresetPreviewResponse> {
    ipc_guard("preset_preview", || async {
        let session = sessions.get(&session_id)?;
        let ticket = session.preview_ticket();
        let library = Arc::clone(&library);
        blocking(move || {
            let amount = checked_amount(amount)?;
            let preset = load(&library, &preset_id)?;
            let generation = session.preview(ticket, |store| {
                preset.params(&session, store, groups.as_deref(), amount)
            })?;
            Ok(PresetPreviewResponse { generation })
        })
        .await
    })
    .await
}

/// Ends the preview and shows the edited image again.
///
/// # Errors
/// Missing session.
#[tauri::command]
pub async fn preset_preview_end(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> IpcResult<()> {
    ipc_guard("preset_preview_end", || async {
        let session = sessions.get(&session_id)?;
        let ticket = session.preview_ticket();
        blocking(move || {
            session.end_preview(ticket);
            Ok(())
        })
        .await
    })
    .await
}
