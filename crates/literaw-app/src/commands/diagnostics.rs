//! `app_log_frontend` (SPEC-F06 REQ-F06-15): webview errors into the core log, target `ui`.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ipc::error::IpcError;
use crate::ipc::guard::{IpcResult, ipc_guard_with_request};

const WINDOW: Duration = Duration::from_mins(1);
const MAX_RECORDS: u32 = 20;
const MAX_RECORD_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum FrontendLevel {
    Error,
    Warn,
    Info,
}

#[derive(Debug)]
struct Window {
    start: Option<Instant>,
    logged: u32,
    dropped: u32,
}

impl Window {
    const EMPTY: Self = Self {
        start: None,
        logged: 0,
        dropped: 0,
    };

    /// Ends an expired window, writing the one summary record if anything was dropped.
    fn roll(&mut self, now: Instant) {
        if self
            .start
            .is_some_and(|s| now.saturating_duration_since(s) >= WINDOW)
        {
            if self.dropped > 0 {
                tracing::warn!(target: "ui", dropped = self.dropped, "đã bỏ {}", self.dropped);
            }
            *self = Self::EMPTY;
        }
    }
}

/// Rate limiter in front of the log: 20 records per minute, then one summary.
#[derive(Debug)]
pub struct FrontendLog(Mutex<Window>);

impl Default for FrontendLog {
    fn default() -> Self {
        Self::new()
    }
}

fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

impl FrontendLog {
    #[must_use]
    pub const fn new() -> Self {
        Self(Mutex::new(Window::EMPTY))
    }

    /// Logs or drops one record. On the first drop of a window, returns when to [`Self::flush`].
    pub fn record(
        &self,
        now: Instant,
        level: FrontendLevel,
        message: &str,
        stack: Option<&str>,
    ) -> Option<Instant> {
        let mut window = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        window.roll(now);
        let start = *window.start.get_or_insert(now);
        if window.logged >= MAX_RECORDS {
            window.dropped += 1;
            return (window.dropped == 1).then(|| start + WINDOW);
        }
        window.logged += 1;
        let message = cut(message, MAX_RECORD_BYTES);
        let stack = stack.map(|s| cut(s, MAX_RECORD_BYTES - message.len()));
        match level {
            FrontendLevel::Error => tracing::error!(target: "ui", stack, "{message}"),
            FrontendLevel::Warn => tracing::warn!(target: "ui", stack, "{message}"),
            FrontendLevel::Info => tracing::info!(target: "ui", stack, "{message}"),
        }
        None
    }

    /// Writes the pending summary once its window is over.
    pub fn flush(&self, now: Instant) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .roll(now);
    }
}

static FRONTEND_LOG: FrontendLog = FrontendLog::new();

/// Writes one webview record to the core log (redacted by the log writer).
///
/// # Errors
/// Returns `IpcError` (`ErrorCode::Unknown`) only if logging panics.
#[tauri::command]
pub async fn app_log_frontend(
    level: FrontendLevel,
    message: String,
    stack: Option<String>,
) -> IpcResult<()> {
    ipc_guard_with_request::<_, (), IpcError, _, _>(
        "app_log_frontend",
        &(level, &message, &stack),
        || async {
            if let Some(at) = FRONTEND_LOG.record(Instant::now(), level, &message, stack.as_deref())
            {
                // At most one sleeper per window, so a plain thread is enough.
                std::thread::spawn(move || {
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    FRONTEND_LOG.flush(Instant::now());
                });
            }
            Ok(())
        },
    )
    .await
}
