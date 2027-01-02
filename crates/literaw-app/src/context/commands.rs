//! Context commands (SPEC-L04, ipc-context.md). Selecting is metadata-only; `ctx_apply` edits.

use std::sync::Arc;
use std::time::Duration;

use literaw_core::params::SourceKind;
use literaw_core::raw::fast_hash_file;
use literaw_core::settings::{Settings, SettingsStore};
use literaw_io::context::{ApplyContextOpts, ContextCatalog, ContextId, ContextSummary};
use literaw_io::sidecar::{
    FileSoftLock, LockError, SidecarError, SidecarWriter, SoftLock, SourceInfo, load, sidecar_path,
    update_meta,
};
use literaw_preset::PresetLibrary;
use serde::Serialize;
use serde_json::Value;
use specta::Type;
use tauri::{AppHandle, Manager, State};

use super::{catalog, order};
use crate::batch::sidecar_code;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard};
use crate::ipc::retouch_faces::FaceIpcState;
use crate::ipc::version::SessionRegistry;
use crate::library::{BatchImage, Library};
use crate::session::open::PROCESS_VERSION;

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ContextSelectionResult {
    pub image_id: String,
    pub error: Option<IpcError>,
}

fn source(image: &BatchImage) -> IpcResult<SourceInfo> {
    let missing = |_| IpcError::new(ErrorCode::NotFound).with_param("what", "image");
    let meta = std::fs::metadata(&image.path).map_err(missing)?;
    if !meta.is_file() {
        return Err(IpcError::new(ErrorCode::NotFound).with_param("what", "image"));
    }
    Ok(SourceInfo {
        filename: image.filename.clone(),
        size: meta.len(),
        fast_hash: fast_hash_file(&image.path).map_err(missing)?.0,
        kind: if image.raw {
            SourceKind::Raw
        } else {
            SourceKind::Rgb
        },
        camera: None,
        orientation: image.orientation,
        extra: serde_json::Map::new(),
    })
}

fn suggested(catalog: &ContextCatalog, settings: &Settings) -> Option<ContextId> {
    let ids = settings.context.get("suggested_profiles")?.as_array()?;
    ids.iter()
        .filter_map(Value::as_str)
        .find_map(|id| catalog.get(id).map(|profile| profile.id.clone()))
}

/// Context of an open session from `EditSession::stored_context`.
pub(super) fn effective_context(
    catalog: &ContextCatalog,
    settings: &Settings,
    (is_new, id): &(bool, Option<String>),
) -> Option<ContextId> {
    if *is_new {
        suggested(catalog, settings)
    } else {
        catalog.resolve_stored_id(id.as_deref())
    }
}

fn read_context(
    sessions: &SessionRegistry,
    library: &Library,
    settings: &Settings,
    image_id: &str,
) -> IpcResult<Option<ContextId>> {
    let catalog = catalog()?;
    let image = library.batch_image(image_id)?;
    let _io = sessions.context_io();
    if let Some(session) = sessions.session_for_image(image_id)
        && let Some(stored) = session.stored_context()
    {
        return Ok(effective_context(catalog, settings, &stored));
    }
    let source = source(&image)?;
    let loaded = load(&sidecar_path(&image.path), &source.fast_hash, source.size)
        .map_err(|e| IpcError::new(sidecar_code(&e)))?;
    Ok(match loaded {
        Some(loaded) => catalog.resolve_stored_id(loaded.doc.meta.context_id.as_deref()),
        None => suggested(catalog, settings),
    })
}

fn write_context(
    sessions: &SessionRegistry,
    writer: &SidecarWriter,
    library: &Library,
    image_id: &str,
    context: Option<&str>,
) -> IpcResult<()> {
    let image = library.batch_image(image_id)?;
    let _io = sessions.context_io();
    let source = source(&image)?;
    let sidecar = sidecar_path(&image.path);
    let lock = FileSoftLock::new();
    let _guard = lock.acquire(&sidecar).map_err(|error| match error {
        LockError::Locked(_) => IpcError::new(ErrorCode::SidecarLocked),
        LockError::Io(kind) => IpcError::new(sidecar_code(&SidecarError::Write(kind))),
    })?;
    if let Some(session) = sessions.session_for_image(image_id) {
        return session.select_context(&image.path, &source, context);
    }
    let map_error = |e| IpcError::new(sidecar_code(&e));
    writer
        .flush(&image.path, Duration::from_millis(200))
        .map_err(map_error)?;
    let saved = load(&sidecar, &source.fast_hash, source.size).map_err(map_error)?;
    if saved.is_some_and(|loaded| loaded.doc.process_version > PROCESS_VERSION) {
        return Err(IpcError::new(ErrorCode::SidecarNewer));
    }
    update_meta(writer, &image.path, &source, |meta| {
        meta.context_id = context.map(str::to_owned);
    })
    .map_err(map_error)?;
    Ok(())
}

