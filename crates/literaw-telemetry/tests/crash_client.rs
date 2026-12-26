//! End-to-end crash-handler client + monitor + fallback tests (SPEC-F06 T-F06-07).
//!
//! Uses `harness = false` so the test binary can re-exec itself both as the `--crash-monitor`
//! child process (mirroring `crates/literaw-app/src/main.rs`) and as a crashing victim process
//! for all four native crash kinds (`access_violation`, `stack_overflow`, `abort`, `cpp_throw`).
#![allow(clippy::unwrap_used, clippy::expect_used)] // tests

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use literaw_telemetry::crash::{
    CrashClientConfig, CrashMode, MAX_MINIDUMP_BYTES, MonitorMetadata, MonitorMode,
    attach_crash_handler_with, parse_monitor_arg, run_crash_monitor,
};
use literaw_telemetry::redact::Redactor;
use regex::Regex;
use serde_json::Value;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

const SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-F06-logging-crash-diagnostics/contracts/crash-report.schema.json"
);

const ENV_VICTIM_KIND: &str = "LITERAW_TEST_CRASH_KIND";
const ENV_CRASH_DIR: &str = "LITERAW_TEST_CRASH_DIR";

fn main() {
    if std::env::args_os().skip(1).any(|a| a == "--exit-now") {
        std::process::exit(17);
    }

    // Monitor child role: identical to `crates/literaw-app/src/main.rs`.
    if let MonitorMode::Monitor(socket) = parse_monitor_arg(std::env::args_os().skip(1)) {
        let crash_dir = std::env::var_os(ENV_CRASH_DIR)
            .map(PathBuf::from)
            .expect("monitor child requires LITERAW_TEST_CRASH_DIR");
        std::process::exit(run_crash_monitor(&socket, &crash_dir));
    }

    // Victim child role: attach crash handler (spawning a monitor), then trigger native crash.
    if let Ok(kind) = std::env::var(ENV_VICTIM_KIND) {
        let crash_dir = std::env::var_os(ENV_CRASH_DIR)
            .map(PathBuf::from)
            .expect("victim child requires LITERAW_TEST_CRASH_DIR");
        run_victim(&kind, &crash_dir);
    }

    // Test runner role. `cargo nextest` needs the libtest protocol: `--list` prints `<name>: test`
    // (nothing for `--ignored`), then each test runs in its own process as `<name> --exact`.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--list") {
        if !has("--ignored") {
            for (name, _) in TESTS {
                println!("{name}: test");
            }
        }
        return;
    }
    let mut ran = 0;
    for (name, test) in TESTS {
        if !has("--exact") || has(name) {
            test();
            println!("test {name} ... ok");
            ran += 1;
        }
    }
    assert!(ran > 0, "no test matches {args:?}");
}

/// LOG-002 runs first: it installs the global tracing subscriber.
const TESTS: [(&str, fn()); 2] = [
    (
        "tc_int_log_002_missing_monitor_falls_back_and_warns",
        tc_int_log_002_missing_monitor_falls_back_and_warns,
    ),
    (
        "tc_int_log_001_four_native_crashes_write_valid_minidumps",
        tc_int_log_001_four_native_crashes_write_valid_minidumps,
    ),
];

fn sample_metadata() -> MonitorMetadata {
    MonitorMetadata {
        app_version: "0.1.0".into(),
        build: "test-build".into(),
        api_version: "1".into(),
        safe_mode: false,
        os: format!("{} (C:\\Users\\Hạnh\\secret)", std::env::consts::OS),
        cpu: "Test CPU for minhnguyen".into(),
        ram_bucket_gb: 32,
        gpu: Some("Test GPU /home/minh/gpu".into()),
        gpu_driver: Some("566.14".into()),
        backend: Some("vulkan".into()),
        locale: "vi-VN".into(),
        exception_code: None,
        faulting_module: None,
    }
}

fn run_victim(kind: &str, crash_dir: &Path) -> ! {
    let exe = std::env::current_exe().expect("current_exe");
    let cfg = CrashClientConfig {
        monitor_exe: exe,
        monitor_args: Vec::new(),
        crash_dir: crash_dir.to_path_buf(),
        socket: None,
        connect_timeout: Duration::from_secs(5),
        metadata: sample_metadata(),
        redactor: Redactor::new([7; 16], Some("minhnguyen".into())),
    };
    let guard = attach_crash_handler_with(cfg).expect("attach crash handler in victim");
    assert_eq!(
        guard.mode(),
        CrashMode::OutOfProcess,
        "victim must attach to out-of-process monitor"
    );

    // Keep guard alive while crashing; process terminates before drop runs.
    match kind {
        "access_violation" => trigger_access_violation(),
        "stack_overflow" => trigger_stack_overflow(),
        "abort" => trigger_abort(),
        "cpp_throw" => literaw_testffi::throw_cpp_exception(),
        other => panic!("unknown crash kind: {other}"),
    }
}

