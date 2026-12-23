//! `dev_get_params`, `dev_set_params`, `dev_reset_params` (SPEC-P02 REQ-P02-06, -07, -08).

use literaw_core::params::{ParamError, ParamMeta, ResetScope, SourceKind, param_catalog};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use tauri::State;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::ParamsVersion;
use crate::ipc::guard::{ipc_guard, ipc_guard_with_request};
use crate::ipc::version::SessionRegistry;

/// Params or a patch of them, with the `snake_case` keys of the sidecar. `unknown` in TypeScript:
/// specta refuses `Value` because its numbers may be 64-bit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct ParamsJson(#[specta(type = specta_typescript::Unknown)] pub Value);

/// Response of `dev_get_params`; `params` is sparse.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GetParamsResp {
    pub params: ParamsJson,
    pub params_version: u32,
    pub source_kind: SourceKind,
}

/// `scope` of `dev_reset_params`; `section` needs a `path`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ResetScopeDto {
    All,
    Section,
}

impl ResetScopeDto {
    /// Accepts `tone` and JSON Pointers (`/tone`, `/tone/shadows`).
    ///
    /// # Errors
    /// `E_INVALID_ARG{path:"path"}` for `section` without a `path`.
    pub fn with_path(self, path: Option<&str>) -> Result<ResetScope, IpcError> {
        match (self, path) {
            (Self::All, _) => Ok(ResetScope::All),
            (Self::Section, Some(p)) => {
                Ok(ResetScope::Path(format!("/{}", p.trim_start_matches('/'))))
            }
            (Self::Section, None) => {
                Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", "path"))
            }
        }
    }
}

/// `E_INVALID_ARG{path, expected?, min?, max?, rule?}` (REQ-P02-07).
impl From<ParamError> for IpcError {
    fn from(e: ParamError) -> Self {
        let new = |path: String| Self::new(ErrorCode::InvalidArg).with_param("path", path.as_str());
        match e {
            ParamError::UnknownPath { path } => new(path),
            ParamError::Type { path, expected } => new(path).with_param("expected", expected),
            ParamError::Range { path, min, max } => {
                new(path).with_param("min", min).with_param("max", max)
            }
            ParamError::NonFinite { path } => new(path).with_param("expected", "finite number"),
            ParamError::Constraint { path, rule } => new(path).with_param("rule", rule),
        }
    }
}

/// Current params of a session.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn dev_get_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<GetParamsResp, IpcError> {
    ipc_guard("dev_get_params", || async {
        Ok::<_, IpcError>(sessions.get(&session_id)?.params())
    })
    .await
}

/// Applies a JSON Merge Patch (RFC 7396) to the params, all or nothing; `null` means default.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path, …}` for the first bad path.
#[tauri::command]
pub async fn dev_set_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    patch: ParamsJson,
    label: Option<String>,
    coalesce_key: Option<String>,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard_with_request("dev_set_params", &patch, || async {
        let session = sessions.get(&session_id)?;
        session.set_params(&patch.0, label, coalesce_key)
    })
    .await
}

/// Slider catalog for the session's source kind (REQ-P02-21).
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open.
#[tauri::command]
pub async fn dev_param_catalog(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
) -> Result<Vec<ParamMeta>, IpcError> {
    ipc_guard("dev_param_catalog", || async {
        let kind = sessions.get(&session_id)?.params().source_kind;
        Ok::<_, IpcError>(param_catalog(kind))
    })
    .await
}

/// Puts all params, or the section or leaf at `path`, back to default.
///
/// # Errors
/// `E_NOT_FOUND` if the session is not open; `E_INVALID_ARG{path}` for a missing or unknown path.
#[tauri::command]
pub async fn dev_reset_params(
    sessions: State<'_, SessionRegistry>,
    session_id: String,
    scope: ResetScopeDto,
    path: Option<String>,
) -> Result<ParamsVersion, IpcError> {
    ipc_guard("dev_reset_params", || async {
        let scope = scope.with_path(path.as_deref())?;
        sessions.get(&session_id)?.reset_params(&scope)
    })
    .await
}
