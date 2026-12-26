//! Install and uninstall `.literaw-pack` files (SPEC-L01 T-L01-11, `contracts/ipc-preset.md` §1).

use std::path::Path;
use std::sync::Arc;

use literaw_preset::{PackImport, PackTrust, PresetLibrary};
use serde::Serialize;
use specta::Type;
use tauri::State;

use super::library_commands::{blocking, map_err};
use crate::ipc::commands::lut_dir;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};

pub(super) const PACK_SUFFIX: &str = ".literaw-pack";

#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PresetImportPackResponse {
    Installed {
        pack_id: String,
        imported: u32,
        trust: PackTrust,
    },
    /// Unknown source: nothing was written. Ask, then call again with `acceptUnverified`.
    NeedsConfirmation { pack_id: String },
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetUninstallPackResponse {
    pub removed: u32,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn import(
    library: &PresetLibrary,
    path: &Path,
    accept_unverified: bool,
    lut_dir: &Path,
) -> IpcResult<PresetImportPackResponse> {
    if !path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(PACK_SUFFIX))
    {
        return Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "extension"));
    }
    let outcome = library
        .import_pack(path, accept_unverified, lut_dir)
        .map_err(map_err)?;
    Ok(match outcome {
        PackImport::Installed {
            pack_id,
            imported,
            trust,
        } => PresetImportPackResponse::Installed {
            pack_id,
            imported: count(imported),
            trust,
        },
        PackImport::NeedsConfirmation { pack_id } => {
            PresetImportPackResponse::NeedsConfirmation { pack_id }
        }
    })
}

/// Installs a preset pack completely or not at all (REQ-L01-21).
///
/// # Errors
/// `E_INVALID_ARG` for another file type, `E_PRESET_INVALID`, `E_NOT_FOUND`, or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_import_pack(
    library: State<'_, Arc<PresetLibrary>>,
    path: String,
    accept_unverified: bool,
) -> IpcResult<PresetImportPackResponse> {
    let library = Arc::clone(library.inner());
    ipc_guard("preset_import_pack", move || {
        blocking(move || import(&library, Path::new(&path), accept_unverified, &lut_dir()?))
    })
    .await
}

/// Removes an installed pack; user presets are not touched (REQ-L01-21).
///
/// # Errors
/// `E_NOT_FOUND` or I/O errors.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn preset_uninstall_pack(
    library: State<'_, Arc<PresetLibrary>>,
    pack_id: String,
) -> IpcResult<PresetUninstallPackResponse> {
    let library = Arc::clone(library.inner());
    let key = pack_id.clone();
    ipc_guard_with_request("preset_uninstall_pack", &key, move || {
        blocking(move || {
            let removed = library.uninstall_pack(&pack_id).map_err(map_err)?;
            Ok(PresetUninstallPackResponse {
                removed: count(removed),
            })
        })
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::preset::save::{PresetExportFormat, preset_export};
    use literaw_preset::LibraryDirs;
    use serde_json::json;
    use std::fs;
    use tauri::Manager;

    // TC-INT-PRESET-007 (IPC layer): export, confirm, install, uninstall.
    #[tokio::test]
    async fn pack_commands_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let user = root.join("user");
        fs::create_dir(&user).unwrap();
        let preset = json!({
            "schema_version": 1, "id": "mine", "version": "1.0.0", "name": {"vi": "Tone kem"},
            "amount_default": 80, "groups": ["tone"], "params_schema_version": 2,
            "params": {"tone": {"shadows": 10}}
        });
        fs::write(user.join("mine.literaw-preset.json"), preset.to_string()).unwrap();
        let app = tauri::test::mock_builder()
            .manage(Arc::new(PresetLibrary::open(LibraryDirs {
                system_dir: root.join("system"),
                user_dir: user.clone(),
                packs_dir: root.join("packs"),
            })))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let export = |name: &str| {
            preset_export(
                app.state(),
                vec!["mine".into()],
                PresetExportFormat::Pack,
                root.join(name).display().to_string(),
                false,
            )
        };
        for wrong in ["photo.raf", "tone.literaw-preset.json"] {
            let err = export(wrong).await.unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidArg);
            assert!(!root.join(wrong).exists());
        }
        export("Tone.literaw-pack").await.unwrap();

        let library = Arc::clone(app.state::<Arc<PresetLibrary>>().inner());
        let pack = root.join("Tone.literaw-pack");
        let luts = root.join("luts");
        let asked = import(&library, &pack, false, &luts).unwrap();
        let asked = serde_json::to_value(asked).unwrap();
        assert_eq!(asked["status"], "needs_confirmation");
        assert!(!root.join("packs").exists());
        let done = import(&library, &pack, true, &luts).unwrap();
        assert_eq!(
            serde_json::to_value(done).unwrap(),
            json!({
                "status": "installed", "packId": asked["packId"], "imported": 1,
                "trust": "unverified"
            })
        );

        let err = import(
            &library,
            &user.join("mine.literaw-preset.json"),
            true,
            &luts,
        );
        assert_eq!(err.unwrap_err().code, ErrorCode::InvalidArg);
        fs::write(root.join("bad.literaw-pack"), "x").unwrap();
        let err = import(&library, &root.join("bad.literaw-pack"), true, &luts).unwrap_err();
        assert_eq!(err.code, ErrorCode::PresetInvalid);

        let id = asked["packId"].as_str().unwrap();
        let gone = preset_uninstall_pack(app.state(), id.into()).await.unwrap();
        assert_eq!(gone.removed, 1);
        let err = preset_uninstall_pack(app.state(), id.into()).await;
        assert_eq!(err.unwrap_err().code, ErrorCode::NotFound);
        assert!(user.join("mine.literaw-preset.json").exists());
    }
}
