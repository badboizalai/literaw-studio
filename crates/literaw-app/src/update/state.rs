//! Machine-local updater state at `<data_local>/updates/state.json` (REQ-D03-04). It is not a
//! setting: it never crosses IPC and `install_uuid` is never sent or logged.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateLocalState {
    /// Random UUID v4 created once.
    pub install_uuid: String,
    pub last_run_version: Option<String>,
    /// Never offered again until a higher version exists (DEC-129).
    pub rolled_back_from: Option<String>,
    /// Release notes cached on download for the "What's New" dialog.
    pub whats_new_notes: Option<String>,
}

fn path(data_local: &Path) -> PathBuf {
    data_local.join("updates").join("state.json")
}

/// Reads the state, creating it on first run or when the file is damaged.
///
/// # Errors
/// An unreadable file is reported, not overwritten.
pub fn load_or_create(data_local: &Path) -> io::Result<UpdateLocalState> {
    match fs::read(path(data_local)) {
        Ok(bytes) => match serde_json::from_slice::<UpdateLocalState>(&bytes) {
            Ok(state) if Uuid::parse_str(&state.install_uuid).is_ok() => return Ok(state),
            _ => tracing::warn!("update state is damaged, starting a new one"),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let state = UpdateLocalState {
        install_uuid: Uuid::new_v4().to_string(),
        last_run_version: None,
        rolled_back_from: None,
        whats_new_notes: None,
    };
    save(data_local, &state)?;
    Ok(state)
}

/// Replaces the file atomically.
///
/// # Errors
/// Any I/O failure; the previous file stays.
pub fn save(data_local: &Path, state: &UpdateLocalState) -> io::Result<()> {
    let target = path(data_local);
    let temp = target.with_extension("json.tmp");
    fs::create_dir_all(data_local.join("updates"))?;
    let mut file = fs::File::create(&temp)?;
    file.write_all(&serde_json::to_vec(state)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, &target)
}
