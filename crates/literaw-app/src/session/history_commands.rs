//! History commands (REQ-P13-19) and session-level snapshot CRUD, restore, and "Về ảnh gốc" handlers (REQ-P13-21, REQ-P13-22).

use std::sync::PoisonError;
use std::time::Instant;

use literaw_core::params::ChangeSource;
use literaw_io::sidecar::{EntrySource, History, RecordResult, SidecarDoc, SnapshotError};
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri_specta::Event;

use super::commands::ParamsJson;
use super::edit_session::EditSession;

use crate::ipc::error::{ErrorCode, IpcError, ParamValue};
use crate::ipc::events::ParamsVersion;
use crate::ipc::guard::ipc_guard;
use crate::ipc::version::SessionRegistry;

/// Wire summary for `dev_snapshot_list` (contracts `sidecar_types.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSummary {
    pub id: String,
    pub name: String,
    pub created: String,
}

/// Wire response for `dev_snapshot_create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotCreateResult {
    pub snapshot_id: String,
}

/// Wire response for `dev_snapshot_restore` and `dev_reset_params{scope:'all'}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ParamsVersionResult {
    pub params_version: u64,
}

/// Maps [`SnapshotError`] to the IPC error contract (`E_INVALID_ARG{max:20}`, `E_NOT_FOUND`, …).
#[must_use]
pub fn map_snapshot_error(err: &SnapshotError) -> IpcError {
    match err {
        SnapshotError::LimitExceeded { max } => {
            let max_f = f64::from(u32::try_from(*max).unwrap_or(u32::MAX));
            IpcError::new(ErrorCode::InvalidArg).with_param("max", ParamValue::Num(max_f))
        }
        SnapshotError::EmptyName => IpcError::new(ErrorCode::InvalidArg),
        SnapshotError::NotFound(_) => IpcError::new(ErrorCode::NotFound),
        SnapshotError::Params(_) | SnapshotError::Patch(_) => {
            IpcError::new(ErrorCode::InvalidState)
        }
    }
}

/// Creates a snapshot on `doc` (REQ-P13-21).
///
/// # Errors
/// Returns `E_INVALID_ARG{max:20}` when the 20-snapshot limit is reached, or `E_INVALID_ARG`
/// when `name` is empty.
pub fn snapshot_create(doc: &mut SidecarDoc, name: &str) -> Result<SnapshotCreateResult, IpcError> {
    let snap = doc
        .create_snapshot(name)
        .map_err(|e| map_snapshot_error(&e))?;
    Ok(SnapshotCreateResult {
        snapshot_id: snap.id.clone(),
    })
}

/// Lists all snapshots on `doc` in creation order.
#[must_use]
pub fn snapshot_list(doc: &SidecarDoc) -> Vec<SnapshotSummary> {
    doc.list_snapshots()
        .iter()
        .map(|s| SnapshotSummary {
            id: s.id.clone(),
            name: s.name.clone(),
            created: s.created.clone(),
        })
        .collect()
}

/// Renames a snapshot by `id`.
///
/// # Errors
/// Returns `E_INVALID_ARG` if `new_name` is empty or `E_NOT_FOUND` if `id` does not exist.
pub fn snapshot_rename(doc: &mut SidecarDoc, id: &str, new_name: &str) -> Result<(), IpcError> {
    doc.rename_snapshot(id, new_name)
        .map_err(|e| map_snapshot_error(&e))
}

/// Deletes a snapshot by `id`.
///
/// # Errors
/// Returns `E_NOT_FOUND` if `id` does not exist.
pub fn snapshot_delete(doc: &mut SidecarDoc, id: &str) -> Result<(), IpcError> {
    doc.delete_snapshot(id).map_err(|e| map_snapshot_error(&e))
}

/// Restores a snapshot as an undoable History entry (`source: 'snapshot'`, REQ-P13-21) and bumps
/// `params_version` when the state changed.
///
/// # Errors
/// Returns `E_NOT_FOUND` if `id` does not exist or `E_INVALID_STATE` if the state is invalid.
pub fn snapshot_restore(
    doc: &mut SidecarDoc,
    id: &str,
    params_version: &mut u64,
    now: Instant,
) -> Result<ParamsVersionResult, IpcError> {
    let res = doc
        .restore_snapshot(id, now)
        .map_err(|e| map_snapshot_error(&e))?;
    if res != RecordResult::DroppedNoop {
        *params_version = params_version.saturating_add(1);
    }
    Ok(ParamsVersionResult {
        params_version: *params_version,
    })
}

/// Resets `params`/`masks`/`retouch`/`heal` to defaults ("Về ảnh gốc", REQ-P13-22) as an undoable
/// History entry while preserving snapshots and meta.
///
/// # Errors
/// Returns `E_INVALID_STATE` if the reset fails.
pub fn reset_to_original(
    doc: &mut SidecarDoc,
    params_version: &mut u64,
    now: Instant,
) -> Result<ParamsVersionResult, IpcError> {
    let res = doc
        .reset_to_original(now)
        .map_err(|e| map_snapshot_error(&e))?;
    if res != RecordResult::DroppedNoop {
        *params_version = params_version.saturating_add(1);
    }
    Ok(ParamsVersionResult {
        params_version: *params_version,
    })
}
/// Emitted after every History record, undo, redo and goto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type, Event)]
#[tauri_specta(event_name = "dev://history-changed")]
#[serde(rename_all = "camelCase")]
pub struct DevHistoryChanged {
    pub session_id: String,
    pub head: u32,
    pub count: u32,
    pub can_undo: bool,
    pub can_redo: bool,
}

impl DevHistoryChanged {
    pub(super) fn new(session_id: String, history: &History) -> Self {
        Self {
            session_id,
            head: to_u32(history.head()),
            count: to_u32(history.len()),
            can_undo: history.can_undo(),
            can_redo: history.can_redo(),
        }
    }
}

