//! Preset library IPC commands (SPEC-L01 T-L01-06, `contracts/ipc-preset.md` §1).
//! Thin wrappers over [`literaw_preset::PresetLibrary`]; disk I/O runs off the IPC thread.

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};
use literaw_core::error::CoreError;
use literaw_preset::{
    LibraryError, LoadReport, PresetLibrary, PresetListFilter, PresetNameText, PresetSourceFilter,
    PresetSummary, ReportItem,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

/// Serialized `PresetFile` JSON for IPC (`contracts/ipc-preset.md` §1).
// Typed as `Any` for TS because `serde_json::Value` exposes 64-bit ints in specta (CHG-010).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[specta(transparent)]
pub struct PresetFileJson(#[specta(type = specta_typescript::Any)] pub serde_json::Value);

/// Non-blocking load finding item for IPC.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReportItemDto {
    pub path: String,
    pub reason_key: String,
    #[specta(type = Option<specta_typescript::Any>)]
    pub value: Option<serde_json::Value>,
}

impl From<ReportItem> for ReportItemDto {
    fn from(item: ReportItem) -> Self {
        Self {
            path: item.path,
            reason_key: item.reason_key,
            value: item.value,
        }
    }
}

/// Non-blocking load report for IPC (`contracts/ipc-preset.md` §1).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LoadReportDto {
    pub migrated_from: Option<u32>,
    pub readonly_newer: bool,
    pub ignored_paths: Vec<String>,
    pub clamped: Vec<ReportItemDto>,
}

impl From<LoadReport> for LoadReportDto {
    fn from(r: LoadReport) -> Self {
        Self {
            migrated_from: r.migrated_from,
            readonly_newer: r.readonly_newer,
            ignored_paths: r.ignored_paths,
            clamped: r.clamped.into_iter().map(Into::into).collect(),
        }
    }
}

/// Response of `preset_get` (`contracts/ipc-preset.md` §1).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetGetResponse {
    pub preset: PresetFileJson,
    pub report: LoadReportDto,
}

/// Response of `preset_import_file` (`contracts/ipc-preset.md` §1).
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetImportFileResponse {
    pub preset_id: String,
    pub report: LoadReportDto,
}

pub(super) fn map_err(err: LibraryError) -> IpcError {
    match err {
        LibraryError::NotFound => IpcError::new(ErrorCode::NotFound),
        LibraryError::ReadOnly => IpcError::new(ErrorCode::Permission),
        LibraryError::InvalidPreset(e) => IpcError::new(ErrorCode::PresetInvalid)
            .with_param("reason", e.reason)
            .with_param("pointer", e.pointer.as_str()),
        LibraryError::InvalidArg { path } => {
            IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
        }
        LibraryError::Io(io) => IpcError::from(CoreError::Io(io)),
        LibraryError::Trash(_) => IpcError::new(ErrorCode::Unknown),
    }
}

pub(super) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

fn validate_preset_import_path(path: &Path) -> Result<(), IpcError> {
    let ok = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(".literaw-preset.json"));
    if !ok {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "extension"));
    }
    Ok(())
}

/// Lists presets matching the optional filter criteria (REQ-L01-17).
/// A selected profile ranks that filtered list (REQ-L04-12).
///
/// # Errors
/// Returns `E_UNKNOWN` on an unexpected panic at the IPC boundary.
#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub async fn preset_list(
    library: State<'_, Arc<PresetLibrary>>,
    source: Option<PresetSourceFilter>,
    folder: Option<String>,
    tag: Option<String>,
    context: Option<String>,
    text: Option<String>,
    favorites_only: Option<bool>,
    rank_context_id: Option<String>,
) -> IpcResult<Vec<PresetSummary>> {
    let library = Arc::clone(library.inner());
    let filter = PresetListFilter {
        source,
        folder,
        tag,
        context,
        text,
        favorites_only,
    };
    ipc_guard("preset_list", move || {
        blocking(move || {
            let mut presets = library.list(&filter);
            if let Some(id) = rank_context_id
                && let Some(profile) = crate::context::catalog()?.get(&id)
            {
                let recommended = crate::context::order::recommended(&library, profile);
                crate::context::order::rank_presets(&mut presets, profile, &recommended);
            }
            Ok(presets)
        })
    })
    .await
}

