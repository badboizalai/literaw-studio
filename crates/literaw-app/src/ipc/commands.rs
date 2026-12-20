//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobRegistry};
use crate::export::presets::{self, PresetEntry};
use std::path::PathBuf;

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

/// Built-in and user export presets (REQ-P12-24).
///
/// # Errors
/// `E_UNKNOWN` without `APPDATA`; `E_PRESET_INVALID` for a malformed built-in; I/O errors.
#[tauri::command]
pub fn exp_preset_list() -> Result<Vec<PresetEntry>, IpcError> {
    presets::list(&preset_dir()?)
}

/// Saves a user preset (atomic write).
///
/// # Errors
/// `E_PRESET_INVALID{reason, pointer}` for a bad id, a built-in id, or invalid settings.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the argument by value.
pub fn exp_preset_save(preset: PresetEntry) -> Result<PresetEntry, IpcError> {
    presets::save(&preset_dir()?, preset)
}

/// Deletes a user preset.
///
/// # Errors
/// `E_INVALID_ARG` for a built-in, `E_NOT_FOUND` when missing.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the argument by value.
pub fn exp_preset_delete(id: String) -> Result<(), IpcError> {
    presets::delete(&preset_dir()?, &id)
}

/// `%APPDATA%/LiteRAW/export-presets` (DEC-132; survives uninstall).
fn preset_dir() -> Result<PathBuf, IpcError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    Ok(PathBuf::from(appdata)
        .join("LiteRAW")
        .join("export-presets"))
}