/// Response of `dev_undo`/`dev_redo`; `label_key` is `None` when there was nothing to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryStepResult {
    pub params_version: u32,
    pub label_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntrySummary {
    /// Stable id of the entry; not the index `dev_history_goto` takes.
    pub i: u32,
    pub label_key: String,
    pub label_params: Option<ParamsJson>,
    pub t: String,
    pub source: String,
}

/// Response of `dev_history_list`; `entries[..head]` are applied.
#[derive(Debug, Clone, Default, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryList {
    pub entries: Vec<HistoryEntrySummary>,
    pub head: u32,
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Undoes or redoes entry by entry until `head == index`; on failure nothing moves.
fn walk(doc: &mut SidecarDoc, index: usize) -> Result<(), SnapshotError> {
    let (start, params) = (doc.history.head(), doc.params.clone());
    while doc.history.head() != index {
        let step = if doc.history.head() > index {
            doc.undo()
        } else {
            doc.redo()
        };
        if let Err(e) = step {
            doc.history.goto(start);
            doc.params = params;
            return Err(e);
        }
    }
    Ok(())
}

impl EditSession {
    /// Moves History to the index `target(head, len)` picks and returns the new version with the
    /// label of the last entry crossed.
    fn move_head(
        &self,
        target: impl FnOnce(usize, usize) -> Result<usize, IpcError>,
    ) -> Result<HistoryStepResult, IpcError> {
        let mut label_key = None;
        let version = self.change(|store| {
            // A read-only session never gets here: `change` refuses it first.
            let autosave = self
                .autosave
                .as_ref()
                .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
            let mut autosave = autosave.lock().unwrap_or_else(PoisonError::into_inner);
            let head = autosave.doc.history.head();
            let index = target(head, autosave.doc.history.len())?;
            if index == head {
                return Ok(None);
            }
            walk(&mut autosave.doc, index).map_err(|e| map_snapshot_error(&e))?;
            let (crossed, source) = if index < head {
                (index, ChangeSource::Undo)
            } else {
                (index - 1, ChangeSource::Redo)
            };
            label_key = autosave
                .doc
                .history
                .entries
                .get(crossed)
                .map(|e| e.label_key.clone());
            let change = store.replace_all(autosave.doc.params.clone(), source)?;
            if change.is_none() {
                // No params event follows, but the head moved.
                autosave.save();
            }
            Ok::<_, IpcError>(change)
        })?;
        Ok(HistoryStepResult {
            params_version: version.params_version,
            label_key,
        })
    }

    /// # Errors
    /// The read-only code of the session, or `E_INVALID_STATE` without a sidecar.
    pub fn undo(&self) -> Result<HistoryStepResult, IpcError> {
        self.move_head(|head, _| Ok(head.saturating_sub(1)))
    }

    /// # Errors
    /// As [`Self::undo`].
    pub fn redo(&self) -> Result<HistoryStepResult, IpcError> {
        self.move_head(|head, len| Ok(len.min(head + 1)))
    }

    /// `index` is the number of applied entries, `0..=len`.
    ///
    /// # Errors
    /// `E_INVALID_ARG{path:"index"}` past the end, else as [`Self::undo`].
    pub fn history_goto(&self, index: u32) -> Result<ParamsVersion, IpcError> {
        let step = self.move_head(|_, len| {
            usize::try_from(index)
                .ok()
                .filter(|&i| i <= len)
                .ok_or_else(|| IpcError::new(ErrorCode::InvalidArg).with_param("path", "index"))
        })?;
        Ok(ParamsVersion {
            params_version: step.params_version,
        })
    }

    /// Empty for a session without a writable sidecar.
    #[must_use]
    pub fn history_list(&self) -> HistoryList {
        let Some(autosave) = &self.autosave else {
            return HistoryList::default();
        };
        let autosave = autosave.lock().unwrap_or_else(PoisonError::into_inner);
        let history = &autosave.doc.history;
        let entries = history.entries.iter().map(|e| HistoryEntrySummary {
            i: u32::try_from(e.i).unwrap_or(u32::MAX),
            label_key: e.label_key.clone(),
            label_params: e
                .label_params
                .clone()
                .map(|m| ParamsJson(serde_json::Value::Object(m))),
            t: e.t.clone(),
            source: match e.source {
                EntrySource::Ui => "ui",
                EntrySource::Preset => "preset",
                EntrySource::Auto => "auto",
                EntrySource::Reset => "reset",
                EntrySource::Snapshot => "snapshot",
            }
            .to_owned(),
        });
        HistoryList {
            entries: entries.collect(),
            head: to_u32(history.head()),
        }
    }
}

/// # Errors
/// `E_NOT_FOUND` if the session is not open, else see [`EditSession::undo`].
#[tauri::command]
pub async fn dev_undo(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<HistoryStepResult, IpcError> {
    ipc_guard("dev_undo", || async { sessions.get(&session_id)?.undo() }).await
}

/// # Errors
/// As [`dev_undo`].
#[tauri::command]
pub async fn dev_redo(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<HistoryStepResult, IpcError> {
    ipc_guard("dev_redo", || async { sessions.get(&session_id)?.redo() }).await
}

/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn dev_history_list(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<HistoryList, IpcError> {
    ipc_guard("dev_history_list", || async {
        Ok::<_, IpcError>(sessions.get(&session_id)?.history_list())
    })
    .await
}

/// # Errors
/// `E_NOT_FOUND` if the session is not open, else see [`EditSession::history_goto`].
#[tauri::command]
pub async fn dev_history_goto(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    index: u32,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("dev_history_goto", || async {
        sessions.get(&session_id)?.history_goto(index)
    })
    .await
}
