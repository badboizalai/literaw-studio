use f04_specta_spike::*;
use tauri::{
    WebviewWindowBuilder,
    ipc::{CallbackFn, InvokeBody},
    test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets},
    webview::InvokeRequest,
};
use tauri::Listener;
use tauri_specta::Event;

fn app() -> (tauri::App<MockRuntime>, tauri::WebviewWindow<MockRuntime>) {
    let b = builder();
    let app = mock_builder()
        .invoke_handler(b.invoke_handler())
        .build(mock_context(noop_assets()))
        .unwrap();
    b.mount_events(&app).unwrap();
    let w = WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    (app, w)
}

fn call(w: &tauri::WebviewWindow<MockRuntime>, cmd: &str, body: serde_json::Value) -> Result<String, String> {
    tauri::test::get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| format!("{b:?}"))
    .map_err(|e| e.to_string())
}

#[test]
fn export_bindings() {
    let b = builder();

    b.export(specta_typescript::Typescript::default(), std::env::var("OUT").as_deref().unwrap_or("bindings.ts")).unwrap();
    println!("{}", std::fs::read_to_string(std::env::var("OUT").as_deref().unwrap_or("bindings.ts")).unwrap());
}

#[test]
fn ok_and_bad_params() {
    let (_a, w) = app();
    println!("OK        => {:?}", call(&w, "ping", serde_json::json!({"n": 1})));
    println!("WRONGTYPE => {:?}", call(&w, "ping", serde_json::json!({"n": "x"})));
    println!("MISSING   => {:?}", call(&w, "ping", serde_json::json!({})));
    println!("NEGATIVE  => {:?}", call(&w, "ping", serde_json::json!({"n": -1})));
    println!("UNKNOWNCMD=> {:?}", call(&w, "nope", serde_json::json!({})));
}

#[test]
fn panics() {
    let (_a, w) = app();
    println!("GUARDED   => {:?}", call(&w, "boom", serde_json::json!({})));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(&w, "boom_unwrapped", serde_json::json!({}))));
    println!("UNGUARDED => {}", if r.is_err() { "no response: Tauri dropped the response channel (JS promise never settles)" } else { "got response" });
}

#[test]
fn event_name() {
    assert_eq!(DevX::NAME, "dev://x");
    let (app, _w) = app();
    let (tx, rx) = std::sync::mpsc::channel();
    app.listen("dev://x", move |e| tx.send(e.payload().to_string()).unwrap());
    DevX { n: 7 }.emit(&app).unwrap();
    println!("EVENT payload => {}", rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap());
}
