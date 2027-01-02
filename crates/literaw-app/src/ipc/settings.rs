//! Settings IPC commands (SPEC-U09 T-U09-02, `contracts/ipc-settings.md` §1).

use super::error::{ErrorCode, IpcError};
use super::events::{SettingsChanged, emit_checked};
use super::guard::{IpcResult, ipc_guard, ipc_guard_with_request};
use literaw_core::settings::{LoadReport, Settings, SettingsStore, StoreError};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::io;
use std::sync::Arc;
use tauri::{AppHandle, Runtime};

/// Partial JSON merge patch for `settings_set` (`contracts/ipc-settings.md` §1).
// Typed as `Any` for TS because `serde_json::Number` exposes 64-bit ints in specta (CHG-010).
#[derive(Debug, Clone, Deserialize, Serialize, Type)]
#[specta(transparent)]
pub struct SettingsPatch(#[specta(type = specta_typescript::Any)] pub serde_json::Value);

pub(crate) fn map_store_error(err: StoreError) -> IpcError {
    match err {
        StoreError::InvalidArg { path } => {
            IpcError::new(ErrorCode::InvalidArg).with_param("path", path.as_str())
        }
        StoreError::Io(io_err) => IpcError::new(match io_err.kind() {
            io::ErrorKind::PermissionDenied => ErrorCode::Permission,
            _ => ErrorCode::Unknown,
        }),
        StoreError::Json(_) => IpcError::new(ErrorCode::Unknown),
    }
}

/// Returns the current `Settings` snapshot.
///
/// # Errors
/// Returns `E_UNKNOWN` if an unexpected panic is caught at the IPC boundary.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn settings_get(store: tauri::State<'_, Arc<SettingsStore>>) -> IpcResult<Settings> {
    let store = Arc::clone(store.inner());
    ipc_guard("settings_get", move || async move {
        Ok::<Settings, IpcError>(store.get())
    })
    .await
}

/// Returns the startup [`LoadReport`] once after startup (migrate/reset/corrupt/newer version),
/// then `None` on subsequent calls.
///
/// # Errors
/// Returns `E_UNKNOWN` if an unexpected panic is caught at the IPC boundary.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn settings_load_report(
    store: tauri::State<'_, Arc<SettingsStore>>,
) -> IpcResult<Option<LoadReport>> {
    let store = Arc::clone(store.inner());
    ipc_guard("settings_load_report", move || async move {
        Ok::<Option<LoadReport>, IpcError>(store.take_load_report())
    })
    .await
}

async fn settings_set_inner<R: Runtime>(
    app: AppHandle<R>,
    store: Arc<SettingsStore>,
    patch: SettingsPatch,
) -> IpcResult<Settings> {
    ipc_guard_with_request("settings_set", &patch, || async {
        let (updated, paths) = store.apply_patch(&patch.0).map_err(map_store_error)?;
        if !paths.is_empty()
            && let Err(err) = emit_checked(&app, &SettingsChanged { paths })
        {
            tracing::warn!(error = %err, "failed to emit settings://changed");
        }
        Ok::<Settings, IpcError>(updated)
    })
    .await
}

/// Applies a JSON merge patch to settings, validating the entire patch before mutating,
/// writes atomically, and emits `settings://changed{paths}`.
///
/// # Errors
/// Returns `E_INVALID_ARG{path}` on read-only or invalid fields, or `E_PERMISSION`/`E_UNKNOWN`
/// on I/O failure.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn settings_set(
    app: AppHandle,
    store: tauri::State<'_, Arc<SettingsStore>>,
    patch: SettingsPatch,
) -> IpcResult<Settings> {
    settings_set_inner(app, Arc::clone(store.inner()), patch).await
}

async fn settings_reset_inner<R: Runtime>(
    app: AppHandle<R>,
    store: Arc<SettingsStore>,
    section: String,
) -> IpcResult<Settings> {
    ipc_guard_with_request("settings_reset", &section, || async {
        // Resetting privacy withdraws consent, which has to reach the consent log.
        let (updated, paths) = if section == "privacy" {
            crate::privacy::consent::reset_settings(&store)
        } else {
            store.reset_section(&section)
        }
        .map_err(map_store_error)?;
        if !paths.is_empty()
            && let Err(err) = emit_checked(&app, &SettingsChanged { paths })
        {
            tracing::warn!(error = %err, "failed to emit settings://changed");
        }
        Ok::<Settings, IpcError>(updated)
    })
    .await
}

