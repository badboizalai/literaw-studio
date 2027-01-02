//! IPC `dev_list_profiles`, `profile_import_dcp` (SPEC-P04 REQ-P04-09..11).
//!
//! User DCPs stay in `<profiles>/dcp/<blake3>.dcp`; params, sidecars and presets carry only the id,
//! so a profile with `ProfileEmbedPolicy` = 2 never travels with them.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use literaw_color::ColorError;
use literaw_color::dcp::{Dcp, DcpLimits, parse_dcp};
use literaw_color::lrprofile::{CameraMatch, ProfileSource};
use literaw_core::error::CoreError;
use literaw_io::export::encode::atomic::AtomicFile;
use serde::Serialize;
use specta::Type;
use tauri::State;

use super::store::ProfileStore;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, ipc_guard};
use crate::ipc::version::SessionRegistry;

/// `%APPDATA%/LiteRAW/profiles`, managed by the app.
pub struct ProfilesDir(pub PathBuf);

/// `camera_matrix | vn_neutral | camera_<x> | dcp:<hex>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ProfileId(pub String);

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo {
    pub id: ProfileId,
    pub name_key: Option<String>,
    /// DCP `ProfileName`.
    pub display_name: Option<String>,
    /// `builtin | dcp | lrprofile`.
    pub source: String,
    /// `false` warns that the profile was made for another camera.
    pub camera_match: bool,
    pub has_look: bool,
}

/// Builtins, then user `.lrprofile.json`, then imported DCPs.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown session; I/O errors reading the profile folder.
#[tauri::command]
pub async fn dev_list_profiles(
    sessions: State<'_, SessionRegistry>,
    dir: State<'_, ProfilesDir>,
    session_id: String,
) -> IpcResult<Vec<ProfileInfo>> {
    ipc_guard("dev_list_profiles", || async {
        let session = sessions.get(&session_id)?;
        let dir = dir.0.clone();
        blocking(move || list(&dir, session.camera())).await
    })
    .await
}

/// Validates the DCP at `path` and copies it into the profile folder.
///
/// # Errors
/// `E_INVALID_ARG{path:"dcp", reason}` for a bad file; `E_NOT_FOUND`; I/O errors.
#[tauri::command]
pub async fn profile_import_dcp(dir: State<'_, ProfilesDir>, path: String) -> IpcResult<ProfileId> {
    let dir = dir.0.clone();
    ipc_guard("profile_import_dcp", move || {
        blocking(move || import(&dir, Path::new(&path)))
    })
    .await
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> IpcResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
}

fn import(dir: &Path, source: &Path) -> Result<ProfileId, IpcError> {
    if !source.is_absolute() {
        return Err(invalid_dcp("relative_path"));
    }
    // Checked before opening: opening a FIFO would block.
    if !fs::metadata(source).map_err(io_error)?.is_file() {
        return Err(invalid_dcp("not_a_file"));
    }
    let lim = DcpLimits::default();
    let bytes = read_capped(source, lim.max_bytes).map_err(io_error)?;
    let dcp = parse_dcp(&bytes, &lim).map_err(|e| match e {
        ColorError::DcpInvalid(reason) => invalid_dcp(reason),
        _ => invalid_dcp("parse"),
    })?;
    let hash = hex(&dcp);
    let dcp_dir = dir.join("dcp");
    fs::create_dir_all(&dcp_dir).map_err(io_error)?;
    // The name comes from the content hash, never from the source path.
    let mut out = AtomicFile::create(&dcp_dir, &format!("{hash}.dcp")).map_err(io_error)?;
    out.write_all(&bytes).map_err(io_error)?;
    out.commit(true).map_err(io_error)?;
    Ok(ProfileId(format!("dcp:{hash}")))
}

