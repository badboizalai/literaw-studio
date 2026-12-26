//! Save a session snapshot or export a standalone preset (SPEC-L01, IPC §1).

use std::io::{self, Write};
use std::path::{Component, Path, Prefix};
use std::sync::Arc;

use literaw_core::error::CoreError;
use literaw_core::params::{PARAMS_SCHEMA_VERSION, SourceKind, param_catalog};
use literaw_io::export::encode::atomic::AtomicFile;
use literaw_preset::{
    Category, LibraryError, PRESET_SCHEMA_URL, PRESET_SCHEMA_VERSION, PresetClass, PresetGroup,
    PresetLibrary, PresetNameText, rule_of,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use tauri::State;

use super::library_commands::{blocking, map_err};
use super::pack_commands::PACK_SUFFIX;
use crate::ipc::commands::lut_library;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard};
use crate::ipc::version::SessionRegistry;

const JSON_SUFFIX: &str = ".literaw-preset.json";

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetSaveResponse {
    pub preset_id: String,
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PresetExportFormat {
    Json,
    Pack,
}

fn invalid_arg(path: &str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
}

fn io_error(err: io::Error) -> IpcError {
    if err.kind() == io::ErrorKind::AlreadyExists {
        return IpcError::new(ErrorCode::Permission);
    }
    IpcError::from(CoreError::Io(err))
}

fn retain_selected(value: &mut Value, path: &str, groups: &[PresetGroup]) -> bool {
    // The root field is the sole source for these three derived parameters (REQ-L01-10/11).
    if matches!(
        path,
        "/look/skin_protect" | "/look/skin_protect_scope" | "/presence/skin_protect"
    ) {
        return false;
    }
    if let Some((PresetClass::Yes | PresetClass::OptIn, Some(group))) = rule_of(path) {
        return groups.contains(&group);
    }
    value.as_object_mut().is_some_and(|fields| {
        fields.retain(|key, child| retain_selected(child, &format!("{path}/{key}"), groups));
        !fields.is_empty()
    })
}

#[allow(clippy::cast_possible_truncation)] // schema integer bounds fit in i64
fn quantize(params: &mut Value, kind: SourceKind) {
    for leaf in param_catalog(kind) {
        let (Some(step), Some(min), Some(max), Some(value)) = (
            leaf.step,
            leaf.min,
            leaf.max,
            params.pointer_mut(&leaf.path),
        ) else {
            continue;
        };
        let Some(number) = value.as_f64() else {
            continue;
        };
        let units = step.recip();
        let rounded = ((number * units).round() / units).clamp(min, max);
        *value = if value.is_f64() {
            Value::from(if rounded == 0.0 { 0.0 } else { rounded })
        } else {
            Value::from(rounded as i64)
        };
    }
}

/// Saves all selected preset leaves from the current session in the user library.
/// # Errors
/// Returns an IPC error for an invalid request, a missing session, or a library write failure.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn preset_save(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    session_id: String,
    name: PresetNameText,
    groups: Vec<PresetGroup>,
    category: Category,
    tags: Vec<String>,
    folder: Option<String>,
) -> IpcResult<PresetSaveResponse> {
    ipc_guard("preset_save", || async {
        if name.vi.trim().is_empty() {
            return Err(invalid_arg("name"));
        }
        let session = sessions.get(&session_id)?;
        let library = Arc::clone(library.inner());
        blocking(move || {
            let (snapshot, kind) = {
                let store = session.store();
                (store.get().clone(), store.kind())
            };
            let skin_protect = snapshot.look.skin_protect;
            // Serializing f32 directly preserves its shortest round-trip representation.
            let mut params = serde_json::to_vec(&snapshot)
                .and_then(|bytes| serde_json::from_slice(&bytes))
                .map_err(|err| io_error(io::Error::other(err)))?;
            retain_selected(&mut params, "", &groups);
            quantize(&mut params, kind);
            let mut preset = json!({
                "$schema": PRESET_SCHEMA_URL,
                "schema_version": PRESET_SCHEMA_VERSION,
                "version": "1.0.0",
                "name": name,
                "category": category,
                "tags": tags,
                "provenance": {"source": "user"},
                "amount_default": 100,
                "groups": groups,
                "params_schema_version": PARAMS_SCHEMA_VERSION,
                "params": params,
            });
            if groups.contains(&PresetGroup::Color) || groups.contains(&PresetGroup::Look) {
                preset["skin_protect"] = skin_protect.into();
            }
            let preset_id = library
                .save_user(preset, folder.as_deref())
                .map_err(|err| {
                    if let LibraryError::InvalidPreset(err) = err {
                        invalid_arg(err.pointer.trim_start_matches('/'))
                            .with_param("reason", err.reason)
                    } else {
                        map_err(err)
                    }
                })?;
            Ok(PresetSaveResponse { preset_id })
        })
        .await
    })
    .await
}

