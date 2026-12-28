//! Preset application and editable Amount (SPEC-L01, IPC §1 and §4).

use std::sync::Arc;

use literaw_preset::{LibraryError, LoadReport, PresetGroup, PresetLibrary};
use serde::Serialize;
use specta::Type;
use tauri::State;

use super::library_commands::ReportItemDto;
use super::plan::{Preset, current, latest_id};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::ParamsVersion;
use crate::ipc::guard::{IpcResult, ipc_guard};
use crate::ipc::version::SessionRegistry;
use crate::session::edit_session::EditSession;

#[derive(Debug, Default, Serialize, Type)]
pub struct ApplyReport {
    pub skipped: Vec<ReportItemDto>,
    pub clamped: Vec<ReportItemDto>,
}

impl ApplyReport {
    pub(super) fn skip(&mut self, path: &str) {
        self.skipped.push(ReportItemDto {
            path: path.into(),
            reason_key: "common.preset.report.skipped".into(),
            value: None,
        });
    }
}

impl From<&LoadReport> for ApplyReport {
    fn from(r: &LoadReport) -> Self {
        let mut result = Self {
            skipped: Vec::new(),
            clamped: r.clamped.iter().cloned().map(Into::into).collect(),
        };
        for path in &r.ignored_paths {
            result.skip(path);
        }
        result
    }
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetApplyResponse {
    pub params_version: u32,
    pub report: ApplyReport,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DetachedReason {
    Edited,
    Undone,
    PresetChanged,
    Truncated,
}

#[derive(Debug, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PresetAmountState {
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<PresetGroup>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detached_reason: Option<DetachedReason>,
}

pub(super) fn checked_amount(amount: i32) -> IpcResult<u8> {
    u8::try_from(amount)
        .ok()
        .filter(|v| *v <= 200)
        .ok_or_else(|| IpcError::new(ErrorCode::InvalidArg).with_param("path", "amount"))
}

pub(super) fn load(library: &PresetLibrary, id: &str) -> IpcResult<Preset> {
    let loaded = library.get(id).map_err(|e| match e {
        LibraryError::InvalidPreset(e) => IpcError::new(ErrorCode::PresetInvalid)
            .with_param("reason", e.reason)
            .with_param("pointer", e.pointer.as_str()),
        LibraryError::Io(e) => IpcError::from(literaw_core::error::CoreError::Io(e)),
        _ => IpcError::new(ErrorCode::NotFound),
    })?;
    if loaded.file.id != id {
        return Err(IpcError::new(ErrorCode::NotFound));
    }
    Preset::new(loaded)
}

async fn run<T: Serialize + Send + 'static>(
    name: &'static str,
    sessions: &SessionRegistry,
    library: &Arc<PresetLibrary>,
    id: &str,
    action: impl FnOnce(&EditSession, &PresetLibrary) -> IpcResult<T> + Send + 'static,
) -> IpcResult<T> {
    ipc_guard(name, || async move {
        let session = sessions.get(id)?;
        let library = Arc::clone(library);
        tauri::async_runtime::spawn_blocking(move || action(&session, &library))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}

/// Applies selected preset groups as one undoable edit.
/// # Errors
/// Invalid amount or preset, missing session or preset, or read-only session.
#[tauri::command]
pub async fn preset_apply(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    session_id: String,
    preset_id: String,
    amount: i32,
    groups: Option<Vec<PresetGroup>>,
) -> IpcResult<PresetApplyResponse> {
    run(
        "preset_apply",
        &sessions,
        &library,
        &session_id,
        move |session, lib| {
            let amount = checked_amount(amount)?;
            let preset = load(lib, &preset_id)?;
            let mut report = ApplyReport::default();
            let version = session.change(|store| {
                let (mut active, findings) =
                    preset.build(session, store.get(), groups.as_deref())?;
                let change = active.apply(store, amount)?;
                *session.preset() = Some(active);
                report = findings;
                Ok::<_, IpcError>(change)
            })?;
            Ok(PresetApplyResponse {
                params_version: version.params_version,
                report,
            })
        },
    )
    .await
}

/// Re-evaluates the last preset against its original starting values.
/// # Errors
/// Invalid amount, missing session, read-only or detached preset.
#[tauri::command]
pub async fn preset_set_amount(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    session_id: String,
    amount: i32,
) -> IpcResult<ParamsVersion> {
    run(
        "preset_set_amount",
        &sessions,
        &library,
        &session_id,
        move |session, lib| {
            let amount = checked_amount(amount)?;
            let preset = latest_id(session).and_then(|id| load(lib, &id).ok());
            session.change(|store| {
                let mut cache = session.preset();
                let active = current(session, store, &mut cache, preset.as_ref())
                    .map_err(|_| IpcError::new(ErrorCode::InvalidState))?;
                active.apply(store, amount)
            })
        },
    )
    .await
}

/// Checks the applied History prefix and the current preset file.
/// # Errors
/// Missing session.
#[tauri::command]
pub async fn preset_amount_state(
    sessions: State<'_, SessionRegistry>,
    library: State<'_, Arc<PresetLibrary>>,
    session_id: String,
) -> IpcResult<PresetAmountState> {
    run(
        "preset_amount_state",
        &sessions,
        &library,
        &session_id,
        |session, lib| {
            let id = latest_id(session);
            let preset = id.as_deref().and_then(|id| load(lib, id).ok());
            let store = session.store();
            let mut cache = session.preset();
            Ok(
                match current(session, &store, &mut cache, preset.as_ref()) {
                    Ok(active) => PresetAmountState {
                        active: true,
                        preset_id: Some(active.id().into()),
                        amount: Some(active.amount),
                        groups: Some(active.groups().to_vec()),
                        detached_reason: None,
                    },
                    Err(reason) => PresetAmountState {
                        preset_id: id,
                        detached_reason: reason,
                        ..Default::default()
                    },
                },
            )
        },
    )
    .await
}
