//! `lib_*` IPC commands (SPEC-U02 `contracts/library_ipc.rs`). Thin wrappers over
//! [`crate::library::Library`]; disk and database work runs off the IPC thread.

use std::path::PathBuf;
use std::sync::Arc;

use literaw_io::sidecar::SidecarWriter;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::i18n::folder_dialog_title;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{ipc_guard, ipc_guard_with_request};
use crate::ipc::jobs::{JobId, JobKind, JobRegistry};
use crate::library::meta_ops::{LibUpdated, MetaPatch};
use crate::library::prefetch::{ImageMetaView, Prefetcher};
use crate::library::thumbs::ThumbnailService;
use crate::library::undo::LibUndoResult;
use crate::library::{
    ColorLabel, Flag, FolderNode, ImagePage, ImageSummary, LibCacheInfo, LibFilter, LibSort,
    Library, OpenedPath, PickedFolder, RefreshCounts,
};

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// Native folder dialog; `None` when the user cancels.
///
/// # Errors
/// `E_PERMISSION` if the folder cannot be listed.
#[tauri::command]
pub async fn lib_pick_folder(
    app: AppHandle,
    library: State<'_, Library>,
) -> Result<Option<PickedFolder>, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_pick_folder", || {
        blocking(move || {
            app.dialog()
                .file()
                .set_title(folder_dialog_title(&app))
                .blocking_pick_folder()
                .map(|picked| {
                    let dir = picked
                        .into_path()
                        .map_err(|_| IpcError::new(ErrorCode::InvalidArg))?;
                    library.remember(&dir)
                })
                .transpose()
        })
    })
    .await
}

/// Opens a dropped or command-line path.
///
/// # Errors
/// As for [`Library::open_path`].
#[tauri::command]
pub async fn lib_open_path(
    library: State<'_, Library>,
    path: String,
) -> Result<OpenedPath, IpcError> {
    let library = library.inner().clone();
    ipc_guard_with_request("lib_open_path", &path.clone(), || {
        blocking(move || library.open_path(&PathBuf::from(path)))
    })
    .await
}

/// # Errors
/// As for [`Library::list_folders`].
#[tauri::command]
pub async fn lib_list_folders(library: State<'_, Library>) -> Result<Vec<FolderNode>, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_list_folders", || {
        blocking(move || library.list_folders())
    })
    .await
}

/// Starts a scan job; follow it with `job://*` and `lib://*`.
///
/// # Errors
/// Never fails here; scan errors arrive as `job://failed`.
#[tauri::command]
pub async fn lib_scan_folder(
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    folder_id: String,
    recursive: bool,
) -> Result<JobId, IpcError> {
    let library = library.inner().clone();
    let jobs = jobs.inner();
    ipc_guard("lib_scan_folder", || async move {
        let job = jobs.start(JobKind::Scan);
        let id = job.id().clone();
        tauri::async_runtime::spawn_blocking(move || {
            library.run_scan(job, &folder_id, recursive);
        });
        Ok::<_, IpcError>(id)
    })
    .await
}

/// # Errors
/// As for [`Library::list_images`].
#[tauri::command]
pub async fn lib_list_images(
    library: State<'_, Library>,
    folder_id: String,
    filter: LibFilter,
    sort: LibSort,
    offset: u32,
    limit: u32,
) -> Result<ImagePage, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_list_images", || {
        blocking(move || library.list_images(&folder_id, &filter, sort, offset, limit))
    })
    .await
}

/// Decodes the loupe previews of the neighbouring images into RAM (REQ-U02-16).
///
/// # Errors
/// `E_INVALID_ARG` for more than three ids.
#[tauri::command]
pub async fn lib_prefetch(app: AppHandle, image_ids: Vec<String>) -> Result<(), IpcError> {
    ipc_guard_with_request("lib_prefetch", &image_ids.clone(), || {
        // Without the thumbnail service there is nothing to warm.
        let run = app.try_state::<Prefetcher>().map(|p| p.claim());
        blocking(
            move || match (run, app.try_state::<Arc<ThumbnailService>>()) {
                (Some(run), Some(service)) => {
                    app.state::<Prefetcher>().run(run, &service, &image_ids)
                }
                _ => Ok(()),
            },
        )
    })
    .await
}

