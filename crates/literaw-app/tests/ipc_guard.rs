//! Tests for `ipc_guard`: panic catching, PII redaction, tracing spans, payload size limits,
//! and overhead budget (SPEC-F04, T-F04-03; REQ-F04-04, -08, -09, -19; CHG-010).
//! Covers TC-UNIT-IPC-002, TC-UNIT-IPC-007, and TC-PERF-IPC-002.

use literaw_app::ipc::commands::app_ping;
use literaw_app::ipc::error::{ErrorCode, IpcError, Severity};
use literaw_app::ipc::guard::{
    MAX_COMMAND_PAYLOAD, check_command_size, init_redactor, ipc_guard, ipc_guard_with_request,
    serialized_command_size,
};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobId, JobKind, JobRegistry};
use literaw_core::error::CoreError;
use literaw_telemetry::redact::Redactor;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::instrument::WithSubscriber;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

#[derive(Debug, Clone, Default)]
struct RecordedSpan {
    name: String,
    level: Option<Level>,
    strings: BTreeMap<String, String>,
    u64s: BTreeMap<String, u64>,
    f64s: BTreeMap<String, f64>,
    bools: BTreeMap<String, bool>,
}

#[derive(Debug, Clone)]
struct RecordedEvent {
    level: Level,
    fields: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
struct Captured {
    spans: BTreeMap<u64, RecordedSpan>,
    events: Vec<RecordedEvent>,
}

#[derive(Clone, Default)]
struct CaptureLayer(Arc<Mutex<Captured>>);

impl CaptureLayer {
    fn spans(&self) -> Vec<RecordedSpan> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .spans
            .values()
            .cloned()
            .collect()
    }

    fn events(&self) -> Vec<RecordedEvent> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .events
            .clone()
    }
}

struct SpanVisitor<'a>(&'a mut RecordedSpan);

impl Visit for SpanVisitor<'_> {
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.f64s.insert(field.name().to_owned(), value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.u64s.insert(field.name().to_owned(), value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.bools.insert(field.name().to_owned(), value);
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.0
            .strings
            .insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0
            .strings
            .insert(field.name().to_owned(), format!("{value:?}"));
    }
}

struct EventVisitor(BTreeMap<String, String>);

impl Visit for EventVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

impl<S: Subscriber> Layer<S> for CaptureLayer {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let mut span = RecordedSpan {
            name: attrs.metadata().name().to_owned(),
            level: Some(*attrs.metadata().level()),
            ..RecordedSpan::default()
        };
        attrs.record(&mut SpanVisitor(&mut span));
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .spans
            .insert(id.into_u64(), span);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, _ctx: Context<'_, S>) {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(span) = guard.spans.get_mut(&id.into_u64()) {
            values.record(&mut SpanVisitor(span));
        }
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut visitor = EventVisitor(BTreeMap::new());
        event.record(&mut visitor);
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .events
            .push(RecordedEvent {
                level: *event.metadata().level(),
                fields: visitor.0,
            });
    }
}

/// Test-only debug command mirroring AC-F04-03 (`dev_debug_panic`).
async fn dev_debug_panic(message: String) -> Result<(), IpcError> {
    ipc_guard::<(), CoreError, _, _>("dev_debug_panic", || async move {
        tokio::task::yield_now().await;
        panic!("{message}");
    })
    .await
}