/// Loads and validates a preset by id (REQ-L01-14).
///
/// # Errors
/// `E_NOT_FOUND`, `E_PRESET_INVALID`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_get(
    library: State<'_, Arc<PresetLibrary>>,
    preset_id: String,
) -> IpcResult<PresetGetResponse> {
    let library = Arc::clone(library.inner());
    let key = preset_id.clone();
    ipc_guard_with_request("preset_get", &key, move || {
        blocking(move || {
            let loaded = library.get(&preset_id).map_err(map_err)?;
            let value = serde_json::to_value(&loaded.file)
                .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
            Ok(PresetGetResponse {
                preset: PresetFileJson(value),
                report: loaded.report.into(),
            })
        })
    })
    .await
}

/// Imports a `.literaw-preset.json` file into the user preset library (REQ-L01-14, REQ-L01-15).
///
/// # Errors
/// `E_INVALID_ARG`, `E_NOT_FOUND`, `E_PRESET_INVALID`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_import_file(
    library: State<'_, Arc<PresetLibrary>>,
    path: String,
) -> IpcResult<PresetImportFileResponse> {
    let library = Arc::clone(library.inner());
    let key = path.clone();
    ipc_guard_with_request("preset_import_file", &key, move || {
        blocking(move || {
            let src = PathBuf::from(path);
            validate_preset_import_path(&src)?;
            let (preset_id, report) = library.import_file(&src).map_err(map_err)?;
            Ok(PresetImportFileResponse {
                preset_id,
                report: report.into(),
            })
        })
    })
    .await
}

/// Renames a user preset; system and pack presets return `E_PERMISSION` (REQ-L01-17).
///
/// # Errors
/// `E_NOT_FOUND`, `E_PERMISSION`, `E_INVALID_ARG`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_rename(
    library: State<'_, Arc<PresetLibrary>>,
    preset_id: String,
    name: PresetNameText,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    let key = preset_id.clone();
    ipc_guard_with_request("preset_rename", &key, move || {
        blocking(move || library.rename(&preset_id, name).map_err(map_err))
    })
    .await
}

/// Toggles favorite status for any preset in `order.json` (REQ-L01-17).
///
/// # Errors
/// `E_NOT_FOUND` or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_favorite(
    library: State<'_, Arc<PresetLibrary>>,
    preset_id: String,
    favorite: bool,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    let key = preset_id.clone();
    ipc_guard_with_request("preset_favorite", &key, move || {
        blocking(move || library.set_favorite(&preset_id, favorite).map_err(map_err))
    })
    .await
}

/// Moves a user preset into a subfolder (or root when `folder` is `None`); system and pack
/// presets return `E_PERMISSION` (REQ-L01-17).
///
/// # Errors
/// `E_NOT_FOUND`, `E_PERMISSION`, `E_INVALID_ARG`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_move(
    library: State<'_, Arc<PresetLibrary>>,
    preset_id: String,
    folder: Option<String>,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    let key = preset_id.clone();
    ipc_guard_with_request("preset_move", &key, move || {
        blocking(move || {
            library
                .move_to_folder(&preset_id, folder.as_deref())
                .map_err(map_err)
        })
    })
    .await
}

/// Persists drag-and-drop ordering in `order.json` (REQ-L01-17).
///
/// # Errors
/// I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_reorder(
    library: State<'_, Arc<PresetLibrary>>,
    preset_ids: Vec<String>,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    ipc_guard("preset_reorder", move || {
        blocking(move || library.reorder(&preset_ids).map_err(map_err))
    })
    .await
}

