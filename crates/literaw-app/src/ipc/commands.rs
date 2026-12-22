//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobRegistry};
use super::look;
use crate::export::presets::{self, PresetEntry};
use literaw_core::library::luts::LutLibrary;
use literaw_io::lut::{LutInputSpace, LutRecord};
use std::path::{Path, PathBuf};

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

/// Imports a `.cube` file into the LUT library (SPEC-P08 REQ-P08-13). Runs on a worker thread.
///
/// # Errors
/// `E_INVALID_ARG{path:"lut", reason, line?}` for a bad `.cube`; `E_NOT_FOUND`; I/O errors.
#[tauri::command]
pub async fn look_import_lut(
    path: String,
    input_space: Option<LutInputSpace>,
) -> Result<LutRecord, IpcError> {
    blocking(move || {
        let bytes = look::read_cube_file(Path::new(&path))?;
        let name = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("LUT")
            .to_owned();
        look::import_cube(
            &lut_library()?,
            &bytes,
            &name,
            input_space.unwrap_or(LutInputSpace::DisplaySrgb),
        )
    })
    .await
}

/// Imports raw `.cube` bytes (REQ-F04-12: no base64 on the wire).
///
/// # Errors
/// `E_INVALID_ARG{path:"lut", reason, line?}` for a bad `.cube`; I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn look_import_lut_bytes(
    bytes: Vec<u8>,
    name: String,
    input_space: Option<LutInputSpace>,
) -> Result<LutRecord, IpcError> {
    blocking(move || {
        look::import_cube(
            &lut_library()?,
            &bytes,
            &name,
            input_space.unwrap_or(LutInputSpace::DisplaySrgb),
        )
    })
    .await
}

/// Lists LUTs in the library.
///
/// # Errors
/// `E_UNKNOWN` without `APPDATA`; I/O errors.
#[tauri::command]
pub fn look_list() -> Result<Vec<LutRecord>, IpcError> {
    look::list(&lut_library()?)
}

/// Removes a LUT from the library.
///
/// # Errors
/// `E_NOT_FOUND` when the id is unknown.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the argument by value.
pub fn look_remove(id: String) -> Result<(), IpcError> {
    look::remove(&lut_library()?, &id)
}

/// Exports a library LUT to a `.cube` file.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown id; I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri deserializes the arguments by value.
pub async fn look_export_cube(id: String, path: String) -> Result<(), IpcError> {
    blocking(move || look::export_cube(&lut_library()?, &id, Path::new(&path))).await
}

/// Runs a blocking LUT task off the UI thread (Hiến chương 3.4).
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// `%APPDATA%/LiteRAW/luts` (SPEC-P08 REQ-P08-13; survives uninstall like presets).
fn lut_library() -> Result<LutLibrary, IpcError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    look::open(PathBuf::from(appdata).join("LiteRAW").join("luts"))
}

/// `%APPDATA%/LiteRAW/export-presets` (DEC-132; survives uninstall).
fn preset_dir() -> Result<PathBuf, IpcError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    Ok(PathBuf::from(appdata)
        .join("LiteRAW")
        .join("export-presets"))
}