fn trigger_access_violation() -> ! {
    // SAFETY: Non-null, 16-byte aligned address in the unmapped zero page; passes Rust debug
    // precondition checks and reliably raises SIGSEGV / EXCEPTION_ACCESS_VIOLATION.
    unsafe {
        std::ptr::write_volatile(std::ptr::without_provenance_mut::<u8>(0x10), 0x42);
    }
    std::process::abort()
}

#[allow(unconditional_recursion)]
#[inline(never)]
fn recurse_forever(depth: usize) -> usize {
    let mut buf = std::hint::black_box([0u8; 256]);
    buf[0] = u8::try_from(depth & 0xFF).unwrap_or(0);
    let _ = std::hint::black_box(&buf);
    recurse_forever(depth.wrapping_add(1)).wrapping_add(usize::from(buf[0]))
}

fn trigger_stack_overflow() -> ! {
    let _ = std::hint::black_box(recurse_forever(0));
    std::process::abort()
}

#[cfg(target_os = "linux")]
fn configure_unix_stack_limit(cmd: &mut Command, bytes: u64) {
    use std::os::unix::process::CommandExt;

    #[repr(C)]
    struct RLimit {
        cur: u64,
        max: u64,
    }
    const RLIMIT_STACK: i32 = 3;
    unsafe extern "C" {
        fn getrlimit(resource: i32, rlim: *mut RLimit) -> i32;
        fn setrlimit(resource: i32, rlim: *const RLimit) -> i32;
    }

    // SAFETY: The closure runs in the forked child before `exec` and only invokes the
    // async-signal-safe `getrlimit`/`setrlimit` syscalls on stack-allocated structs.
    unsafe {
        cmd.pre_exec(move || {
            let mut lim = RLimit { cur: 0, max: 0 };
            if getrlimit(RLIMIT_STACK, &raw mut lim) == 0 {
                lim.cur = bytes.min(lim.max);
                let _ = setrlimit(RLIMIT_STACK, &raw const lim);
            }
            Ok(())
        });
    }
}

fn trigger_abort() -> ! {
    unsafe extern "C" {
        fn abort() -> !;
    }
    // SAFETY: Deliberate C abort() raising SIGABRT for TC-INT-LOG-001.
    unsafe { abort() }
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

fn wait_for_dump_pair(
    kind: &str,
    crash_dir: &Path,
    timeout: Duration,
    output: &std::process::Output,
) -> (PathBuf, PathBuf) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(entries) = fs::read_dir(crash_dir) {
            let paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
            let dmp = paths
                .iter()
                .find(|p| p.extension() == Some(OsStr::new("dmp")));
            let json = paths.iter().find(|p| {
                p.file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|n| n.ends_with(".dmp.json"))
            });
            if let (Some(dmp), Some(json)) = (dmp, json) {
                return (dmp.clone(), json.clone());
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for .dmp and .dmp.json for `{kind}` in {} (status={:?}, stderr={})",
            crash_dir.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        thread::sleep(Duration::from_millis(25));
    }
}