/// Moves a user preset to the OS Trash; system and pack presets return `E_PERMISSION` (REQ-L01-17).
///
/// # Errors
/// `E_NOT_FOUND`, `E_PERMISSION`, or I/O / Trash errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_delete(
    library: State<'_, Arc<PresetLibrary>>,
    preset_id: String,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    let key = preset_id.clone();
    ipc_guard_with_request("preset_delete", &key, move || {
        blocking(move || library.delete(&preset_id).map_err(map_err))
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use literaw_preset::LibraryDirs;
    use serde_json::json;
    use std::fs;
    use tauri::http::HeaderMap;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
    use tauri::webview::InvokeRequest;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    fn invoke(
        webview: &tauri::WebviewWindow<MockRuntime>,
        cmd: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, serde_json::Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        let req = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().unwrap(),
            body: InvokeBody::Json(body),
            headers: HeaderMap::new(),
            invoke_key: INVOKE_KEY.to_owned(),
        };
        get_ipc_response(webview, req).map(|b| match b {
            tauri::ipc::InvokeResponseBody::Json(s) => serde_json::from_str(&s).unwrap(),
            tauri::ipc::InvokeResponseBody::Raw(raw) => serde_json::from_slice(&raw).unwrap(),
        })
    }

    fn write_preset(dir: &Path, filename: &str, id: &str, name: &str) {
        let body = format!(
            r#"{{"schema_version":1,"id":"{id}","version":"1.0.0","name":{name},"category":"portrait","tags":["film"],"amount_default":80,"groups":["tone"],"params_schema_version":2,"params":{{"tone":{{"shadows":10}}}}}}"#
        );
        fs::write(dir.join(filename), body).unwrap();
    }

    // TC-INT-PRESET-004 (IPC layer): round-trip all 8 library commands and permission/validation errors.
    #[test]
    fn preset_library_ipc_commands_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = LibraryDirs {
            system_dir: tmp.path().join("system"),
            user_dir: tmp.path().join("user"),
            packs_dir: tmp.path().join("packs"),
        };
        fs::create_dir_all(&dirs.system_dir).unwrap();
        fs::create_dir_all(&dirs.user_dir).unwrap();
        fs::create_dir_all(&dirs.packs_dir).unwrap();
        write_preset(
            &dirs.system_dir,
            "sys_01.literaw-preset.json",
            "sys_01",
            r#"{"key":"preset.builtin.sys_01"}"#,
        );
        write_preset(
            &dirs.user_dir,
            "usr_01.literaw-preset.json",
            "usr_01",
            r#"{"vi":"Tone kém"}"#,
        );

        let lib = Arc::new(PresetLibrary::open(dirs));
        let app = mock_builder()
            .manage(lib)
            .invoke_handler(tauri::generate_handler![
                preset_list,
                preset_get,
                preset_import_file,
                preset_rename,
                preset_favorite,
                preset_move,
                preset_reorder,
                preset_delete,
            ])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();

        let list = invoke(&webview, "preset_list", json!({"text": "tone kem"})).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["id"], "usr_01");

        let got = invoke(&webview, "preset_get", json!({"presetId": "usr_01"})).unwrap();
        assert_eq!(got["preset"]["id"], "usr_01");

        // System preset delete -> E_PERMISSION.
        let err = invoke(&webview, "preset_delete", json!({"presetId": "sys_01"})).unwrap_err();
        assert_eq!(err["code"], "E_PERMISSION");

        // Non-preset extension -> E_INVALID_ARG.
        let bad_ext = tmp.path().join("notes.txt");
        fs::write(&bad_ext, "hi").unwrap();
        let err = invoke(
            &webview,
            "preset_import_file",
            json!({"path": bad_ext.to_str().unwrap()}),
        )
        .unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG");

        // Favorite + rename + move + reorder + delete user preset.
        invoke(
            &webview,
            "preset_favorite",
            json!({"presetId": "sys_01", "favorite": true}),
        )
        .unwrap();
        invoke(
            &webview,
            "preset_rename",
            json!({"presetId": "usr_01", "name": {"vi": "Mới"}}),
        )
        .unwrap();
        invoke(
            &webview,
            "preset_move",
            json!({"presetId": "usr_01", "folder": "wedding"}),
        )
        .unwrap();
        invoke(
            &webview,
            "preset_reorder",
            json!({"presetIds": ["usr_01", "sys_01"]}),
        )
        .unwrap();
        invoke(&webview, "preset_delete", json!({"presetId": "usr_01"})).unwrap();

        let remaining = invoke(&webview, "preset_list", json!({})).unwrap();
        assert_eq!(remaining.as_array().unwrap().len(), 1);
        assert_eq!(remaining[0]["id"], "sys_01");
        assert_eq!(remaining[0]["favorite"], true);
    }
}
