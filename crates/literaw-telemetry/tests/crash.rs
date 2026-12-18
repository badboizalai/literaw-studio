#![allow(clippy::unwrap_used, clippy::expect_used)] // tests

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use literaw_telemetry::crash::{
    DEFAULT_MONITOR_TIMEOUT, MAX_MINIDUMP_BYTES, MSG_METADATA, MonitorConfig, MonitorHandler,
    MonitorMetadata, MonitorMode, MonitorOutcome, parse_monitor_arg, resolve_crash_dir,
    serve_monitor,
};
use literaw_telemetry::redact::Redactor;
use minidumper::{
    Client, Error as DumperError, LoopAction, MinidumpBinary, ServerHandler, SocketName,
};
use regex::Regex;
use serde_json::Value;

const SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-F06-logging-crash-diagnostics/contracts/crash-report.schema.json"
);

fn sample_metadata() -> MonitorMetadata {
    MonitorMetadata {
        app_version: "0.1.0".into(),
        build: "deadbeef".into(),
        api_version: "1".into(),
        safe_mode: false,
        os: "Windows 11 (C:\\Users\\Hạnh\\secret)".into(),
        cpu: "Test CPU for minhnguyen".into(),
        ram_bucket_gb: 32,
        gpu: Some("RTX on /home/minh/gpu".into()),
        gpu_driver: Some("566.14".into()),
        backend: Some("vulkan".into()),
        locale: "vi-VN".into(),
        exception_code: Some(0xC000_0005),
        faulting_module: Some("C:\\Users\\Hạnh\\AppData\\Local\\LiteRAW\\libraw.dll".into()),
    }
}

fn connect_with_retry(socket: &Path, timeout: Duration) -> Client {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(client) = Client::with_name(SocketName::Path(socket)) {
            return client;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for monitor socket {}",
            socket.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

fn assert_no_pii(text: &str) {
    for pat in [
        r"(?i)\b[a-z]:\\(?:[^<]|<[^h])",
        r"\\\\(?:[^<]|<[^h])",
        r"/(?:home|Users|mnt/[a-z])/(?:[^<~]|<[^h])",
        r"[\w.+-]+@[\w-]+\.[\w.]+",
        r"\b(?:\d{1,3}\.){3}\d{1,3}\b",
        "minhnguyen",
        "Hạnh",
    ] {
        let hits: Vec<&str> = Regex::new(pat)
            .unwrap()
            .find_iter(text)
            .map(|m| m.as_str())
            .collect();
        assert!(hits.is_empty(), "PII pattern {pat} matched {hits:?}");
    }
}

// TC-INT-LOG-001: monitor exits promptly when the parent keep-alive pipe closes.
#[test]
fn tc_int_log_001_monitor_exits_when_pipe_closes() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mon-pipe.sock");
    let crash_dir = dir.path().join("crash");
    let (pipe_reader, pipe_writer) = io::pipe().unwrap();

    let cfg = MonitorConfig {
        socket: socket.clone(),
        crash_dir,
        connect_timeout: Duration::from_secs(5),
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([3; 16], Some("minhnguyen".into())),
    };
    let handle = thread::spawn(move || serve_monitor(cfg, pipe_reader));

    let client = connect_with_retry(&socket, Duration::from_secs(2));
    client.ping().unwrap();
    let meta_bytes = serde_json::to_vec(&sample_metadata()).unwrap();
    client.send_message(MSG_METADATA, &meta_bytes).unwrap();
    client.ping().unwrap();

    // Closing the pipe simulates main exiting (even before client handle drops).
    let started = Instant::now();
    drop(pipe_writer);
    let outcome = handle.join().unwrap().unwrap();
    assert_eq!(outcome, MonitorOutcome::PipeClosed);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "monitor took too long to exit after pipe close: {:?}",
        started.elapsed()
    );
    assert!(!socket.exists(), "socket file must be removed on exit");
}

// TC-INT-LOG-001: monitor exits when the sole connected client disconnects.
#[test]
fn tc_int_log_001_monitor_exits_when_client_disconnects() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mon-disc.sock");
    let crash_dir = dir.path().join("crash");
    let (pipe_reader, _pipe_writer) = io::pipe().unwrap();

    let cfg = MonitorConfig {
        socket: socket.clone(),
        crash_dir,
        connect_timeout: Duration::from_secs(5),
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], None),
    };
    let handle = thread::spawn(move || serve_monitor(cfg, pipe_reader));

    let client = connect_with_retry(&socket, Duration::from_secs(2));
    client.ping().unwrap();

    let started = Instant::now();
    drop(client);
    let outcome = handle.join().unwrap().unwrap();
    assert_eq!(outcome, MonitorOutcome::ClientDisconnected);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "monitor took too long to exit after disconnect: {:?}",
        started.elapsed()
    );
}

// TC-INT-LOG-001: monitor exits cleanly after connect_timeout when no client attaches.
#[test]
fn tc_int_log_001_monitor_exits_on_connect_timeout() {
    assert_eq!(DEFAULT_MONITOR_TIMEOUT, Duration::from_secs(10));

    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mon-timeout.sock");
    let crash_dir = dir.path().join("crash");
    let (pipe_reader, _pipe_writer) = io::pipe().unwrap();

    let cfg = MonitorConfig {
        socket: socket.clone(),
        crash_dir,
        connect_timeout: Duration::from_millis(150),
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], None),
    };
    let started = Instant::now();
    let outcome = serve_monitor(cfg, pipe_reader).unwrap();
    assert_eq!(outcome, MonitorOutcome::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "monitor took too long to time out: {:?}",
        started.elapsed()
    );
    assert!(!socket.exists(), "socket file must be removed on timeout");
}

