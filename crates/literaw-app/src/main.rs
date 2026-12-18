//! LiteRAW Studio — Tauri 2 host.
// Prevents an extra console window on Windows in release; DO NOT REMOVE.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use literaw_telemetry::init::{LogOptions, init_logging, resolve_logs_dir};
use literaw_telemetry::redact::Redactor;
use literaw_telemetry::writer::SystemClock;

fn main() {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    // shortcut: zero salt and no settings-driven logs_dir yet; upgrade when settings load before logging starts.
    let _log = init_logging(LogOptions {
        logs_dir: resolve_logs_dir(None, local_app_data.as_deref()),
        directive: std::env::var("LITERAW_LOG").ok(),
        console: cfg!(debug_assertions),
        clock: Arc::new(SystemClock),
        redactor: Redactor::new([0; 16], std::env::var("USERNAME").ok()),
    })
    .inspect_err(|err| eprintln!("logging disabled: {err}"))
    .ok();

    let builder = literaw_app::ipc::builder();
    if let Err(err) = tauri::Builder::default()
        .invoke_handler(builder.invoke_handler())
        .run(tauri::generate_context!())
    {
        eprintln!("LiteRAW Studio failed to start: {err}");
        std::process::exit(1);
    }
}
