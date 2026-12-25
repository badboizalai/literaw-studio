//! Paths handed to the app (argv, second instance) on their way to the UI (REQ-U01-15).

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use tauri::{Emitter, Manager, Runtime};

use crate::ipc::events::{AppOpenPaths, MAX_EVENT_PAYLOAD, emit_checked};

/// The UI emits this once it listens to `app://open-paths`.
pub const UI_READY: &str = "app://open-paths-ready";

/// The arguments that name something on disk, made absolute against `cwd`. The text is otherwise
/// untouched, so Unicode, UNC and `\\?\` forms survive.
pub fn existing_paths(args: impl IntoIterator<Item = OsString>, cwd: &Path) -> Vec<String> {
    args.into_iter()
        .filter(|arg| !arg.is_empty())
        .map(|arg| cwd.join(arg))
        .filter(|path| path.exists())
        .filter_map(|path| path.into_os_string().into_string().ok())
        .collect()
}

/// Splits `paths` into events of at most [`MAX_EVENT_PAYLOAD`] bytes.
#[must_use]
pub fn batches(paths: Vec<String>) -> Vec<AppOpenPaths> {
    const ENVELOPE: usize = r#"{"paths":[]}"#.len();
    let mut out: Vec<AppOpenPaths> = Vec::new();
    let mut size = 0;
    for path in paths {
        // JSON string plus its comma.
        let len = serde_json::Value::from(path.as_str()).to_string().len() + 1;
        if ENVELOPE + len > MAX_EVENT_PAYLOAD {
            tracing::warn!("path too long for an event, skipped");
            continue;
        }
        match out.last_mut() {
            Some(event) if size + len <= MAX_EVENT_PAYLOAD => {
                size += len;
                event.paths.push(path);
            }
            _ => {
                size = ENVELOPE + len;
                out.push(AppOpenPaths { paths: vec![path] });
            }
        }
    }
    out
}

/// Holds paths until the UI listens, so a cold start loses none.
#[derive(Debug, Default)]
pub struct PendingPaths(Mutex<(bool, Vec<String>)>);

impl PendingPaths {
    /// Queues `paths`; returns what must be emitted now.
    pub fn push(&self, paths: Vec<String>) -> Vec<String> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.0 {
            return paths;
        }
        state.1.extend(paths);
        Vec::new()
    }

    /// Marks the UI as listening; returns everything queued.
    pub fn ready(&self) -> Vec<String> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = true;
        std::mem::take(&mut state.1)
    }
}

/// Emits `paths` as `app://open-paths`.
pub fn emit<R: Runtime, H: Emitter<R> + Manager<R>>(handle: &H, paths: Vec<String>) {
    for event in batches(paths) {
        if let Err(err) = emit_checked(handle, &event) {
            tracing::error!(error = %err, "app://open-paths not sent");
        }
    }
}
