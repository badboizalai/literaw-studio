//! LiteRAW Studio — Tauri 2 host (SPEC-F00 skeleton: one empty window).
// Prevents an extra console window on Windows in release; DO NOT REMOVE.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("LiteRAW Studio failed to start: {err}");
        std::process::exit(1);
    }
}
