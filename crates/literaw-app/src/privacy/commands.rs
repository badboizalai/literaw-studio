//! Privacy consent IPC commands (`priv_get_consent`, `priv_set_consent`; SPEC-D06).

use super::PrivacyState;
use super::consent::ConsentSource;
use crate::ipc::error::IpcError;
use crate::ipc::guard::{IpcResult, ipc_guard};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, State};

/// UI-initiated origin of a consent decision (excludes internal `policy_major_reset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ConsentOrigin {
    FirstRunDialog,
    Settings,
}

impl From<ConsentOrigin> for ConsentSource {
    fn from(origin: ConsentOrigin) -> Self {
        match origin {
            ConsentOrigin::FirstRunDialog => Self::FirstRunDialog,
            ConsentOrigin::Settings => Self::Settings,
        }
    }
}

/// Snapshot returned by `priv_get_consent` (SPEC-D06 §7).
#[allow(clippy::struct_excessive_bools)] // wire shape fixed by the spec
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConsentStatus {
    pub telemetry: bool,
    pub crash: bool,
    pub telemetry_available: bool,
    pub crash_available: bool,
    pub air_gapped: bool,
    pub needs_prompt: bool,
    pub consent_version: Option<String>,
}

/// Result returned by `priv_set_consent` (SPEC-D06 §7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConsentSaved {
    pub consent_version: String,
}

/// Returns effective consent status, destination availability, Air-gapped state and prompt flag.
///
/// # Errors
/// Returns `E_UNKNOWN` if an unexpected panic is caught at the IPC boundary.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn priv_get_consent(state: State<'_, PrivacyState>) -> IpcResult<ConsentStatus> {
    ipc_guard("priv_get_consent", || async {
        Ok::<ConsentStatus, IpcError>(state.status())
    })
    .await
}

/// Records a consent decision, writes the local consent log and emits `settings://changed`.
///
/// # Errors
/// Returns `E_INVALID_ARG` if an unavailable purpose is enabled, or `E_PERMISSION`/`E_UNKNOWN`
/// if persisting the consent log or settings fails.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn priv_set_consent(
    app: AppHandle,
    state: State<'_, PrivacyState>,
    telemetry: bool,
    crash: bool,
    source: ConsentOrigin,
) -> IpcResult<ConsentSaved> {
    state.set_consent(&app, telemetry, crash, source).await
}
