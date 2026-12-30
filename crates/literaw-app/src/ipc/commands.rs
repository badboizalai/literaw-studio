//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobRegistry};
use super::look;
use super::version::SessionRegistry;
use crate::export::estimate::{self, EstimateSamples, ExportEstimate, PreviewName};
use crate::export::job::{ExportRunner, ExportStarted};
use crate::export::presets::{self, PresetEntry};
use crate::library::Library;
use literaw_core::library::luts::LutLibrary;
use literaw_core::memory::{AtomicLedger, Category, LedgerSnapshot, MemoryLedger};
use literaw_io::export::ExportSettings;
use literaw_io::lut::{LutInputSpace, LutRecord};
use serde::Serialize;
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Liveness check used by UI bootstrap.
///
/// # Errors
/// Never fails today; the `IpcError` type fixes the wire contract.
#[tauri::command]
pub fn app_ping() -> Result<String, IpcError> {
    Ok("pong".to_owned())
}

/// One non-empty ledger category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct MemoryCategory {
    pub category: String,
    pub mb: u32,
    pub gpu: bool,
}

/// Response of `dev_memory_stats`, in MiB (DEC-162). Holds no paths (REQ-P11-28).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStats {
    pub ram_used_mb: u32,
    pub vram_used_mb: u32,
    pub by_category: Vec<MemoryCategory>,
    /// 0 = none, up to 4 = CPU executor (REQ-P11-11).
    pub degrade_step: u8,
}

impl From<LedgerSnapshot> for MemoryStats {
    fn from(s: LedgerSnapshot) -> Self {
        let mb = |bytes: u64| u32::try_from(bytes >> 20).unwrap_or(u32::MAX);
        let name = |c: Category| match c {
            Category::Mosaic => "mosaic",
            Category::Pyramid => "pyramid",
            Category::L0Tiles => "l0_tiles",
            Category::NodeCache => "node_cache",
            Category::Masks => "masks",
            Category::Export => "export",
            Category::EmbeddedPrefetch => "embedded_prefetch",
            Category::Staging => "staging",
        };
        Self {
            ram_used_mb: mb(s.ram_used),
            vram_used_mb: mb(s.vram_used),
            by_category: s
                .by_cat
                .into_iter()
                .map(|(cat, bytes, gpu)| MemoryCategory {
                    category: name(cat).to_owned(),
                    mb: mb(bytes),
                    gpu,
                })
                .collect(),
            degrade_step: s.degrade as u8,
        }
    }
}

/// Memory booked in the ledger, for diagnostics (REQ-P11-28).
///
/// # Errors
/// Never fails today; the `IpcError` type fixes the wire contract.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State by value.
pub fn dev_memory_stats(
    ledger: tauri::State<'_, Arc<AtomicLedger>>,
) -> Result<MemoryStats, IpcError> {
    Ok(ledger.snapshot().into())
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

/// Starts an export job for `image_ids` or `session_ids` with snapshotted parameters (REQ-P12-02).
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for bad settings or selection; `E_NOT_FOUND` for unknown ids;
/// `E_INVALID_STATE` until T-P11-19 mounts the Develop renderer.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_start(
    sessions: tauri::State<'_, SessionRegistry>,
    library: tauri::State<'_, Library>,
    jobs: tauri::State<'_, JobRegistry>,
    runner: tauri::State<'_, ExportRunner>,
    image_ids: Option<Vec<String>>,
    session_ids: Option<Vec<String>>,
    settings: ExportSettings,
) -> Result<ExportStarted, IpcError> {
    let sessions = sessions.inner().clone();
    let library = library.inner().clone();
    let jobs = jobs.inner().clone();
    let runner = runner.inner().clone();
    super::guard::ipc_guard("exp_start", || async move {
        blocking(move || {
            runner.start_export(
                &sessions,
                &library,
                &jobs,
                image_ids.as_deref(),
                session_ids.as_deref(),
                settings,
            )
        })
        .await
    })
    .await
}

/// Cancels a running export job and cleans up its temporary files (REQ-P12-19, REQ-F04-11).
///
/// # Errors
/// `E_NOT_FOUND` if the job is unknown or already finished; `E_INVALID_STATE` if already terminal.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_cancel(
    registry: tauri::State<'_, JobRegistry>,
    job_id: JobId,
) -> Result<(), IpcError> {
    let registry = registry.inner();
    ipc_guard_with_request("exp_cancel", &job_id, || async { registry.cancel(&job_id) }).await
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

/// Size and time of exporting `image_ids` with `settings` (REQ-P12-26).
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for bad settings; `E_INVALID_STATE` if no image has a render yet.
#[tauri::command]
pub async fn exp_estimate(
    samples: tauri::State<'_, EstimateSamples>,
    image_ids: Vec<String>,
    settings: ExportSettings,
) -> Result<ExportEstimate, IpcError> {
    let picked = samples.pick(&image_ids)?;
    blocking(move || estimate::estimate(&picked, image_ids.len(), &settings)).await
}

/// Name of the file `image_id` would be exported to (REQ-P12-25). Creates nothing.
///
/// shortcut: finds images with an open session only; ask the library index too once it is a Tauri
/// state (SPEC-U02).
///
/// # Errors
/// `E_NOT_FOUND` if the image is not open; `E_INVALID_ARG{path, reason}` for bad settings.
#[tauri::command]
pub async fn exp_preview_name(
    sessions: tauri::State<'_, SessionRegistry>,
    image_id: String,
    settings: ExportSettings,
) -> Result<PreviewName, IpcError> {
    let image = sessions
        .briefs()
        .iter()
        .filter(|b| b.image_id == image_id)
        .find_map(|b| Some(sessions.get(&b.session_id).ok()?.image_path()?.to_owned()))
        .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
    blocking(move || estimate::preview_name(&image, &settings)).await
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

/// Runs a blocking task off the UI thread (Hiến chương 3.4).
pub(super) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// `%APPDATA%/LiteRAW/luts` (SPEC-P08 REQ-P08-13; survives uninstall like presets).
pub(crate) fn lut_dir() -> Result<PathBuf, IpcError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    Ok(PathBuf::from(appdata).join("LiteRAW").join("luts"))
}

pub(crate) fn lut_library() -> Result<LutLibrary, IpcError> {
    look::open(lut_dir()?)
}

/// `%APPDATA%/LiteRAW/export-presets` (DEC-132; survives uninstall).
fn preset_dir() -> Result<PathBuf, IpcError> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    Ok(PathBuf::from(appdata)
        .join("LiteRAW")
        .join("export-presets"))
}
