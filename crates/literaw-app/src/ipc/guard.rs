//! IPC command guard: async `catch_unwind`, PII redaction for `IpcError.detail` and panic logs,
//! `ipc.command` tracing span, and 64 KB JSON payload check
//! (SPEC-F04: REQ-F04-04, REQ-F04-08, REQ-F04-09, REQ-F04-19; CHG-010).

use super::error::{ErrorCode, IpcError};
use super::events::serialized_event_size;
use futures_util::FutureExt;
use literaw_telemetry::redact::Redactor;
use serde::Serialize;
use std::any::Any;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::OnceLock;
use std::time::Instant;
use tracing::Instrument as _;
use tracing::field::Empty;

/// Maximum serialized JSON payload size for any IPC command request or response (64 KB, REQ-F04-08).
pub const MAX_COMMAND_PAYLOAD: usize = 64 * 1024;

/// Standard return type for guarded IPC commands.
pub type IpcResult<T> = Result<T, IpcError>;

static REDACTOR: OnceLock<Redactor> = OnceLock::new();

/// Installs the per-install [`Redactor`] used by [`ipc_guard`] to scrub `IpcError.detail`
/// and caught panic messages before they leave the process. Returns `false` if already set.
pub fn init_redactor(redactor: Redactor) -> bool {
    REDACTOR.set(redactor).is_ok()
}

fn redact_text(text: &str) -> String {
    if let Some(r) = REDACTOR.get() {
        r.redact_text(text)
    } else {
        // Fallback mirrors `literaw_telemetry::redact::PathField`: all-zero salt still hashes
        // path components and redacts emails/IPs before startup installs the salted redactor.
        static FALLBACK: OnceLock<Redactor> = OnceLock::new();
        FALLBACK
            .get_or_init(|| Redactor::new([0; 16], None))
            .redact_text(text)
    }
}

/// Computes the serialized JSON byte length of a command payload without allocating a buffer.
///
/// # Errors
/// Propagates `serde_json::Error` if serialization fails.
pub fn serialized_command_size<T: Serialize>(value: &T) -> Result<usize, serde_json::Error> {
    serialized_event_size(value)
}

/// Checks that a command payload's serialized JSON length is ≤ [`MAX_COMMAND_PAYLOAD`]
/// (REQ-F04-08, REQ-F04-09).
///
/// In debug builds, exceeding the limit trips `debug_assert!`. In release builds, logs a
/// `tracing::warn!` naming the command and returns the full size without truncating data.
///
/// # Errors
/// Propagates `serde_json::Error` if serialization fails.
pub fn check_command_size<T: Serialize>(
    name: &'static str,
    value: &T,
) -> Result<usize, serde_json::Error> {
    let size = serialized_command_size(value)?;
    if size > MAX_COMMAND_PAYLOAD {
        debug_assert!(
            size <= MAX_COMMAND_PAYLOAD,
            "IPC command `{name}` payload is {size} bytes, exceeding {MAX_COMMAND_PAYLOAD} byte limit"
        );
        #[cfg(not(debug_assertions))]
        tracing::warn!(
            command = name,
            bytes = size,
            limit = MAX_COMMAND_PAYLOAD,
            "IPC command payload exceeded size limit"
        );
    }
    Ok(size)
}

/// Wraps an async IPC command handler with mandatory panic catching (CHG-010),
/// `ipc.command` debug span (`name`, `ms`, `req_bytes`, `resp_bytes`, `ok`),
/// PII redaction of `IpcError.detail`, and 64 KB response payload enforcement.
///
/// # Errors
/// Returns the handler's mapped [`IpcError`] (with `detail` redacted via `literaw-telemetry`),
/// or [`ErrorCode::Unknown`] if the handler panics.
pub async fn ipc_guard<T, E, F, Fut>(name: &'static str, f: F) -> IpcResult<T>
where
    T: Serialize,
    E: Into<IpcError>,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    guard_inner(name, 0, f).await
}

/// Variant of [`ipc_guard`] that also measures and size-checks the serialized request payload
/// (`req_bytes` on the `ipc.command` span, 64 KB limit per REQ-F04-08/09).
///
/// # Errors
/// Returns the handler's mapped [`IpcError`] (with `detail` redacted via `literaw-telemetry`),
/// or [`ErrorCode::Unknown`] if the handler panics.
pub async fn ipc_guard_with_request<Req, T, E, F, Fut>(
    name: &'static str,
    req: &Req,
    f: F,
) -> IpcResult<T>
where
    Req: Serialize,
    T: Serialize,
    E: Into<IpcError>,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let req_bytes = check_command_size(name, req).unwrap_or(0);
    guard_inner(name, req_bytes, f).await
}

async fn guard_inner<T, E, F, Fut>(name: &'static str, req_bytes: usize, f: F) -> IpcResult<T>
where
    T: Serialize,
    E: Into<IpcError>,
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let span = tracing::debug_span!(
        "ipc.command",
        name,
        ms = Empty,
        req_bytes,
        resp_bytes = Empty,
        ok = Empty,
    );
    let started = Instant::now();

    // Calling `f()` inside the async block ensures both synchronous closure panics and async
    // polling panics are caught (Tauri does not catch panics in async commands, CHG-010).
    let outcome = AssertUnwindSafe(async move { f().await }.instrument(span.clone()))
        .catch_unwind()
        .await;

    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    match outcome {
        Ok(Ok(value)) => {
            let resp_bytes = check_command_size(name, &value).unwrap_or(0);
            span.record("ms", elapsed_ms);
            span.record("resp_bytes", resp_bytes);
            span.record("ok", true);
            Ok(value)
        }
        Ok(Err(err)) => {
            let ipc_err = sanitize_error(err.into());
            let resp_bytes = serialized_command_size(&ipc_err).unwrap_or(0);
            span.record("ms", elapsed_ms);
            span.record("resp_bytes", resp_bytes);
            span.record("ok", false);
            Err(ipc_err)
        }
        Err(payload) => {
            let redacted = redact_text(panic_message(payload.as_ref()));
            span.in_scope(|| {
                tracing::error!(
                    command = name,
                    detail = %redacted,
                    "panic caught at IPC boundary"
                );
            });
            let ipc_err = IpcError::new(ErrorCode::Unknown);
            let resp_bytes = serialized_command_size(&ipc_err).unwrap_or(0);
            span.record("ms", elapsed_ms);
            span.record("resp_bytes", resp_bytes);
            span.record("ok", false);
            Err(ipc_err)
        }
    }
}

fn sanitize_error(mut err: IpcError) -> IpcError {
    if let Some(detail) = err.detail {
        err.detail = Some(redact_text(&detail));
    }
    err
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        "non-string panic payload"
    }
}