/// Resets a top-level settings section to defaults (preserving read-only fields),
/// writes atomically, and emits `settings://changed{paths}`.
///
/// # Errors
/// Returns `E_INVALID_ARG{path}` for read-only or unknown sections, or `E_PERMISSION`/`E_UNKNOWN`
/// on I/O failure.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
pub async fn settings_reset(
    app: AppHandle,
    store: tauri::State<'_, Arc<SettingsStore>>,
    section: String,
) -> IpcResult<Settings> {
    settings_reset_inner(app, Arc::clone(store.inner()), section).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::ipc::error::ParamValue;
    use serde_json::json;
    use std::sync::Mutex;
    use tauri::http::HeaderMap;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
    use tauri::webview::InvokeRequest;
    use tauri::{Listener, Manager};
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

    #[tauri::command]
    #[allow(clippy::needless_pass_by_value)]
    async fn settings_set_mock(
        app: AppHandle<MockRuntime>,
        store: tauri::State<'_, Arc<SettingsStore>>,
        patch: SettingsPatch,
    ) -> IpcResult<Settings> {
        settings_set_inner(app, Arc::clone(store.inner()), patch).await
    }

    #[tauri::command]
    #[allow(clippy::needless_pass_by_value)]
    async fn settings_reset_mock(
        app: AppHandle<MockRuntime>,
        store: tauri::State<'_, Arc<SettingsStore>>,
        section: String,
    ) -> IpcResult<Settings> {
        settings_reset_inner(app, Arc::clone(store.inner()), section).await
    }

    #[test]
    fn settings_ipc_commands_roundtrip_and_emit_changed_event() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"schema_version":2,"performance":{"threads":"bad"}}"#,
        )
        .unwrap();

        let store = Arc::new(SettingsStore::load(&path));
        let specta_builder = tauri_specta::Builder::<MockRuntime>::new()
            .events(tauri_specta::collect_events![SettingsChanged]);
        let app = mock_builder()
            .manage(store)
            .invoke_handler(tauri::generate_handler![
                settings_get,
                settings_load_report,
                settings_set_mock,
                settings_reset_mock
            ])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        specta_builder.mount_events(&app).unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();

        let emitted: Arc<Mutex<Vec<SettingsChanged>>> = Arc::new(Mutex::new(Vec::new()));
        let emitted_clone = Arc::clone(&emitted);
        app.listen("settings://changed", move |ev| {
            let payload: SettingsChanged = serde_json::from_str(ev.payload()).unwrap();
            emitted_clone.lock().unwrap().push(payload);
        });

        let report = invoke(&webview, "settings_load_report", json!({})).unwrap();
        assert_eq!(report["resetFields"], json!(["/performance/threads"]));
        assert_eq!(
            invoke(&webview, "settings_load_report", json!({})).unwrap(),
            serde_json::Value::Null
        );

        let initial = invoke(&webview, "settings_get", json!({})).unwrap();
        assert_eq!(initial["theme"], "dark");

        // Read-only rejection returns E_INVALID_ARG{path}.
        let err = invoke(
            &webview,
            "settings_set_mock",
            json!({ "patch": { "gpu": { "adapter": "warp" } } }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG");
        assert_eq!(err["params"]["path"], "/gpu/adapter");

        // TC-UNIT-TEL-002: consent cannot be granted through settings_set.
        let err = invoke(
            &webview,
            "settings_set_mock",
            json!({ "patch": { "privacy": { "crash_reports": true } } }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG");
        assert_eq!(err["params"]["path"], "/privacy/crash_reports");

        // Valid settings_set emits settings://changed.
        let updated = invoke(
            &webview,
            "settings_set_mock",
            json!({ "patch": { "theme": "light", "performance": { "threads": 4 } } }),
        )
        .unwrap();
        assert_eq!(updated["theme"], "light");
        assert_eq!(updated["performance"]["threads"], 4);

        // settings_reset emits settings://changed.
        let reset = invoke(
            &webview,
            "settings_reset_mock",
            json!({ "section": "performance" }),
        )
        .unwrap();
        assert_eq!(reset["performance"]["threads"], 0);

        // TC-UNIT-TEL-002: reset revokes saved consent and appends to the local log.
        assert_privacy_reset_logs(&app, &webview, dir.path());

        let events = emitted.lock().unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(
            events[0].paths,
            vec!["/performance/threads".to_owned(), "/theme".to_owned()]
        );
        assert_eq!(events[1].paths, vec!["/performance/threads".to_owned()]);
        assert_eq!(events[2].paths, vec!["/privacy/crash_reports".to_owned()]);
    }

    fn assert_privacy_reset_logs(
        app: &tauri::App<MockRuntime>,
        webview: &tauri::WebviewWindow<MockRuntime>,
        dir: &std::path::Path,
    ) {
        let store = Arc::clone(app.state::<Arc<SettingsStore>>().inner());
        let log = dir.join("consent-log.jsonl");
        let consent = crate::privacy::consent::ConsentStore::open(store, log.clone(), true);
        consent
            .set(
                true,
                false,
                crate::privacy::consent::ConsentSource::Settings,
            )
            .unwrap();
        let reset = invoke(
            webview,
            "settings_reset_mock",
            json!({ "section": "privacy" }),
        )
        .unwrap();
        assert_eq!(reset["privacy"]["crash_reports"], false);
        assert!(!consent.needs_prompt());
        let entries = std::fs::read_to_string(log).unwrap();
        let revocation: serde_json::Value =
            serde_json::from_str(entries.lines().nth(1).unwrap()).unwrap();
        assert_eq!(entries.lines().count(), 2);
        assert_eq!(revocation["purpose"], "crash_reports");
        assert_eq!(revocation["granted"], false);
        assert_eq!(revocation["source"], "settings");
    }

    #[test]
    fn store_error_maps_invalid_arg_with_path_param() {
        let ipc = map_store_error(StoreError::InvalidArg {
            path: "/paths/logs_dir".into(),
        });
        assert_eq!(ipc.code, ErrorCode::InvalidArg);
        assert_eq!(
            ipc.params.as_ref().and_then(|p| p.get("path")),
            Some(&ParamValue::Str("/paths/logs_dir".into()))
        );
    }
}
