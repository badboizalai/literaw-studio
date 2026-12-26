//! TC-INT-IPC-003: argument validation through the real Tauri command on the mock runtime.
#![allow(clippy::unwrap_used)]

use std::sync::mpsc::channel;

use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands;
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use proptest::prelude::*;
use serde_json::{Value, json};
use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

struct Fixture {
    webview: WebviewWindow<MockRuntime>,
    _app: tauri::App<MockRuntime>,
}

impl Fixture {
    fn new() -> Self {
        let sessions = SessionRegistry::default();
        let (history, _) = channel();
        let kind = SourceKind::Raw;
        sessions.open(EditSession::new(
            "s1",
            "img1",
            ParamStore::new(DevelopParams::defaults_for(kind), kind),
            (
                Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                1,
            ),
            history,
            |_| {},
        ));
        let app = mock_builder()
            .manage(sessions)
            .invoke_handler(tauri::generate_handler![commands::dev_set_params])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .unwrap();
        Self { webview, _app: app }
    }

    fn set_params(&self, args: Value) -> Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        get_ipc_response(
            &self.webview,
            InvokeRequest {
                cmd: "dev_set_params".into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: HeaderMap::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }
}

// TC-INT-IPC-003
#[test]
fn rejects_out_of_range_shadows_and_accepts_a_valid_patch() {
    let fixture = Fixture::new();
    let error = fixture
        .set_params(json!({"sessionId": "s1", "patch": {"tone": {"shadows": 500}}}))
        .unwrap_err();
    assert_eq!(error["code"], "E_INVALID_ARG", "{error}");
    assert_eq!(error["messageKey"], "common.error.invalid_arg");
    assert_eq!(
        error["params"],
        json!({"path": "/tone/shadows", "min": -100.0, "max": 100.0})
    );
    assert_eq!(
        fixture.set_params(json!({"sessionId": "s1", "patch": {"tone": {"shadows": 25}}})),
        Ok(json!({"paramsVersion": 1}))
    );
}

// TC-INT-IPC-003
#[test]
fn rejects_missing_and_wrongly_typed_command_arguments() {
    let fixture = Fixture::new();
    for (args, key) in [
        (json!({"patch": {}}), "sessionId"),
        (json!({"sessionId": 123, "patch": {}}), "sessionId"),
        (json!({"sessionId": "s1"}), "patch"),
        (
            json!({"sessionId": "s1", "patch": {}, "label": []}),
            "label",
        ),
    ] {
        let error = fixture.set_params(args).unwrap_err();
        // REQ-F04-16: the TS client normalizes this wire string to E_INVALID_ARG.
        assert!(
            error.as_str().is_some_and(|message| {
                message.starts_with(&format!(
                    "invalid args `{key}` for command `dev_set_params`:"
                ))
            }),
            "{error}"
        );
    }
}

fn arb_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        (-500i32..=500).prop_map(Value::from),
        (-500.0f64..500.0).prop_map(Value::from),
        ".{0,12}".prop_map(Value::from),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::from),
            prop::collection::btree_map("[a-z]{1,8}", inner, 0..4)
                .prop_map(|entries| Value::Object(entries.into_iter().collect())),
        ]
    })
}

proptest! {
    // TC-INT-IPC-003
    #[test]
    fn json_patches_only_succeed_or_return_invalid_arg(
        patch in prop_oneof![
            arb_json(),
            arb_json().prop_map(|shadows| json!({"tone": {"shadows": shadows}})),
        ],
    ) {
        let fixture = Fixture::new();
        match fixture.set_params(json!({"sessionId": "s1", "patch": patch})) {
            Ok(response) => prop_assert!(response["paramsVersion"].is_u64(), "{response}"),
            Err(error) => {
                // A handler panic would be reported as E_UNKNOWN by ipc_guard.
                prop_assert_eq!(&error["code"], "E_INVALID_ARG");
                prop_assert_eq!(&error["messageKey"], "common.error.invalid_arg");
                prop_assert!(error["params"]["path"].is_string(), "{error}");
            }
        }
    }
}
