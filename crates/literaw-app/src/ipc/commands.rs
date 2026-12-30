//! IPC commands. Plain `#[tauri::command]`; tauri-specta reads the metadata (Tauri >= 2.13).
//! Commands live under `ipc::commands` (not the crate root) to avoid E0255 (CHG-010).
use super::error::{ErrorCode, IpcError};
use super::guard::ipc_guard_with_request;
use super::jobs::{JobId, JobRegistry};
use super::look;
use super::version::SessionRegistry;
use crate::export::estimate::{self, EstimateSamples, ExportEstimate, PreviewName};
use crate::export::job::{ExportRunner, ExportStarted};
use crate::export::pause::{ConflictChoice, PendingPrompt, ResumeAction, low_space};
use crate::export::pipeline::destination_dir;
use crate::export::presets::{self, PresetEntry};
use crate::library::Library;
use crate::net::models::free_space;
use crate::session::commands::ParamsJson;
use literaw_core::library::luts::LutLibrary;
use literaw_core::memory::{AtomicLedger, Category, LedgerSnapshot, MemoryLedger};
use literaw_io::export::ExportSettings;
use literaw_io::lut::{LutInputSpace, LutRecord};
use serde::Serialize;
use specta::Type;
use std::collections::BTreeMap;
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

/// Starts an export job, using the supplied params snapshot when present (REQ-P12-02, -29).
///
/// # Errors
/// `E_INVALID_ARG{path}` for bad settings, selection or snapshot; `E_NOT_FOUND` for unknown ids;
/// `E_INVALID_STATE` until T-P11-19 mounts the Develop renderer.
#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // Tauri passes State/args by value.
pub async fn exp_start(
    sessions: tauri::State<'_, SessionRegistry>,
    library: tauri::State<'_, Library>,
    jobs: tauri::State<'_, JobRegistry>,
    runner: tauri::State<'_, ExportRunner>,
    image_ids: Option<Vec<String>>,
    session_ids: Option<Vec<String>>,
    settings: ExportSettings,
    params_snapshot: Option<BTreeMap<String, ParamsJson>>,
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
                params_snapshot.as_ref(),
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

/// What a paused export job asks (REQ-P12-16, -18). The only way a file name leaves the job.
///
/// # Errors
/// `E_NOT_FOUND` if the job is unknown or over; `E_INVALID_STATE` if it is not waiting.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_pending_prompt(
    jobs: tauri::State<'_, JobRegistry>,
    runner: tauri::State<'_, ExportRunner>,
    job_id: JobId,
) -> Result<PendingPrompt, IpcError> {
    ipc_guard_with_request("exp_pending_prompt", &job_id, || async {
        runner.prompts().pending(&jobs, &job_id)
    })
    .await
}

/// Answers a `conflict` pause (REQ-P12-16); `apply_all` also covers the later conflicts of the job.
///
/// # Errors
/// `E_NOT_FOUND` if the job is unknown or over; `E_INVALID_STATE` if it waits for something else.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_resolve_conflict(
    jobs: tauri::State<'_, JobRegistry>,
    runner: tauri::State<'_, ExportRunner>,
    job_id: JobId,
    choice: ConflictChoice,
    apply_all: bool,
) -> Result<(), IpcError> {
    ipc_guard_with_request("exp_resolve_conflict", &job_id, || async {
        let prompts = runner.prompts();
        prompts.resolve_conflict(&jobs, &job_id, choice, apply_all)
    })
    .await
}

/// Answers a `disk` or `permission` pause (REQ-P12-18). The stopped image is exported again;
/// `folder` replaces the destination of the rest of the job.
///
/// # Errors
/// As [`exp_resolve_conflict`]; `E_INVALID_ARG{path, reason}` if `changeFolder` comes without an
/// absolute `folder`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_resume_after_error(
    jobs: tauri::State<'_, JobRegistry>,
    runner: tauri::State<'_, ExportRunner>,
    job_id: JobId,
    action: ResumeAction,
    folder: Option<String>,
) -> Result<(), IpcError> {
    ipc_guard_with_request("exp_resume_after_error", &job_id, || async {
        let folder = folder.map(PathBuf::from);
        let prompts = runner.prompts();
        prompts.resume_after_error(&jobs, &job_id, action, folder)
    })
    .await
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

/// Size and time of exporting `image_ids` with `settings` (REQ-P12-26), with a warning when the
/// destination may be too small (REQ-P12-18).
///
/// shortcut: a selection written next to its sources is checked against the drive of the first
/// image; sum per drive if selections across drives become common.
///
/// # Errors
/// `E_INVALID_ARG{path, reason}` for bad settings; `E_INVALID_STATE` if no image has a render yet.
#[tauri::command]
pub async fn exp_estimate(
    samples: tauri::State<'_, EstimateSamples>,
    sessions: tauri::State<'_, SessionRegistry>,
    library: tauri::State<'_, Library>,
    image_ids: Vec<String>,
    settings: ExportSettings,
) -> Result<ExportEstimate, IpcError> {
    let picked = samples.pick(&image_ids)?;
    let sessions = sessions.inner().clone();
    let library = library.inner().clone();
    blocking(move || {
        let mut found = estimate::estimate(&picked, image_ids.len(), &settings)?;
        let source = image_ids.first().and_then(|id| {
            open_image_path(&sessions, id).or_else(|| Some(library.batch_image(id).ok()?.path))
        });
        if let Ok(dir) = destination_dir(&settings.destination, source.as_deref()) {
            found.low_space = low_space(&dir, found.bytes, free_space);
        }
        Ok(found)
    })
    .await
}

fn open_image_path(sessions: &SessionRegistry, image_id: &str) -> Option<PathBuf> {
    let open = sessions.briefs();
    open.iter()
        .filter(|b| b.image_id == image_id)
        .find_map(|b| Some(sessions.get(&b.session_id).ok()?.image_path()?.to_owned()))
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
    let image =
        open_image_path(&sessions, &image_id).ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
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
