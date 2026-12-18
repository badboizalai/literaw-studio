//! LiteRAW Studio — Tauri 2 host.
// Prevents an extra console window on Windows in release; DO NOT REMOVE.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let builder = literaw_app::ipc::builder();
    if let Err(err) = tauri::Builder::default()
        .invoke_handler(builder.invoke_handler())
        .run(tauri::generate_context!())
    {
        eprintln!("LiteRAW Studio failed to start: {err}");
        std::process::exit(1);
    }
}
