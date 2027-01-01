//! Startup checks that run before Tauri and crash reporting (REQ-D01-16/17).

use crate::{i18n::Catalog, paths::AppPaths};

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("WebView2 Runtime is missing")]
    MissingWebview,
    #[error("portable data directory is not writable")]
    PortableNotWritable(#[source] std::io::Error),
}

impl StartupError {
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::MissingWebview => 3,
            Self::PortableNotWritable(_) => 4,
        }
    }

    /// Show the native bilingual startup message before the web UI is available.
    pub fn show(&self) {
        let mut catalog = Catalog::embedded();
        let key = match self {
            Self::MissingWebview => "common.installer.webview2.missing_runtime",
            Self::PortableNotWritable(_) => "common.installer.portable.not_writable",
        };
        let message = |catalog: &Catalog| {
            if matches!(self, Self::MissingWebview) {
                format!(
                    "{}\n{}",
                    catalog.tr(key, &[]),
                    catalog.tr("common.installer.webview2.failed", &[])
                )
            } else {
                catalog.tr(key, &[])
            }
        };
        let vi = message(&catalog);
        catalog.set_locale("en");
        show_message(&format!("{vi}\n\n{}", message(&catalog)));
    }
}

/// Checks the runtime before making portable directories or initializing app services.
///
/// # Errors
/// Returns the startup error and its corresponding exit code (3 or 4).
pub fn preflight(
    paths: &AppPaths,
    webview_available: impl FnOnce() -> bool,
) -> Result<(), StartupError> {
    if !webview_available() {
        return Err(StartupError::MissingWebview);
    }
    paths
        .prepare_portable()
        .map_err(StartupError::PortableNotWritable)
}

#[must_use]
pub fn runtime_available() -> bool {
    #[cfg(windows)]
    {
        // Tauri/Wry calls the WebView2 loader without creating a webview.
        tauri::webview_version().is_ok_and(|version| !version.is_empty())
    }
    #[cfg(not(windows))]
    {
        true
    }
}

#[cfg(windows)]
fn show_message(message: &str) {
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let message = wide(message);
    let caption = wide("LiteRAW Studio");
    // SAFETY: Both UTF-16 strings are NUL terminated and live throughout the synchronous call.
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[cfg(not(windows))]
fn show_message(message: &str) {
    eprintln!("{message}");
}