// TC-UNIT-IPC-002 (AC-F04-03): async panic is caught, returns E_UNKNOWN (severity error),
// app keeps responding to app_ping within 50 ms, and the logged panic message is redacted.
#[tokio::test]
async fn async_panic_returns_unknown_redacts_pii_and_app_continues() {
    let capture = CaptureLayer::default();
    let subscriber = Registry::default().with(capture.clone());

    let err = dev_debug_panic(
        r"crash decoding C:\Users\Hanh\Pictures\secret.ARW and /home/alice/client/img.CR3 for alice@example.com from 192.168.1.42"
            .to_owned(),
    )
    .with_subscriber(subscriber)
    .await
    .expect_err("panic must map to Err(IpcError)");

    assert_eq!(err.code, ErrorCode::Unknown);
    assert_eq!(err.message_key, "common.error.unknown");
    assert_eq!(err.severity, Severity::Error);
    assert!(!err.recoverable);
    // Panic payloads must not leak out over IPC.
    assert!(err.detail.is_none());

    // App stays responsive immediately after the caught panic (AC-F04-03: <= 50 ms).
    let t0 = Instant::now();
    assert_eq!(app_ping().expect("app_ping after panic"), "pong");
    assert!(
        t0.elapsed() <= Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 50 }),
        "app_ping took {:?}",
        t0.elapsed()
    );

    // Exactly one error log record mentioning panic, with path/email/IP redacted via F06.
    let panic_events: Vec<RecordedEvent> = capture
        .events()
        .into_iter()
        .filter(|e| e.level == Level::ERROR)
        .collect();
    assert_eq!(panic_events.len(), 1, "expected 1 panic error event");
    let ev = &panic_events[0];
    let msg = ev.fields.get("message").map_or("", String::as_str);
    assert!(
        msg.to_ascii_lowercase().contains("panic"),
        "expected panic log message, got {msg:?}"
    );
    let detail = ev.fields.get("detail").map_or("", String::as_str);
    for secret in [
        "Hanh",
        "Pictures",
        "secret",
        r"C:\Users",
        "/home/alice",
        "alice",
        "client",
        "alice@example.com",
        "192.168.1.42",
    ] {
        assert!(
            !detail.contains(secret),
            "panic log leaked {secret:?} in {detail:?}"
        );
    }
    assert!(detail.contains("<h:"), "expected hashed path in {detail:?}");
    assert!(detail.contains(".ARW"), "expected .ARW ext in {detail:?}");
    assert!(detail.contains(".CR3"), "expected .CR3 ext in {detail:?}");
    assert!(
        detail.contains("<redacted:email>"),
        "expected redacted email in {detail:?}"
    );
    assert!(
        detail.contains("<redacted:ip>"),
        "expected redacted ip in {detail:?}"
    );
}

// TC-UNIT-IPC-002: synchronous panic inside the closure and non-string panic payloads are caught.
#[tokio::test]
async fn sync_panic_and_non_string_payload_are_caught() {
    let capture = CaptureLayer::default();
    let subscriber = tracing::Dispatch::new(Registry::default().with(capture.clone()));

    let sync_err = ipc_guard(
        "sync_panic_cmd",
        || -> std::future::Ready<Result<(), CoreError>> {
            panic!("sync boom before future");
        },
    )
    .with_subscriber(subscriber.clone())
    .await
    .expect_err("sync panic caught");
    assert_eq!(sync_err.code, ErrorCode::Unknown);

    let non_str_err = ipc_guard::<(), CoreError, _, _>("non_string_panic_cmd", || async {
        std::panic::panic_any(42_u32);
    })
    .with_subscriber(subscriber)
    .await
    .expect_err("non-string panic caught");
    assert_eq!(non_str_err.code, ErrorCode::Unknown);

    let events = capture.events();
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[1].fields.get("detail").map(String::as_str),
        Some("non-string panic payload")
    );
}

// TC-UNIT-IPC-002: configured process redactor also scrubs the system username in panic/error text.
#[tokio::test]
async fn configured_redactor_scrubs_username_in_panic_and_error_detail() {
    let _ = init_redactor(Redactor::new([7; 16], Some("StudioOwner42".to_owned())));

    let capture = CaptureLayer::default();
    let subscriber = Registry::default().with(capture.clone());

    let _ = dev_debug_panic("owner StudioOwner42 hit unexpected state".to_owned())
        .with_subscriber(subscriber)
        .await
        .expect_err("panic caught");

    let events = capture.events();
    let detail = events
        .first()
        .and_then(|e| e.fields.get("detail"))
        .map_or("", String::as_str);
    assert!(
        !detail.contains("StudioOwner42"),
        "username leaked: {detail:?}"
    );
    assert!(
        detail.contains("<redacted:user>"),
        "expected <redacted:user> in {detail:?}"
    );

    let err = ipc_guard("user_err_cmd", || async {
        Err::<(), CoreError>(CoreError::Other("failed for StudioOwner42".to_owned()))
    })
    .await
    .expect_err("Other error");
    let err_detail = err.detail.as_deref().expect("detail present");
    assert!(!err_detail.contains("StudioOwner42"));
    assert!(err_detail.contains("<redacted:user>"));
}

