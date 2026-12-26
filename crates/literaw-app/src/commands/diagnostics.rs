//! SPEC-F06 crash notices and frontend logging IPC.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_telemetry::crash::{CrashEntry, CrashKind, CrashLedger};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{AppHandle, Listener, Manager};
use tauri_specta::Event;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::emit_checked;
use crate::ipc::guard::{IpcResult, ipc_guard, ipc_guard_with_request};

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

/// A crash report summary with an opaque ID and a byte count bounded for TypeScript.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CrashReport {
    id: String,
    kind: CrashReportKind,
    at: String,
    has_minidump: bool,
    bytes: u32,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum CrashReportKind {
    Panic,
    Native,
}

impl From<CrashEntry> for CrashReport {
    fn from(report: CrashEntry) -> Self {
        Self {
            id: report.id,
            kind: match report.kind {
                CrashKind::Panic => CrashReportKind::Panic,
                CrashKind::Native => CrashReportKind::Native,
            },
            at: report.at,
            has_minidump: report.has_minidump,
            bytes: u32::try_from(report.bytes).unwrap_or(u32::MAX),
        }
    }
}

#[derive(Debug, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
#[tauri_specta(event_name = "app://crash-pending")]
pub struct AppCrashPending {
    count: u32,
    last_at: String,
}

fn crash_pending(ledger: &CrashLedger) -> std::io::Result<Option<AppCrashPending>> {
    let reports = ledger.pending()?;
    Ok(reports.first().map(|last| AppCrashPending {
        count: u32::try_from(reports.len()).unwrap_or(u32::MAX),
        last_at: last.at.clone(),
    }))
}

/// Emits the startup notice once the webview signals that its shell listeners are installed.
pub fn notify_crash_pending(app: &AppHandle) {
    let handle = app.clone();
    app.clone().once_any(
        crate::shell::open_paths::UI_READY,
        move |_| match crash_pending(&handle.state::<CrashLedger>()) {
            Ok(Some(event)) => {
                if let Err(err) = emit_checked(&handle, &event) {
                    tracing::warn!(error = %err, "failed to emit pending crash notice");
                }
            }
            Ok(None) => {}
            Err(err) => tracing::warn!(error = %err, "failed to list pending crash reports"),
        },
    );
}

fn crash_io_error(err: &std::io::Error) -> IpcError {
    tracing::warn!(error = %err, "crash ledger I/O failed");
    IpcError::new(ErrorCode::Unknown)
}

/// Lists pending local crash reports.
///
/// # Errors
/// Returns `E_UNKNOWN` if the crash ledger cannot be read.
#[tauri::command]
pub async fn app_crash_list(ledger: tauri::State<'_, CrashLedger>) -> IpcResult<Vec<CrashReport>> {
    ipc_guard("app_crash_list", || async {
        let reports = ledger.pending().map_err(|err| crash_io_error(&err))?;
        Ok::<_, IpcError>(reports.into_iter().map(CrashReport::from).collect())
    })
    .await
}

/// Acknowledges a local crash report by ID.
///
/// # Errors
/// Returns `E_NOT_FOUND` for an unknown ID, or `E_UNKNOWN` if the ledger cannot be updated.
#[tauri::command]
pub async fn app_crash_dismiss(ledger: tauri::State<'_, CrashLedger>, id: String) -> IpcResult<()> {
    ipc_guard_with_request("app_crash_dismiss", &id, || async {
        if ledger.dismiss(&id).map_err(|err| crash_io_error(&err))? {
            Ok(())
        } else {
            Err(IpcError::new(ErrorCode::NotFound))
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // TC-INT-LOG-003
    #[test]
    fn crash_pending_event_contains_only_count_and_latest_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = CrashLedger::new(dir.path().to_owned());
        assert!(crash_pending(&ledger).unwrap().is_none());
        std::fs::write(dir.path().join("20261226T090000Z-abc123.dmp"), b"MDMP").unwrap();
        let event = crash_pending(&ledger).unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            serde_json::json!({"count": 1, "lastAt": "2026-12-26T09:00:00Z"})
        );
    }
}
