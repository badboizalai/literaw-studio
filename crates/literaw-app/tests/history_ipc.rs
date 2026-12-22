//! T-P13-17 — model-based undo/redo over real Tauri IPC (mock runtime): a store that only sees
//! wire events and command responses must match a reference model (AC-P13-15).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::{commands, history_commands};
use literaw_core::graph::Roi;
use literaw_core::params::SourceKind;
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use proptest::prelude::*;
use serde_json::{Value, json};
use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Wire events in emission order, as the webview would receive them.
type Wire = Arc<Mutex<Vec<(&'static str, Value)>>>;

struct Fixture {
    dir: PathBuf,
    webview: WebviewWindow<MockRuntime>,
    events: Wire,
    _app: tauri::App<MockRuntime>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture() -> Fixture {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-p13-17-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let events = Wire::default();
    let (params_sink, history_sink) = (events.clone(), events.clone());
    let image = dir.join("IMG_0001.RAF");
    let view = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &image,
            source: SourceInfo {
                filename: "IMG_0001.RAF".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (view, 1),
            stamp: "20261222T000000",
        },
        move |e| {
            let wire = serde_json::to_value(e).unwrap();
            params_sink.lock().unwrap().push(("params", wire));
        },
        |_| {},
        move |e| {
            let wire = serde_json::to_value(e).unwrap();
            history_sink.lock().unwrap().push(("history", wire));
        },
    )
    .unwrap();

    let app = mock_builder()
        .manage(sessions)
        .invoke_handler(tauri::generate_handler![
            commands::dev_get_params,
            commands::dev_set_params,
            commands::dev_reset_params,
            history_commands::dev_undo,
            history_commands::dev_redo,
            history_commands::dev_history_list,
            history_commands::dev_history_goto
        ])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    Fixture {
        dir,
        webview,
        events,
        _app: app,
    }
}

impl Fixture {
    fn invoke(&self, cmd: &str, mut args: Value) -> Value {
        args["sessionId"] = json!("s1");
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&self.webview, request)
            .unwrap_or_else(|e| panic!("{cmd}: {e}"))
            .deserialize()
            .unwrap()
    }

    fn params_now(&self) -> Value {
        self.invoke("dev_get_params", json!({}))["params"].clone()
    }
}

/// What the UI knows: history flags from `dev://history-changed`, params refetched whenever
/// `dev://params-changed` carries a newer version.
#[derive(Default)]
struct UiStore {
    params: Value,
    version: u64,
    head: u64,
    count: u64,
    can_undo: bool,
    can_redo: bool,
}

impl UiStore {
    fn drain(&mut self, f: &Fixture) {
        let batch = std::mem::take(&mut *f.events.lock().unwrap());
        let mut stale = false;
        for (kind, e) in batch {
            assert_eq!(e["sessionId"], "s1");
            if kind == "history" {
                self.head = e["head"].as_u64().unwrap();
                self.count = e["count"].as_u64().unwrap();
                self.can_undo = e["canUndo"].as_bool().unwrap();
                self.can_redo = e["canRedo"].as_bool().unwrap();
            } else if e["version"].as_u64().unwrap() > self.version {
                self.version = e["version"].as_u64().unwrap();
                stale = true;
            }
        }
        if stale {
            self.params = f.params_now();
        }
    }
}

#[derive(Debug, Clone)]
enum Op {
    Set(u8, i8),
    Reset,
    Undo,
    Redo,
    Goto(prop::sample::Index),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..3u8, -2..3i8).prop_map(|(k, v)| Op::Set(k, v)),
        1 => Just(Op::Reset),
        2 => Just(Op::Undo),
        2 => Just(Op::Redo),
        1 => any::<prop::sample::Index>().prop_map(Op::Goto),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    // TC-INT-IPC-012, TC-UNIT-UI-004
    #[test]
    fn ui_store_matches_core_over_ipc(ops in prop::collection::vec(op(), 500)) {
        let f = fixture();
        let mut ui = UiStore { params: json!({}), ..UiStore::default() };
        let mut states = vec![json!({})];
        let mut head = 0usize;
        for (step, op) in ops.into_iter().enumerate() {
            let edit = matches!(op, Op::Set(..) | Op::Reset);
            match op {
                Op::Set(k, v) => {
                    let patch = match k {
                        0 => json!({"vibrance": v}),
                        1 => json!({"saturation": v}),
                        _ => json!({"tone": {"shadows": v}}),
                    };
                    // A unique key keeps the 800 ms coalescing out of the way.
                    f.invoke(
                        "dev_set_params",
                        json!({"patch": patch, "label": null, "coalesceKey": step.to_string()}),
                    );
                }
                Op::Reset => {
                    f.invoke("dev_reset_params", json!({"scope": "all", "path": null}));
                }
                Op::Undo => {
                    f.invoke("dev_undo", json!({}));
                    head = head.saturating_sub(1);
                }
                Op::Redo => {
                    f.invoke("dev_redo", json!({}));
                    head = (head + 1).min(states.len() - 1);
                }
                Op::Goto(i) => {
                    head = i.index(states.len());
                    f.invoke("dev_history_goto", json!({"index": head}));
                }
            }
            ui.drain(&f);
            if edit {
                let now = f.params_now();
                if now != states[head] {
                    states.truncate(head + 1);
                    states.push(now);
                    head += 1;
                }
            }
            prop_assert_eq!(&ui.params, &states[head]);
            prop_assert_eq!(ui.head, head as u64);
            prop_assert_eq!(ui.count, states.len() as u64 - 1);
            prop_assert_eq!(ui.can_undo, head > 0);
            prop_assert_eq!(ui.can_redo, head < states.len() - 1);
            let list = f.invoke("dev_history_list", json!({}));
            prop_assert_eq!(&list["head"], &json!(head));
            prop_assert_eq!(list["entries"].as_array().unwrap().len(), states.len() - 1);
        }
    }
}
