//! SPEC-D06 T-D06-06: consent IPC, destination availability and Air-gapped.
#![allow(clippy::unwrap_used)]

use literaw_app::ipc::events::SettingsChanged;
use literaw_app::ipc::guard::IpcResult;
use literaw_app::privacy::PrivacyState;
use literaw_app::privacy::commands::{self, ConsentOrigin, ConsentSaved};
use literaw_app::privacy::consent::POLICY_VERSION;
use literaw_core::settings::SettingsStore;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Listener, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const DSN: &str = "https://public-key@example.invalid/42";

// The real command takes a Wry handle; this one differs only in the runtime.
#[tauri::command]
async fn priv_set_consent(
    app: AppHandle<MockRuntime>,
    state: State<'_, PrivacyState>,
    telemetry: bool,
    crash: bool,
    source: ConsentOrigin,
) -> IpcResult<ConsentSaved> {
    state.set_consent(&app, telemetry, crash, source).await
}

struct Fixture {
    _dir: tempfile::TempDir,
    settings: Arc<SettingsStore>,
    webview: WebviewWindow<MockRuntime>,
    changes: Arc<Mutex<Vec<Vec<String>>>>,
}

impl Fixture {
    fn new(dsn: Option<&str>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let settings = Arc::new(SettingsStore::load(dir.path().join("settings.json")));
        let app = mock_builder()
            .manage(PrivacyState::open(Arc::clone(&settings), dsn))
            .invoke_handler(tauri::generate_handler![
                commands::priv_get_consent,
                priv_set_consent
            ])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        tauri_specta::Builder::<MockRuntime>::new()
            .events(tauri_specta::collect_events![SettingsChanged])
            .mount_events(&app)
            .unwrap();
        let changes = Arc::new(Mutex::new(Vec::new()));
        let received = Arc::clone(&changes);
        app.listen("settings://changed", move |event| {
            let payload: SettingsChanged = serde_json::from_str(event.payload()).unwrap();
            received.lock().unwrap().push(payload.paths);
        });
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();
        Self {
            _dir: dir,
            settings,
            webview,
            changes,
        }
    }

    fn invoke(&self, cmd: &str, body: Value) -> Result<Value, Value> {
        get_ipc_response(
            &self.webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: self.webview.url().unwrap(),
                body: InvokeBody::Json(body),
                headers: tauri::http::HeaderMap::new(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }

    fn get(&self) -> Value {
        self.invoke("priv_get_consent", json!({})).unwrap()
    }

    fn set(&self, crash: bool, telemetry: bool, source: &str) -> Result<Value, Value> {
        self.invoke(
            "priv_set_consent",
            json!({ "crash": crash, "telemetry": telemetry, "source": source }),
        )
    }
}

// TC-INT-TEL-003: no destination means no prompt and no way to grant that purpose.
#[test]
fn absent_and_invalid_dsns_hide_crash_consent() {
    for dsn in [
        None,
        Some(""),
        Some("https://example.invalid/42"),
        Some("not a DSN"),
    ] {
        let f = Fixture::new(dsn);
        assert_eq!(
            f.get(),
            json!({
                "crash": false, "telemetry": false, "crashAvailable": false, "telemetryAvailable": false,
                "airGapped": false, "needsPrompt": false, "consentVersion": null
            })
        );
        assert_eq!(
            f.set(true, false, "settings").unwrap_err()["code"],
            "E_INVALID_ARG"
        );
        assert!(!f.settings.path().exists());
        assert!(f.changes.lock().unwrap().is_empty());
    }
    let f = Fixture::new(Some(DSN));
    assert_eq!(f.get()["telemetryAvailable"], false);
    assert_eq!(
        f.set(false, true, "settings").unwrap_err()["code"],
        "E_INVALID_ARG"
    );
    assert!(f.changes.lock().unwrap().is_empty());
}

// TC-INT-TEL-001: a hand-edited flag does not grant consent and Later records a decision.
#[test]
fn a_flag_without_a_policy_version_is_off_and_declining_clears_the_prompt() {
    for hand_edited in [false, true] {
        let f = Fixture::new(Some(DSN));
        f.settings
            .update_internal(|s| s.privacy.crash_reports = hand_edited)
            .unwrap();
        let status = f.get();
        assert_eq!(status["crash"], false);
        assert_eq!(status["telemetry"], false);
        assert_eq!(status["needsPrompt"], true);
        assert_eq!(
            f.set(false, false, "first_run_dialog").unwrap(),
            json!({"consentVersion": POLICY_VERSION})
        );
        assert_eq!(f.get()["needsPrompt"], false);

        // Declining on a fresh install logs nothing; clearing a saved flag logs its revocation.
        let log = f.settings.path().with_file_name("consent-log.jsonl");
        assert_eq!(log.exists(), hand_edited);
        if hand_edited {
            let text = std::fs::read_to_string(log).unwrap();
            let record: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(record["granted"], false);
            assert_eq!(record["source"], "first_run_dialog");
        }
    }
}

// The UI cannot claim the source reserved for the app's own policy reset.
#[test]
fn internal_consent_source_is_rejected() {
    let f = Fixture::new(Some(DSN));
    assert!(f.set(true, false, "policy_major_reset").is_err());
    assert_eq!(f.get()["crash"], false);
}

// TC-INT-TEL-003: Air-gapped overrides effective consent without changing the saved decision.
#[test]
fn consent_changes_emit_paths_and_air_gapped_preserves_the_grant() {
    let f = Fixture::new(Some(DSN));
    f.set(true, false, "settings").unwrap();
    f.set(true, false, "settings").unwrap();
    let paths = f.changes.lock().unwrap().clone();
    assert_eq!(
        paths,
        vec![vec![
            "/privacy/consent_at",
            "/privacy/consent_version",
            "/privacy/crash_reports"
        ]]
    );
    assert_eq!(f.get()["crash"], true);

    let set_air_gapped = |value| {
        f.settings
            .apply_patch(&json!({"privacy": {"air_gapped": value}}))
            .unwrap()
    };
    set_air_gapped(true);
    let status = f.get();
    assert_eq!(status["airGapped"], true);
    assert_eq!(status["crash"], false);
    assert_eq!(status["crashAvailable"], true);
    assert!(f.settings.get().privacy.crash_reports);
    set_air_gapped(false);
    assert_eq!(f.get()["crash"], true);

    f.set(false, false, "settings").unwrap();
    assert_eq!(f.get()["crash"], false);
    let changes = f.changes.lock().unwrap();
    assert_eq!(changes.len(), 2);
    assert!(
        changes[1]
            .iter()
            .any(|path| path == "/privacy/crash_reports")
    );
}
