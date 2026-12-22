//! `dev://sidecar-state` (SPEC-P13 REQ-P13-14, SPEC-F04 events.md).

use std::path::Path;
use std::sync::Arc;

use literaw_io::sidecar::{SidecarState, SidecarStatus, SidecarWriter, WriteFailure};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// Save state of the sidecar of an open session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SidecarSaveState {
    Saved,
    Saving,
    Unsaved,
    Readonly,
}

/// Why the state is `unsaved` or `readonly`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SidecarReason {
    Newer,
    Locked,
    Io,
    DiskFull,
    Permission,
}

/// Emitted when the sidecar save state of a session changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://sidecar-state")]
#[serde(rename_all = "camelCase")]
pub struct DevSidecarState {
    pub session_id: String,
    pub state: SidecarSaveState,
    pub reason: Option<SidecarReason>,
    /// RFC 3339 UTC time of the last successful write.
    pub saved_at: Option<String>,
}

impl DevSidecarState {
    fn from_status(session_id: String, status: &SidecarStatus) -> Self {
        Self {
            session_id,
            state: match status.state {
                SidecarState::Saved => SidecarSaveState::Saved,
                SidecarState::Saving => SidecarSaveState::Saving,
                SidecarState::Unsaved => SidecarSaveState::Unsaved,
            },
            reason: status.reason.map(|r| match r {
                WriteFailure::Io => SidecarReason::Io,
                WriteFailure::DiskFull => SidecarReason::DiskFull,
                WriteFailure::Permission => SidecarReason::Permission,
            }),
            saved_at: status.saved_at.clone(),
        }
    }
}

/// Forwards every save state change of `image` to `emit` as events of `session_id`.
pub fn watch_sidecar(
    writer: &SidecarWriter,
    image: &Path,
    session_id: String,
    emit: impl Fn(DevSidecarState) + Send + Sync + 'static,
) {
    writer.watch(
        image,
        Arc::new(move |status: &SidecarStatus| {
            emit(DevSidecarState::from_status(session_id.clone(), status));
        }),
    );
}