// T-F04-03 (CHG-010): CoreError::Other and CoreError::Schema details are routed through
// literaw-telemetry redact_text before leaving the process.
#[tokio::test]
async fn core_error_other_and_schema_details_are_redacted() {
    let other_err = ipc_guard("other_err_cmd", || async {
        Err::<(), CoreError>(CoreError::Other(
            r"failed reading C:\Users\Minh\Studio\bride.ARW for bob@example.com via 10.0.0.9"
                .to_owned(),
        ))
    })
    .await
    .expect_err("Other error");
    assert_eq!(other_err.code, ErrorCode::Unknown);
    let other_detail = other_err.detail.as_deref().expect("Other detail present");
    for leaked in [
        "Minh",
        "Studio",
        "bride",
        r"C:\Users",
        "bob@example.com",
        "10.0.0.9",
    ] {
        assert!(
            !other_detail.contains(leaked),
            "Other detail leaked {leaked:?}: {other_detail:?}"
        );
    }
    assert!(other_detail.contains("<h:"));
    assert!(other_detail.contains(".ARW"));
    assert!(other_detail.contains("<redacted:email>"));
    assert!(other_detail.contains("<redacted:ip>"));

    let schema_err = ipc_guard("schema_err_cmd", || async {
        Err::<(), CoreError>(CoreError::Schema(
            "bad sidecar /home/lan/shoot/shot.RAF.literaw.json from fe80::1".to_owned(),
        ))
    })
    .await
    .expect_err("Schema error");
    assert_eq!(schema_err.code, ErrorCode::InvalidArg);
    let schema_detail = schema_err.detail.as_deref().expect("Schema detail present");
    for leaked in ["lan", "shoot", "shot", "/home/", "fe80::1"] {
        assert!(
            !schema_detail.contains(leaked),
            "Schema detail leaked {leaked:?}: {schema_detail:?}"
        );
    }
    assert!(schema_detail.contains("<h:"));
    assert!(schema_detail.contains(".literaw.json"));
    assert!(schema_detail.contains("<redacted:ip>"));

    // Variants without detail stay detail=None.
    let cancelled = ipc_guard("cancelled_cmd", || async {
        Err::<(), CoreError>(CoreError::Cancelled)
    })
    .await
    .expect_err("Cancelled error");
    assert_eq!(cancelled.code, ErrorCode::Cancelled);
    assert!(cancelled.detail.is_none());
}

#[derive(Serialize)]
struct SampleReq {
    session_id: String,
    exposure: f32,
}

#[derive(Debug, PartialEq, Serialize)]
struct SampleResp {
    params_version: u32,
}

// TC-UNIT-IPC-007 (REQ-F04-19, AC-F04-15): ipc_guard records debug span `ipc.command`
// with `name`, `ms`, `req_bytes`, `resp_bytes`, and `ok`.
#[tokio::test]
async fn ipc_command_span_records_name_ms_bytes_and_ok() {
    let capture = CaptureLayer::default();
    let subscriber = tracing::Dispatch::new(Registry::default().with(capture.clone()));

    let req = SampleReq {
        session_id: "sess_01".to_owned(),
        exposure: 0.75,
    };
    let expected_req_bytes =
        u64::try_from(serialized_command_size(&req).expect("req size")).expect("usize fits u64");

    let resp = ipc_guard_with_request("dev_set_params", &req, || async {
        Ok::<_, CoreError>(SampleResp { params_version: 42 })
    })
    .with_subscriber(subscriber.clone())
    .await
    .expect("ok response");
    assert_eq!(resp, SampleResp { params_version: 42 });

    let expected_resp_bytes =
        u64::try_from(serialized_command_size(&resp).expect("resp size")).expect("usize fits u64");

    let err_res = ipc_guard("failing_cmd", || async {
        Err::<(), CoreError>(CoreError::GpuDeviceLost)
    })
    .with_subscriber(subscriber)
    .await;
    assert!(err_res.is_err());

    let spans = capture.spans();
    let ok_span = spans
        .iter()
        .find(|s| s.strings.get("name").map(String::as_str) == Some("dev_set_params"))
        .expect("dev_set_params span recorded");
    assert_eq!(ok_span.name, "ipc.command");
    assert_eq!(ok_span.level, Some(Level::DEBUG));
    assert_eq!(ok_span.u64s.get("req_bytes"), Some(&expected_req_bytes));
    assert_eq!(ok_span.u64s.get("resp_bytes"), Some(&expected_resp_bytes));
    assert_eq!(ok_span.bools.get("ok"), Some(&true));
    let ms = *ok_span.f64s.get("ms").expect("ms field recorded");
    assert!(ms >= 0.0 && ms.is_finite(), "invalid ms={ms}");

    let err_span = spans
        .iter()
        .find(|s| s.strings.get("name").map(String::as_str) == Some("failing_cmd"))
        .expect("failing_cmd span recorded");
    assert_eq!(err_span.name, "ipc.command");
    assert_eq!(err_span.bools.get("ok"), Some(&false));
    assert!(err_span.u64s.get("resp_bytes").copied().unwrap_or(0) > 0);
    assert!(err_span.f64s.get("ms").is_some_and(|v| *v >= 0.0));
}

