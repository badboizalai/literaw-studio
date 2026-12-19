//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::{ErrorCode, IpcError};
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
#[allow(clippy::needless_pass_by_value, clippy::unused_async)] // Tauri passes State/args by value; async matches contract until ipc_guard (T-F04-03).
pub async fn job_cancel(
    registry: tauri::State<'_, JobRegistry>,
    job_id: JobId,
) -> Result<(), IpcError> {
    // CHG-010: Tauri does not catch panics in async commands.
    // shortcut: replace with `ipc_guard` once T-F04-03 lands.
    let registry = registry.inner();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| registry.cancel(&job_id)))
        .unwrap_or_else(|_| Err(IpcError::new(ErrorCode::Unknown)))
}