/// At most one byte over the limit, so `parse_dcp` rejects a larger file.
pub(crate) fn read_capped(path: &Path, max_bytes: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn hex(dcp: &Dcp) -> String {
    blake3::Hash::from(dcp.file_hash).to_hex().to_string()
}

// shortcut: the folder is read and parsed on every call; cache by hash if users keep hundreds.
fn list(dir: &Path, camera: Option<(&str, &str)>) -> Result<Vec<ProfileInfo>, IpcError> {
    let mut store = ProfileStore::builtin().map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    match store.load_dir(&dir.join("lrprofile")) {
        Ok(failed) => {
            for (_, error) in failed {
                tracing::warn!(%error, "skipped a user .lrprofile.json");
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(io_error(e)),
    }
    let mut out: Vec<ProfileInfo> = store
        .iter()
        .map(|p| ProfileInfo {
            id: ProfileId(p.id.clone()),
            name_key: Some(p.name_key.clone()),
            display_name: None,
            source: match p.source {
                ProfileSource::Builtin => "builtin",
                ProfileSource::Lrprofile => "lrprofile",
            }
            .to_owned(),
            camera_match: p.camera_match.is_empty()
                || p.camera_match.iter().any(|m| matches_listed(m, camera)),
            has_look: p.look.is_some(),
        })
        .collect();
    // Builtins first; the sort is stable, so ids stay ordered within each group.
    out.sort_by_key(|p| p.source != "builtin");

    let entries = match fs::read_dir(dir.join("dcp")) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(io_error(e)),
    };
    let lim = DcpLimits::default();
    let mut dcps = Vec::new();
    for entry in entries {
        let path = entry.map_err(io_error)?.path();
        if path.extension().is_none_or(|x| x != "dcp") || !path.is_file() {
            continue;
        }
        let parsed = read_capped(&path, lim.max_bytes)
            .ok()
            .and_then(|bytes| parse_dcp(&bytes, &lim).ok());
        let Some(dcp) = parsed else {
            tracing::warn!("skipped an unreadable stored DCP");
            continue;
        };
        dcps.push(ProfileInfo {
            id: ProfileId(format!("dcp:{}", hex(&dcp))),
            name_key: None,
            camera_match: matches_dcp(&dcp.unique_camera_model, camera),
            has_look: dcp.look.is_some(),
            display_name: Some(dcp.profile_name),
            source: "dcp".to_owned(),
        });
    }
    dcps.sort_by(|a, b| a.id.0.cmp(&b.id.0));
    out.extend(dcps);
    Ok(out)
}

/// An unknown camera does not warn.
fn matches_listed(m: &CameraMatch, camera: Option<(&str, &str)>) -> bool {
    camera.is_none_or(|(make, model)| {
        m.make.eq_ignore_ascii_case(make) && m.model.eq_ignore_ascii_case(model)
    })
}

/// DCP `UniqueCameraModel` is "<make> <model>", or just the model when it names the maker.
/// An unknown camera (either side) does not warn.
fn matches_dcp(unique: &str, camera: Option<(&str, &str)>) -> bool {
    unique.is_empty()
        || camera.is_none_or(|(make, model)| {
            unique.eq_ignore_ascii_case(model)
                || unique.eq_ignore_ascii_case(&format!("{make} {model}"))
        })
}

fn invalid_dcp(reason: &str) -> IpcError {
    let mut e = IpcError::new(ErrorCode::InvalidArg)
        .with_param("path", "dcp")
        .with_param("reason", reason);
    "common.error.profile_invalid".clone_into(&mut e.message_key);
    e
}

fn io_error(e: io::Error) -> IpcError {
    IpcError::from(CoreError::Io(e))
}

#[cfg(test)]
mod tests {
    use super::matches_dcp;

    #[test]
    fn camera_warning_only_for_another_known_camera() {
        let r5 = Some(("Canon", "EOS R5"));
        assert!(matches_dcp("Canon EOS R5", r5));
        assert!(matches_dcp("canon eos r5", r5));
        assert!(matches_dcp("EOS R5", r5));
        assert!(!matches_dcp("Canon EOS R6", r5));
        assert!(matches_dcp("Canon EOS R6", None));
        assert!(matches_dcp("", r5));
    }
}
