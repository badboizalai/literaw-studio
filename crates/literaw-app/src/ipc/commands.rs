//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::IpcError;
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobRegistry};

/// Liveness check used by UI bootstrap.
///
/// # Errors
/// Never fails today; the `IpcError` type fixes the wire contract.
#[tauri::command]
pub fn app_ping() -> Result<String, IpcError> {
    Ok("pong".to_owned())
}

/// Cancels an active or queued job via its `CancellationToken` (REQ-F04-11).
///
/// # Errors
/// Returns `E_NOT_FOUND` if the job is unknown or already finished, `E_INVALID_STATE` if already
/// terminal, or `E_UNKNOWN` if an unexpected panic is caught at the IPC boundary (CHG-010).
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn job_cancel(
    registry: tauri::State<'_, JobRegistry>,
    job_id: JobId,
) -> Result<(), IpcError> {
    let registry = registry.inner();
    ipc_guard_with_request("job_cancel", &job_id, || async { registry.cancel(&job_id) }).await
}