/// Info panel data; GPS and serials only with `include_location` (REQ-U02-17).
///
/// # Errors
/// As for [`Library::image_metadata`].
#[tauri::command]
pub async fn lib_get_metadata(
    library: State<'_, Library>,
    image_id: String,
    include_location: bool,
) -> Result<ImageMetaView, IpcError> {
    let library = library.inner().clone();
    ipc_guard_with_request("lib_get_metadata", &image_id.clone(), || {
        blocking(move || library.image_metadata(&image_id, include_location))
    })
    .await
}

/// # Errors
/// As for [`Library::summaries`].
#[tauri::command]
pub async fn lib_get_summary(
    library: State<'_, Library>,
    image_ids: Vec<String>,
) -> Result<Vec<ImageSummary>, IpcError> {
    let library = library.inner().clone();
    ipc_guard_with_request("lib_get_summary", &image_ids.clone(), || {
        blocking(move || library.summaries(&image_ids))
    })
    .await
}

/// # Errors
/// As for [`Library::refresh`].
#[tauri::command]
pub async fn lib_refresh(
    library: State<'_, Library>,
    folder_id: String,
) -> Result<RefreshCounts, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_refresh", || {
        blocking(move || library.refresh(&folder_id))
    })
    .await
}

/// Reverts the latest library operation of this session.
///
/// # Errors
/// As for [`Library::undo`].
#[tauri::command]
pub async fn lib_undo(library: State<'_, Library>) -> Result<LibUndoResult, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_undo", || blocking(move || library.undo())).await
}

/// # Errors
/// As for [`Library::redo`].
#[tauri::command]
pub async fn lib_redo(library: State<'_, Library>) -> Result<LibUndoResult, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_redo", || blocking(move || library.redo())).await
}

/// Stars 0..=5 for every listed image.
///
/// # Errors
/// As for [`Library::set_meta`].
#[tauri::command]
pub async fn lib_set_rating(
    library: State<'_, Library>,
    writer: State<'_, Arc<SidecarWriter>>,
    image_ids: Vec<String>,
    rating: u8,
) -> Result<LibUpdated, IpcError> {
    let library = library.inner().clone();
    let writer = writer.inner().clone();
    ipc_guard_with_request("lib_set_rating", &image_ids.clone(), || {
        blocking(move || library.set_meta(&writer, &image_ids, MetaPatch::Rating(rating)))
    })
    .await
}

/// Pick, reject or (`None`) no flag.
///
/// # Errors
/// As for [`Library::set_meta`].
#[tauri::command]
pub async fn lib_set_flag(
    library: State<'_, Library>,
    writer: State<'_, Arc<SidecarWriter>>,
    image_ids: Vec<String>,
    flag: Option<Flag>,
) -> Result<LibUpdated, IpcError> {
    let library = library.inner().clone();
    let writer = writer.inner().clone();
    ipc_guard_with_request("lib_set_flag", &image_ids.clone(), || {
        blocking(move || library.set_meta(&writer, &image_ids, MetaPatch::Flag(flag)))
    })
    .await
}

/// Colour label; `None` removes it.
///
/// # Errors
/// As for [`Library::set_meta`].
#[tauri::command]
pub async fn lib_set_label(
    library: State<'_, Library>,
    writer: State<'_, Arc<SidecarWriter>>,
    image_ids: Vec<String>,
    label: Option<ColorLabel>,
) -> Result<LibUpdated, IpcError> {
    let library = library.inner().clone();
    let writer = writer.inner().clone();
    ipc_guard_with_request("lib_set_label", &image_ids.clone(), || {
        blocking(move || library.set_meta(&writer, &image_ids, MetaPatch::Label(label)))
    })
    .await
}

/// Thumbnail cache size, configured limit, and entry count (REQ-U02-09).
///
/// # Errors
/// As for [`Library::cache_info`].
#[tauri::command]
pub async fn lib_cache_info(library: State<'_, Library>) -> Result<LibCacheInfo, IpcError> {
    let library = library.inner().clone();
    ipc_guard("lib_cache_info", || blocking(move || library.cache_info())).await
}