async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> IpcResult<T> + Send + 'static,
) -> IpcResult<T> {
    tauri::async_runtime::spawn_blocking(run)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

/// Profiles in UI order, with ids from the currently installed trend pack.
///
/// # Errors
/// Returns an IPC error if the catalog is unavailable.
#[tauri::command]
pub async fn ctx_list(library: State<'_, Arc<PresetLibrary>>) -> IpcResult<Vec<ContextSummary>> {
    let library = Arc::clone(library.inner());
    ipc_guard("ctx_list", move || {
        blocking(move || {
            Ok(catalog()?
                .profiles()
                .iter()
                .map(|profile| ContextSummary {
                    id: profile.id.clone(),
                    name_key: profile.name_key.clone(),
                    goal_key: profile.goal_key.clone(),
                    avoid_keys: profile.avoid.clone(),
                    level: order::retouch_level(profile),
                    icon: profile.ui.icon.clone(),
                    recommended_preset_ids: order::recommended(&library, profile),
                })
                .collect())
        })
    })
    .await
}

/// Resolves the current profile from the session or sidecar, or the U07 suggestion for a new image.
///
/// # Errors
/// Returns an IPC error if the indexed image or its sidecar cannot be read.
#[tauri::command]
pub async fn ctx_get(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Library>,
    settings: State<'_, Arc<SettingsStore>>,
    image_id: String,
) -> IpcResult<Option<ContextId>> {
    let (sessions, library, settings) = (
        sessions.inner().clone(),
        library.inner().clone(),
        Arc::clone(settings.inner()),
    );
    ipc_guard("ctx_get", move || {
        blocking(move || read_context(&sessions, &library, &settings.get(), &image_id))
    })
    .await
}

/// Selects a profile or clears it on each image independently.
///
/// # Errors
/// Returns `E_INVALID_ARG` for an unknown profile. Write errors are returned per image.
#[tauri::command]
pub async fn ctx_set_for_images(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Library>,
    writer: State<'_, Arc<SidecarWriter>>,
    image_ids: Vec<String>,
    context_id: Option<ContextId>,
) -> IpcResult<Vec<ContextSelectionResult>> {
    let (sessions, library, writer) = (
        sessions.inner().clone(),
        library.inner().clone(),
        Arc::clone(writer.inner()),
    );
    ipc_guard("ctx_set_for_images", move || {
        blocking(move || {
            let catalog = catalog()?;
            let context = context_id
                .as_ref()
                .map(|id| {
                    catalog
                        .get(id.as_str())
                        .map(|profile| profile.id.as_str())
                        .ok_or_else(|| {
                            IpcError::new(ErrorCode::InvalidArg).with_param("field", "context_id")
                        })
                })
                .transpose()?;
            Ok(image_ids
                .into_iter()
                .map(|image_id| ContextSelectionResult {
                    error: write_context(&sessions, &writer, &library, &image_id, context).err(),
                    image_id,
                })
                .collect())
        })
    })
    .await
}

/// Applies the context of the session in one undoable step; `null` when nothing changed.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open, else see [`apply`](super::apply::apply).
#[tauri::command]
pub async fn ctx_apply(
    app: AppHandle,
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    settings: State<'_, Arc<SettingsStore>>,
    session_id: String,
    opts: ApplyContextOpts,
) -> IpcResult<Option<u32>> {
    let (library, settings) = (Arc::clone(library.inner()), Arc::clone(settings.inner()));
    ipc_guard("ctx_apply", || async move {
        let session = sessions.get(&session_id)?;
        blocking(move || {
            let faces = || {
                app.try_state::<Arc<FaceIpcState>>()
                    .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?
                    .require_faces(&session_id)
                    .map_err(|e| match e.code {
                        // The session is open, only its analysis is not registered yet.
                        ErrorCode::NotFound => IpcError::new(ErrorCode::InvalidState),
                        _ => e,
                    })
            };
            super::apply::apply(
                &session,
                catalog()?,
                &library,
                &settings.get(),
                faces,
                &opts,
            )
        })
        .await
    })
    .await
}