// REQ-F04-08 / REQ-F04-09: oversized command response trips debug_assert! in debug builds.
#[cfg(debug_assertions)]
#[tokio::test]
#[should_panic(expected = "exceeding")]
async fn oversized_command_response_panics_in_debug() {
    let huge = "x".repeat(MAX_COMMAND_PAYLOAD + 1);
    let _ = ipc_guard("huge_resp", || async move { Ok::<_, CoreError>(huge) }).await;
}

// REQ-F04-08 / REQ-F04-09: oversized command request trips debug_assert! in debug builds.
#[cfg(debug_assertions)]
#[tokio::test]
#[should_panic(expected = "exceeding")]
async fn oversized_command_request_panics_in_debug() {
    let huge = "x".repeat(MAX_COMMAND_PAYLOAD + 1);
    let _ = ipc_guard_with_request("huge_req", &huge, || async { Ok::<_, CoreError>(()) }).await;
}

// REQ-F04-08 / REQ-F04-09: oversized payload warns in release without truncating data.
#[cfg(not(debug_assertions))]
#[tokio::test]
async fn oversized_command_warns_without_truncating_in_release() {
    let capture = CaptureLayer::default();
    let subscriber = Registry::default().with(capture.clone());

    let huge = "x".repeat(MAX_COMMAND_PAYLOAD + 128);
    let got = ipc_guard("huge_resp", || async move { Ok::<_, CoreError>(huge) })
        .with_subscriber(subscriber)
        .await
        .expect("release does not fail on oversized payload");
    assert_eq!(got.len(), MAX_COMMAND_PAYLOAD + 128);
    assert!(
        capture.events().iter().any(|e| {
            e.level == Level::WARN
                && e.fields.get("command").map(String::as_str) == Some("huge_resp")
        }),
        "expected warn log with command name"
    );
}

#[test]
fn payload_at_exact_64kb_boundary_is_allowed() {
    // JSON string adds 2 quote bytes around the content.
    let exact = "a".repeat(MAX_COMMAND_PAYLOAD - 2);
    let size = check_command_size("boundary_cmd", &exact).expect("serialize");
    assert_eq!(size, MAX_COMMAND_PAYLOAD);
}

struct NoopSink;

impl JobEventSink for NoopSink {
    fn emit(&self, _event: JobEvent) {}
}

// T-F04-03 / T-F04-06: `ipc_guard_with_request` handles `Result<_, IpcError>` (used by job_cancel)
// and produces a `Send` future as required by `#[tauri::command]`.
#[tokio::test]
async fn ipc_guard_supports_ipc_error_and_is_send() {
    fn assert_send<F: Future + Send>(f: F) -> F {
        f
    }

    let registry = JobRegistry::with_sink(Arc::new(NoopSink));
    let handle = registry.start(JobKind::Scan);
    let id = handle.id().clone();

    assert_send(ipc_guard_with_request("job_cancel", &id, || async {
        registry.cancel(&id)
    }))
    .await
    .expect("cancel active job");
    assert!(handle.token().is_cancelled());
    handle.cancelled();

    let missing = JobId("j_missing".to_owned());
    let err = assert_send(ipc_guard_with_request("job_cancel", &missing, || async {
        registry.cancel(&missing)
    }))
    .await
    .expect_err("unknown job");
    assert_eq!(err.code, ErrorCode::NotFound);
}

// TC-PERF-IPC-002: ipc_guard overhead (excluding handler) <= 20 us/call in release builds.
#[tokio::test]
async fn ipc_guard_overhead_within_budget() {
    for _ in 0..100 {
        let _ = ipc_guard("noop", || async { Ok::<_, CoreError>(()) }).await;
    }

    let iters = 5_000_u32;
    let start = Instant::now();
    for _ in 0..iters {
        let res = ipc_guard("noop", || async { Ok::<_, CoreError>(()) }).await;
        assert!(res.is_ok());
    }
    let avg_us = start.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iters);
    let budget_us = if cfg!(debug_assertions) { 200.0 } else { 20.0 };
    assert!(
        avg_us <= budget_us,
        "ipc_guard overhead {avg_us:.2} us/call exceeded {budget_us:.1} us budget"
    );
}