// TC-INT-LOG-001: handler writes .dmp + schema-valid redacted .dmp.json sidecar.
#[test]
fn tc_int_log_001_handler_writes_schema_valid_redacted_sidecar() {
    let dir = tempfile::tempdir().unwrap();
    let crash_dir = dir.path().join("crash");
    let handler = MonitorHandler::new(
        crash_dir.clone(),
        MonitorMetadata::default(),
        Redactor::new([9; 16], Some("minhnguyen".into())),
    );
    let meta_bytes = serde_json::to_vec(&sample_metadata()).unwrap();
    handler.on_message(MSG_METADATA, meta_bytes);

    let (mut file, path) = handler.create_minidump_file().unwrap();
    let payload = b"MDMP_FAKE_MINIDUMP_PAYLOAD";
    file.write_all(payload).unwrap();
    file.sync_all().unwrap();

    let action = handler.on_minidump_created(Ok(MinidumpBinary {
        file,
        path: path.clone(),
        contents: Some(payload.to_vec()),
    }));
    assert!(action == LoopAction::Exit);

    let mut names: Vec<String> = fs::read_dir(&crash_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 2, "expected .dmp and .dmp.json, got {names:?}");
    let dmp_name = path.file_name().unwrap().to_str().unwrap();
    let id = dmp_name.trim_end_matches(".dmp");
    let sidecar_path = crash_dir.join(format!("{dmp_name}.json"));
    assert!(
        sidecar_path.exists(),
        "missing sidecar {}",
        sidecar_path.display()
    );

    let raw = fs::read_to_string(&sidecar_path).unwrap();
    let report: Value = serde_json::from_str(&raw).unwrap();
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&report)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "schema errors: {errors:?}");

    assert_eq!(report["kind"], "native");
    assert_eq!(report["id"], id);
    assert_eq!(report["native"]["minidump_file"], dmp_name);
    assert_eq!(report["native"]["minidump_bytes"], payload.len() as u64);
    assert_eq!(report["native"]["exception_code"], "0xC0000005");
    assert_eq!(report["native"]["faulting_module"], "libraw.dll");
    assert_no_pii(&raw);
}

// TC-INT-LOG-001: oversized (> 5 MB) or failed minidump is deleted with no sidecar.
#[test]
fn tc_int_log_001_oversized_and_failed_dumps_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let crash_dir = dir.path().join("crash");
    let handler = MonitorHandler::new(
        crash_dir.clone(),
        MonitorMetadata::default(),
        Redactor::new([0; 16], None),
    );

    // Oversized dump (5 MB + 1 byte).
    let (file, path) = handler.create_minidump_file().unwrap();
    file.set_len(MAX_MINIDUMP_BYTES + 1).unwrap();
    let action = handler.on_minidump_created(Ok(MinidumpBinary {
        file,
        path: path.clone(),
        contents: None,
    }));
    assert!(action == LoopAction::Exit);
    assert!(!path.exists(), "oversized .dmp must be removed");
    assert_eq!(fs::read_dir(&crash_dir).unwrap().count(), 0);

    // Failed dump write leaves no empty .dmp behind.
    let (file, path) = handler.create_minidump_file().unwrap();
    drop(file);
    let action = handler.on_minidump_created(Err(DumperError::ProtocolError("boom")));
    assert!(action == LoopAction::Exit);
    assert!(!path.exists(), "failed .dmp must be removed");
    assert_eq!(fs::read_dir(&crash_dir).unwrap().count(), 0);
}

// TC-INT-LOG-001: argv parsing and crash dir resolution.
#[test]
fn tc_int_log_001_argv_and_crash_dir() {
    assert_eq!(
        parse_monitor_arg(std::iter::empty::<&str>()),
        MonitorMode::Normal
    );
    assert_eq!(parse_monitor_arg(["--foo", "bar"]), MonitorMode::Normal);
    assert_eq!(
        parse_monitor_arg(["--crash-monitor", "/tmp/lr.sock"]),
        MonitorMode::Monitor("/tmp/lr.sock".into())
    );
    assert_eq!(
        parse_monitor_arg(["--other", "--crash-monitor", r"C:\Temp\lr.sock"]),
        MonitorMode::Monitor(r"C:\Temp\lr.sock".into())
    );
    assert_eq!(
        parse_monitor_arg(["--crash-monitor"]),
        MonitorMode::MissingSocket
    );

    let custom = Path::new("/data/local");
    assert_eq!(
        resolve_crash_dir(Some(custom)),
        custom.join("LiteRAW").join("crash")
    );
    assert!(resolve_crash_dir(None).ends_with(Path::new("LiteRAW").join("crash")));
}

// TC-INT-LOG-001: Windows CI skeleton for the 4 native crash kinds (client + FFI added in T-F06-07).
#[cfg(windows)]
#[test]
#[ignore = "TC-INT-LOG-001: 4 real native crashes (access_violation, stack_overflow, abort, cpp_throw) are wired in T-F06-07"]
fn tc_int_log_001_windows_four_native_crashes() {
    let _kinds = ["access_violation", "stack_overflow", "abort", "cpp_throw"];
}
