//! Session-level snapshot CRUD, restore, and "Về ảnh gốc" handlers (REQ-P13-21, REQ-P13-22).

use std::time::Instant;

use literaw_io::sidecar::{RecordResult, SidecarDoc, SnapshotError};
use serde::Serialize;

use crate::ipc::error::{ErrorCode, IpcError, ParamValue};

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
