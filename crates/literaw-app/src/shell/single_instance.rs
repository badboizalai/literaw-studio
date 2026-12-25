//! One window per user (REQ-U01-15): a second launch hands its paths to the first and exits.

use std::path::Path;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Listener, Manager, Wry};

use super::open_paths::{PendingPaths, UI_READY, emit, existing_paths};

/// Must be the first plugin registered, so a second instance exits before doing any work.
#[must_use]
pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_single_instance::init(|app, argv, cwd| {
        if let Some(window) = app.get_webview_window("main") {
            // Best effort: the paths are delivered even if the window manager refuses.
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        let paths = existing_paths(argv.into_iter().skip(1).map(Into::into), Path::new(&cwd));
        emit(app, app.state::<PendingPaths>().push(paths));
    })
}

/// Queues this process's own arguments and sends them once the UI listens.
pub fn start(app: &AppHandle) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let paths = existing_paths(std::env::args_os().skip(1), &cwd);
    emit(app, app.state::<PendingPaths>().push(paths));
    let handle = app.clone();
    app.listen_any(UI_READY, move |_| {
        emit(&handle, handle.state::<PendingPaths>().ready());
    });
}