// TC-INT-LOG-001: all 4 native crash kinds produce a valid <= 5 MB MDMP minidump + schema-valid
// redacted .dmp.json sidecar via the out-of-process monitor.
fn tc_int_log_001_four_native_crashes_write_valid_minidumps() {
    let exe = std::env::current_exe().expect("current_exe");
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();

    for kind in ["access_violation", "stack_overflow", "abort", "cpp_throw"] {
        let dir = tempfile::tempdir().unwrap();
        let crash_dir = dir.path().join("crash");
        fs::create_dir_all(&crash_dir).unwrap();

        let mut cmd = Command::new(&exe);
        cmd.env(ENV_VICTIM_KIND, kind)
            .env(ENV_CRASH_DIR, &crash_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // On Linux the default main-thread stack limit is 8 MiB, which would make a full
        // stack-overflow minidump exceed MAX_MINIDUMP_BYTES (5 MiB). Cap the victim's stack
        // limit to 512 KiB (comparable to Windows' 1 MiB default) so the dump fits under 5 MiB.
        #[cfg(target_os = "linux")]
        if kind == "stack_overflow" {
            configure_unix_stack_limit(&mut cmd, 512 * 1024);
        }
        let output = cmd.output().expect("spawn victim");

        assert!(
            !output.status.success(),
            "victim for `{kind}` unexpectedly exited cleanly: {:?}",
            output.status
        );

        let (dmp_path, sidecar_path) =
            wait_for_dump_pair(kind, &crash_dir, Duration::from_secs(5), &output);
        let dmp_bytes = fs::read(&dmp_path).unwrap();
        assert!(
            dmp_bytes.len() >= 4,
            "`{kind}` minidump too small: {} bytes",
            dmp_bytes.len()
        );
        assert_eq!(
            &dmp_bytes[..4],
            b"MDMP",
            "`{kind}` minidump missing MDMP header"
        );
        assert!(
            (dmp_bytes.len() as u64) <= MAX_MINIDUMP_BYTES,
            "`{kind}` minidump exceeds 5 MB: {} bytes",
            dmp_bytes.len()
        );

        let raw_json = fs::read_to_string(&sidecar_path).unwrap();
        let report: Value = serde_json::from_str(&raw_json).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&report)
            .map(|e| e.to_string())
            .collect();
        assert!(
            errors.is_empty(),
            "`{kind}` sidecar schema errors: {errors:?}\n{raw_json}"
        );
        let dmp_name = dmp_path.file_name().unwrap().to_str().unwrap();
        assert_eq!(report["kind"], "native");
        assert_eq!(report["native"]["minidump_file"], dmp_name);
        assert_eq!(report["native"]["minidump_bytes"], dmp_bytes.len() as u64);
        assert_no_pii(&raw_json);
    }
}

#[derive(Clone, Default)]
struct WarnCapture(Arc<Mutex<Vec<String>>>);

struct DebugFieldVisitor<'a>(&'a mut String);

impl tracing::field::Visit for DebugFieldVisitor<'_> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        let _ = write!(self.0, "{}={value:?}", field.name());
    }
}

impl<S: Subscriber> Layer<S> for WarnCapture {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        if *event.metadata().level() <= Level::WARN {
            let mut msg = String::new();
            event.record(&mut DebugFieldVisitor(&mut msg));
            self.0.lock().unwrap().push(msg);
        }
    }
}

// TC-INT-LOG-002: when monitor cannot start or exits immediately, app keeps running, logs WARN,
// and enters best-effort in-process fallback mode (REQ-F06-09).
fn tc_int_log_002_missing_monitor_falls_back_and_warns() {
    let capture = WarnCapture::default();
    let subscriber = Registry::default().with(capture.clone());
    tracing::subscriber::set_global_default(subscriber).expect("set global tracing subscriber");

    // Case 1: monitor executable does not exist.
    let dir = tempfile::tempdir().unwrap();
    let missing_exe = dir.path().join("does-not-exist-monitor.exe");
    let guard = attach_crash_handler_with(CrashClientConfig {
        monitor_exe: missing_exe,
        monitor_args: Vec::new(),
        crash_dir: dir.path().join("crash"),
        socket: None,
        connect_timeout: Duration::from_millis(200),
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], None),
    })
    .expect("missing monitor must fall back instead of failing app startup");

    assert_eq!(guard.mode(), CrashMode::InProcessFallback);
    assert!(
        !capture.0.lock().unwrap().is_empty(),
        "expected a WARN tracing event when monitor cannot be spawned"
    );
    drop(guard);

    // Case 2: monitor binary spawns but exits immediately without binding the socket.
    capture.0.lock().unwrap().clear();
    let exe = std::env::current_exe().expect("current_exe");
    let dir2 = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let guard2 = attach_crash_handler_with(CrashClientConfig {
        monitor_exe: exe,
        monitor_args: vec!["--exit-now".into()],
        crash_dir: dir2.path().join("crash"),
        socket: None,
        connect_timeout: Duration::from_secs(5),
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], None),
    })
    .expect("early-exiting monitor must fall back instead of failing app startup");

    assert_eq!(guard2.mode(), CrashMode::InProcessFallback);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "fallback should detect early child exit promptly, took {:?}",
        started.elapsed()
    );
    assert!(
        !capture.0.lock().unwrap().is_empty(),
        "expected a WARN tracing event when monitor exits before connecting"
    );
    drop(guard2);
}
