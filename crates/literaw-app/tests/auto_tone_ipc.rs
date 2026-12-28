//! TC-INT-TONE-003: auto tone proposal and its application over Tauri's mock runtime.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use literaw_app::develop::auto_commands::{self, AutoToneFrame, AutoToneFrames};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::{commands, history_commands};
use literaw_core::graph::Roi;
use literaw_core::nodes::tone::GREY;
use literaw_core::params::SourceKind;
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

fn webview(
    rgba: Option<Arc<[[f32; 4]]>>,
) -> (
    tauri::App<MockRuntime>,
    WebviewWindow<MockRuntime>,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &dir.path().join("image.raf"),
            source: SourceInfo {
                filename: "image.raf".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: 64,
                    h: 64,
                },
                3,
            ),
            stamp: "20261228T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let frames = AutoToneFrames::default();
    if let Some(rgba) = rgba {
        frames.publish(
            "s1",
            AutoToneFrame {
                rgba,
                width: 8,
                faces: Vec::new(),
            },
        );
    }
    let app = mock_builder()
        .manage(sessions)
        .manage(frames)
        .invoke_handler(tauri::generate_handler![
            auto_commands::dev_auto_tone,
            commands::dev_get_params,
            commands::dev_set_params,
            history_commands::dev_undo,
        ])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let view = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    (app, view, dir)
}

fn call(view: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    get_ipc_response(
        view,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: body.into(),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

// TC-INT-TONE-003
#[test]
fn proposal_preserves_params_and_applies_as_one_undo() {
    let grey = GREY / 4.0;
    let (_app, view, _dir) = webview(Some(vec![[grey, grey, grey, 0.0]; 64].into()));
    let session = json!({"sessionId": "s1"});
    let before = call(&view, "dev_get_params", session.clone()).unwrap();
    let patch = call(&view, "dev_auto_tone", session.clone()).unwrap();
    assert_eq!(
        patch,
        json!({
            "exposure": {"ev": 1.7},
            "tone": {"highlights": 0, "shadows": 0, "whites": 25, "blacks": -20, "contrast": 30}
        })
    );
    let mut with_wb = patch.clone();
    with_wb["wb"] = json!({"mode": "auto"});
    assert_eq!(
        call(
            &view,
            "dev_auto_tone",
            json!({"sessionId": "s1", "includeWb": true})
        )
        .unwrap(),
        with_wb
    );
    assert_eq!(
        call(&view, "dev_get_params", session.clone()).unwrap(),
        before
    );

    call(
        &view,
        "dev_set_params",
        json!({"sessionId": "s1", "patch": with_wb}),
    )
    .unwrap();
    let after = call(&view, "dev_get_params", session.clone()).unwrap();
    assert_eq!(after["params"]["wb"]["mode"], "auto");
    assert!(after["params"]["exposure"]["ev"].as_f64().unwrap() > 1.5);
    call(&view, "dev_undo", session.clone()).unwrap();
    assert_eq!(
        call(&view, "dev_get_params", session).unwrap()["params"],
        before["params"]
    );
}

// TC-INT-TONE-003
#[test]
fn unknown_session_and_missing_frame_are_rejected() {
    let (_app, view, _dir) = webview(None);
    for (session, code) in [("unknown", "E_NOT_FOUND"), ("s1", "E_INVALID_STATE")] {
        let err = call(
            &view,
            "dev_auto_tone",
            json!({"sessionId": session, "includeWb": false}),
        )
        .unwrap_err();
        assert_eq!(err["code"], code, "{err}");
    }
}