/// Exports one preset as canonical JSON without bundled assets, or presets as a `.literaw-pack`
/// that embeds user LUTs only with `include_user_lut` (REQ-L01-20).
/// # Errors
/// Returns an IPC error for invalid format, IDs or destination, a missing preset, or a write
/// failure. An existing destination is preserved.
#[tauri::command]
pub async fn preset_export(
    library: State<'_, Arc<PresetLibrary>>,
    preset_ids: Vec<String>,
    format: PresetExportFormat,
    path: String,
    include_user_lut: bool,
) -> IpcResult<()> {
    let library = Arc::clone(library.inner());
    ipc_guard("preset_export", move || {
        blocking(move || {
            let suffix = match format {
                PresetExportFormat::Json => JSON_SUFFIX,
                PresetExportFormat::Pack => PACK_SUFFIX,
            };
            let path = Path::new(&path);
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| name.to_ascii_lowercase().ends_with(suffix))
                .ok_or_else(|| invalid_arg("extension"))?;
            if !path.is_absolute()
                || name.contains([':', '\0'])
                || path.components().any(|part| match part {
                    Component::ParentDir => true,
                    Component::Prefix(prefix) => {
                        matches!(prefix.kind(), Prefix::DeviceNS(_) | Prefix::Verbatim(_))
                    }
                    _ => false,
                })
            {
                return Err(invalid_arg("path"));
            }
            let parent = path.parent().ok_or_else(|| invalid_arg("path"))?;
            if matches!(format, PresetExportFormat::Pack) {
                let luts = include_user_lut.then(lut_library).transpose()?;
                let unprotected = library
                    .export_pack(&preset_ids, luts.as_ref(), parent, name)
                    .map_err(|err| match err {
                        LibraryError::Io(err) => io_error(err),
                        err => map_err(err),
                    })?;
                if !unprotected.is_empty() {
                    // REQ-L01-10. The contract returns `null`, so the UI cannot show it yet.
                    tracing::warn!(
                        presets = unprotected.len(),
                        "exported pack has color/look presets without skin protection"
                    );
                }
                return Ok(());
            }
            // The LUT flag is for pack export. Standalone JSON always keeps only the LUT ID.
            let [id] = preset_ids.as_slice() else {
                return Err(invalid_arg("presetIds"));
            };
            let loaded = library.get(id).map_err(map_err)?;
            let mut preset = loaded.file;
            if preset.id != *id {
                return Err(IpcError::new(ErrorCode::NotFound));
            }
            if loaded.report.readonly_newer {
                return Err(IpcError::new(ErrorCode::Permission));
            }
            preset.assets.lut = None;
            preset.thumbnail = None;
            let mut json =
                serde_json::to_value(preset).map_err(|err| io_error(io::Error::other(err)))?;
            json.sort_all_objects();
            let bytes = serde_json::to_vec(&json).map_err(|err| io_error(io::Error::other(err)))?;
            let mut output = AtomicFile::create(parent, name).map_err(io_error)?;
            output.write_all(&bytes).map_err(io_error)?;
            output.commit(false).map_err(io_error)?;
            Ok(())
        })
    })
    .await
}
