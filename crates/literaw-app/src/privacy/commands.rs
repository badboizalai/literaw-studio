//! Privacy IPC commands `priv_*`: consent, crash report preview/send and local data (SPEC-D06).

use super::PrivacyState;
use super::consent::ConsentSource;
use super::crash::{self, CrashPreview, CrashSend, DataDeleted, Outbox};
use crate::commands::diagnostics::blocking;
use crate::ipc::error::IpcError;
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};
use crate::library::Library;
use literaw_telemetry::crash::CrashLedger;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Manager, State};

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

/// Returns the exact JSON that sending report `id` would transmit. Needs no consent.
///
/// # Errors
/// As for [`crash::preview`].
#[tauri::command]
pub async fn priv_crash_preview(app: AppHandle, id: String) -> IpcResult<CrashPreview> {
    ipc_guard_with_request("priv_crash_preview", &id.clone(), || {
        blocking(move || {
            let index = app.state::<Library>().index();
            crash::preview(&app.state::<CrashLedger>(), &index, &id)
        })
    })
    .await
}

/// Sends one pending crash report after the user clicked Send.
///
/// # Errors
/// As for [`crash::send`].
#[tauri::command]
pub async fn priv_crash_send(
    app: AppHandle,
    id: String,
    include_minidump: bool,
) -> IpcResult<CrashSend> {
    ipc_guard_with_request("priv_crash_send", &(id.clone(), include_minidump), || {
        blocking(move || {
            crash::send(
                &app.state::<PrivacyState>(),
                &app.state::<CrashLedger>(),
                &app.state::<Library>().index(),
                &id,
                include_minidump,
            )
        })
    })
    .await
}

/// Returns a sample session signal and the reports sent in the last 90 days.
///
/// # Errors
/// As for [`crash::outbox`].
#[tauri::command]
pub async fn priv_preview_outbox(app: AppHandle) -> IpcResult<Outbox> {
    ipc_guard("priv_preview_outbox", || {
        blocking(move || crash::outbox(&app.state::<CrashLedger>()))
    })
    .await
}

/// Deletes every local crash report and returns the event IDs already sent.
///
/// # Errors
/// As for [`crash::delete_my_data`].
#[tauri::command]
pub async fn priv_delete_my_data(app: AppHandle) -> IpcResult<DataDeleted> {
    ipc_guard("priv_delete_my_data", || {
        blocking(move || crash::delete_my_data(&app.state::<CrashLedger>()))
    })
    .await
}
