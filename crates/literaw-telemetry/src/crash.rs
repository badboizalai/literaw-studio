//! Out-of-process crash monitor server + client crash-handler (SPEC-F06 T-F06-06, T-F06-07;
//! REQ-F06-08, REQ-F06-09).
//!
//! Server mode runs when the host binary is started with `--crash-monitor <socket>`, before
//! logging or Tauri initialize. It accepts a `minidumper` client, writes `<id>.dmp` plus a
//! redacted `<id>.dmp.json` sidecar matching `contracts/crash-report.schema.json`, and exits when
//! the parent's stdin pipe closes, the client disconnects, a dump completes, or no client connects
//! within 10 s.
//!
//! Client mode (`attach_crash_handler` / `attach_crash_handler_with`) spawns the monitor child
//! with a keep-alive stdin pipe, connects `minidumper::Client`, sends initial redacted metadata,
//! and installs `crash_handler::CrashHandler`. If the monitor fails to start or connect, it logs
//! a `warn` and falls back to best-effort in-process handling so the app keeps running.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crash_handler::{CrashEventResult, CrashHandler};
use crossbeam_channel::{RecvTimeoutError, Sender};
use minidumper::{Client, LoopAction, MinidumpBinary, Server, ServerHandler, SocketName};
use serde::{Deserialize, Serialize};

use crate::redact::Redactor;

/// Default maximum time to wait for a client to attach before exiting (REQ-F06-08 / T-F06-06).
pub const DEFAULT_MONITOR_TIMEOUT: Duration = Duration::from_secs(10);

/// Default maximum time the client waits for the spawned monitor socket to come up.
pub const DEFAULT_CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Maximum allowed minidump size in bytes (5 MiB; REQ-F06-08 & `crash-report.schema.json`).
pub const MAX_MINIDUMP_BYTES: u64 = 5 * 1024 * 1024;

/// `minidumper` user-message kind carrying JSON-encoded [`MonitorMetadata`].
pub const MSG_METADATA: u32 = 1;

const MONITOR_FLAG: &str = "--crash-monitor";
const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const CLIENT_CONNECT_POLL: Duration = Duration::from_millis(10);
const GUARD_EXIT_WAIT: Duration = Duration::from_secs(2);
const ID_ALPHABET: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

#[derive(Debug, thiserror::Error)]
pub enum CrashMonitorError {
    #[error("minidumper server: {0}")]
    Server(#[from] minidumper::Error),
    #[error("crash monitor io: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum CrashClientError {
    #[error("crash handler attach: {0}")]
    HandlerAttach(#[from] crash_handler::Error),
    #[error("crash client io: {0}")]
    Io(#[from] io::Error),
}

/// Active crash-handling mode inside a [`CrashGuard`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashMode {
    /// Out-of-process `minidumper` monitor is running and attached (REQ-F06-08).
    OutOfProcess,
    /// Monitor was unavailable; best-effort in-process handler is active (REQ-F06-09).
    InProcessFallback,
}

/// Configuration for [`attach_crash_handler_with`].
pub struct CrashClientConfig {
    pub monitor_exe: PathBuf,
    pub monitor_args: Vec<OsString>,
    pub crash_dir: PathBuf,
    pub socket: Option<PathBuf>,
    pub connect_timeout: Duration,
    pub metadata: MonitorMetadata,
    pub redactor: Redactor,
}

struct MonitorProcess {
    stdin: Option<ChildStdin>,
    child: Child,
}

impl Drop for MonitorProcess {
    fn drop(&mut self) {
        // Close the keep-alive pipe first so the monitor exits cleanly.
        drop(self.stdin.take());
        let deadline = Instant::now() + GUARD_EXIT_WAIT;
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) => thread::sleep(CLIENT_CONNECT_POLL),
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Keeps the installed [`CrashHandler`] and optional monitor child process alive.
///
/// Detaches the crash handler and shuts down the monitor process cleanly on drop.
pub struct CrashGuard {
    // Field order matters: detach CrashHandler before closing the monitor keep-alive pipe.
    handler: Option<CrashHandler>,
    _monitor: Option<MonitorProcess>,
    mode: CrashMode,
}

impl CrashGuard {
    /// Returns whether out-of-process monitoring or in-process fallback is active.
    #[must_use]
    pub fn mode(&self) -> CrashMode {
        self.mode
    }
}

impl Drop for CrashGuard {
    fn drop(&mut self) {
        // Explicitly detach before `_monitor` drops.
        let _ = self.handler.take();
    }
}

/// Result of inspecting process argv for `--crash-monitor <socket>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorMode {
    Normal,
    Monitor(String),
    MissingSocket,
}

/// Why [`serve_monitor`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorOutcome {
    DumpWritten,
    DumpFailed,
    ClientDisconnected,
    PipeClosed,
    TimedOut,
}

/// Non-identifying context attached to `<id>.dmp.json`. Sent over IPC via [`MSG_METADATA`] before
/// a crash, or supplied directly in [`MonitorConfig`]. Every text field is redacted before writing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorMetadata {
    pub app_version: String,
    pub build: String,
    pub api_version: String,
    pub safe_mode: bool,
    pub os: String,
    pub cpu: String,
    pub ram_bucket_gb: u32,
    pub gpu: Option<String>,
    pub gpu_driver: Option<String>,
    pub backend: Option<String>,
    pub locale: String,
    pub exception_code: Option<u32>,
    pub faulting_module: Option<String>,
}

impl Default for MonitorMetadata {
    fn default() -> Self {
        Self {
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            build: "unknown".to_owned(),
            api_version: "1".to_owned(),
            safe_mode: false,
            os: std::env::consts::OS.to_owned(),
            cpu: std::env::consts::ARCH.to_owned(),
            ram_bucket_gb: 0,
            gpu: None,
            gpu_driver: None,
            backend: None,
            locale: String::new(),
            exception_code: None,
            faulting_module: None,
        }
    }
}

/// Configuration for [`serve_monitor`].
pub struct MonitorConfig {
    pub socket: PathBuf,
    pub crash_dir: PathBuf,
    pub connect_timeout: Duration,
    pub metadata: MonitorMetadata,
    pub redactor: Redactor,
}

/// Parse argv (after argv\[0\]) for `--crash-monitor <socket>`.
#[must_use]
pub fn parse_monitor_arg<I, S>(args: I) -> MonitorMode
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if arg.as_ref() == OsStr::new(MONITOR_FLAG) {
            return match iter
                .next()
                .and_then(|s| s.as_ref().to_str().map(str::to_owned))
            {
                Some(socket) if !socket.is_empty() => MonitorMode::Monitor(socket),
                _ => MonitorMode::MissingSocket,
            };
        }
    }
    MonitorMode::Normal
}

const CRASH_DIR_ENV: &str = "LITERAW_CRASH_MONITOR_DIR";

/// Reads the report directory passed by the parent to its crash-monitor child.
#[must_use]
pub fn inherited_crash_dir() -> Option<PathBuf> {
    std::env::var_os(CRASH_DIR_ENV)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Default crash report directory: `%LOCALAPPDATA%\LiteRAW\crash`.
#[must_use]
pub fn resolve_crash_dir(local_app_data: Option<&Path>) -> PathBuf {
    // shortcut: matches init::resolve_logs_dir fallback when LOCALAPPDATA is unset on non-Windows.
    local_app_data.map_or_else(
        || std::env::temp_dir().join("LiteRAW").join("crash"),
        |base| base.join("LiteRAW").join("crash"),
    )
}

/// Spawn the crash monitor (`<current_exe> --crash-monitor <socket>`) and attach `crash-handler`
/// (REQ-F06-08). If the monitor cannot start or connect, logs a `warn` and falls back to
/// best-effort in-process handling (REQ-F06-09).
///
/// # Errors
/// Fails only if `current_exe` cannot be resolved or `crash_handler::CrashHandler::attach` itself
/// returns an error (e.g. a crash handler is already attached in this process).
pub fn attach_crash_handler(crash_dir: &Path) -> Result<CrashGuard, CrashClientError> {
    let monitor_exe = std::env::current_exe()?;
    attach_crash_handler_with(CrashClientConfig {
        monitor_exe,
        monitor_args: Vec::new(),
        crash_dir: crash_dir.to_path_buf(),
        socket: None,
        connect_timeout: DEFAULT_CLIENT_CONNECT_TIMEOUT,
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], current_username()),
    })
}

/// Configurable version of [`attach_crash_handler`] used by tests and custom startup wiring.
///
/// # Errors
/// Fails only if `crash_handler::CrashHandler::attach` returns an error. Monitor launch/connection
/// failures never fail startup: they log `warn` and switch to [`CrashMode::InProcessFallback`].
pub fn attach_crash_handler_with(cfg: CrashClientConfig) -> Result<CrashGuard, CrashClientError> {
    reserve_stack_guarantee();

    match spawn_and_connect_monitor(&cfg) {
        Ok((client, monitor)) => {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            let monitor_pid = monitor.child.id();

            let client = Arc::new(client);
            // SAFETY: `on_crash` executes in a compromised crash context (signal/SEH handler). It
            // only writes a fixed-size dump request over the pre-connected `minidumper::Client`
            // socket and awaits the monitor's ack without allocating heap memory.
            let event = unsafe {
                crash_handler::make_crash_event(move |ctx| {
                    CrashEventResult::Handled(client.request_dump(ctx).is_ok())
                })
            };
            let handler = CrashHandler::attach(event)?;
            #[cfg(any(target_os = "linux", target_os = "android"))]
            handler.set_ptracer(Some(monitor_pid));

            Ok(CrashGuard {
                handler: Some(handler),
                _monitor: Some(monitor),
                mode: CrashMode::OutOfProcess,
            })
        }
        Err(reason) => {
            tracing::warn!(
                reason = %reason,
                "crash monitor unavailable; using best-effort in-process fallback"
            );
            let crash_dir = cfg.crash_dir;
            let metadata = cfg.metadata;
            let redactor = cfg.redactor;
            // SAFETY: Best-effort in-process fallback when the out-of-process monitor could not
            // start (REQ-F06-09). On Windows it invokes `MiniDumpWriteDump` directly for the
            // current process; on other platforms it performs no unsafe heap/ptrace operations.
            let event = unsafe {
                crash_handler::make_crash_event(move |ctx| {
                    CrashEventResult::Handled(write_in_process_fallback(
                        &crash_dir, &metadata, &redactor, ctx,
                    ))
                })
            };
            let handler = CrashHandler::attach(event)?;
            Ok(CrashGuard {
                handler: Some(handler),
                _monitor: None,
                mode: CrashMode::InProcessFallback,
            })
        }
    }
}

fn spawn_and_connect_monitor(cfg: &CrashClientConfig) -> Result<(Client, MonitorProcess), String> {
    let socket = cfg.socket.clone().unwrap_or_else(default_socket_path);
    if let Some(parent) = socket.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return Err(format!("create socket dir: {err}"));
    }

    let mut cmd = Command::new(&cfg.monitor_exe);
    cmd.env(CRASH_DIR_ENV, &cfg.crash_dir)
        .args(&cfg.monitor_args)
        .arg(MONITOR_FLAG)
        .arg(&socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("spawn monitor process: {err}"))?;
    let stdin = child.stdin.take();
    let mut monitor = MonitorProcess { stdin, child };

    let deadline = Instant::now() + cfg.connect_timeout;
    let client = loop {
        match Client::with_name(SocketName::Path(&socket)) {
            Ok(client) => break client,
            Err(err) => {
                if let Ok(Some(status)) = monitor.child.try_wait() {
                    return Err(format!("monitor exited early with {status}"));
                }
                if Instant::now() >= deadline {
                    return Err(format!("connect to monitor socket timed out: {err}"));
                }
                thread::sleep(CLIENT_CONNECT_POLL);
            }
        }
    };

    let redacted_meta = redact_metadata(&cfg.metadata, &cfg.redactor);
    if let Ok(meta_bytes) = serde_json::to_vec(&redacted_meta) {
        let _ = client.send_message(MSG_METADATA, &meta_bytes);
    }
    client
        .ping()
        .map_err(|err| format!("monitor handshake ping failed: {err}"))?;

    Ok((client, monitor))
}

fn default_socket_path() -> PathBuf {
    static SOCKET_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SOCKET_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("literaw-cm-{}-{seq}.sock", std::process::id()))
}

fn current_username() -> Option<String> {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .filter(|s| !s.is_empty())
}

fn redact_metadata(meta: &MonitorMetadata, r: &Redactor) -> MonitorMetadata {
    let opt = |v: &Option<String>| v.as_deref().map(|x| r.redact_text(x));
    MonitorMetadata {
        app_version: r.redact_text(&meta.app_version),
        build: r.redact_text(&meta.build),
        api_version: r.redact_text(&meta.api_version),
        safe_mode: meta.safe_mode,
        os: r.redact_text(&meta.os),
        cpu: r.redact_text(&meta.cpu),
        ram_bucket_gb: meta.ram_bucket_gb,
        gpu: opt(&meta.gpu),
        gpu_driver: meta.gpu_driver.clone(),
        backend: opt(&meta.backend),
        locale: r.redact_text(&meta.locale),
        exception_code: meta.exception_code,
        faulting_module: meta
            .faulting_module
            .as_deref()
            .and_then(|m| module_basename(m, r)),
    }
}

/// Reserves extra stack space on the calling thread so a `stack_overflow` crash handler has enough
/// stack to complete minidump IPC without double-faulting.
///
/// - Windows: calls `SetThreadStackGuarantee(32 KiB)`.
/// - Linux/Android: ensures the thread's `sigaltstack` is at least 64 KiB (debug builds can exceed
///   the 16 KiB default installed by `crash-handler`'s `pthread_create` interposer).
pub fn reserve_thread_stack_guarantee() {
    reserve_stack_guarantee();
}

#[cfg(windows)]
fn reserve_stack_guarantee() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadStackGuarantee(stack_size_in_bytes: *mut u32) -> i32;
    }
    let mut bytes: u32 = 32 * 1024;
    // SAFETY: `bytes` is a valid aligned `u32` stack variable passed by pointer as required by
    // Win32 `SetThreadStackGuarantee`, reserving stack space so `STATUS_STACK_OVERFLOW` handlers
    // can complete the minidump IPC request without double-faulting.
    unsafe {
        let _ = SetThreadStackGuarantee(&raw mut bytes);
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn reserve_stack_guarantee() {
    const MIN_ALT_STACK_BYTES: usize = 64 * 1024;
    #[repr(C)]
    struct StackT {
        sp: *mut core::ffi::c_void,
        flags: i32,
        size: usize,
    }
    const SS_DISABLE: i32 = 2;
    unsafe extern "C" {
        fn sigaltstack(ss: *const StackT, old_ss: *mut StackT) -> i32;
    }
    let mut cur = StackT {
        sp: core::ptr::null_mut(),
        flags: 0,
        size: 0,
    };
    // SAFETY: `cur` is a properly initialized `stack_t` out-parameter; passing null `ss` only
    // queries the current thread's alternate signal stack without modifying state.
    let queried = unsafe { sigaltstack(core::ptr::null(), &raw mut cur) };
    if queried == 0 && (cur.flags & SS_DISABLE) == 0 && cur.size >= MIN_ALT_STACK_BYTES {
        return;
    }
    let buf = Box::leak(vec![0u8; MIN_ALT_STACK_BYTES].into_boxed_slice());
    let next = StackT {
        sp: buf.as_mut_ptr().cast(),
        flags: 0,
        size: MIN_ALT_STACK_BYTES,
    };
    // SAFETY: `buf` is a leaked heap allocation of `MIN_ALT_STACK_BYTES` bytes, so it remains
    // valid for the lifetime of the thread/process while registered as the alternate signal stack.
    unsafe {
        let _ = sigaltstack(&raw const next, core::ptr::null_mut());
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
fn reserve_stack_guarantee() {}

#[cfg(windows)]
fn write_in_process_fallback(
    crash_dir: &Path,
    metadata: &MonitorMetadata,
    redactor: &Redactor,
    ctx: &crash_handler::CrashContext,
) -> bool {
    if fs::create_dir_all(crash_dir).is_err() {
        return false;
    }
    let (id, at) = make_id_and_ts(SystemTime::now());
    let dmp_name = format!("{id}.dmp");
    let dmp_path = crash_dir.join(&dmp_name);
    let Ok(mut file) = File::create(&dmp_path) else {
        return false;
    };
    if minidump_writer::minidump_writer::MinidumpWriter::dump_crash_context(ctx, None, &mut file)
        .is_err()
    {
        drop(file);
        let _ = fs::remove_file(&dmp_path);
        return false;
    }
    let bytes = file.metadata().map_or(0, |m| m.len());
    drop(file);
    if bytes == 0 || bytes > MAX_MINIDUMP_BYTES {
        let _ = fs::remove_file(&dmp_path);
        return false;
    }
    let mut meta = metadata.clone();
    meta.exception_code = Some(ctx.exception_code.cast_unsigned());
    let report = build_sidecar(&id, &at, &dmp_name, bytes, &meta, redactor);
    let sidecar_path = crash_dir.join(format!("{dmp_name}.json"));
    let wrote_sidecar = serde_json::to_vec_pretty(&report)
        .map_err(io::Error::other)
        .and_then(|json| write_atomic(&sidecar_path, &json))
        .is_ok();
    if !wrote_sidecar {
        let _ = fs::remove_file(&dmp_path);
        return false;
    }
    true
}

#[cfg(not(windows))]
fn write_in_process_fallback(
    _crash_dir: &Path,
    _metadata: &MonitorMetadata,
    _redactor: &Redactor,
    _ctx: &crash_handler::CrashContext,
) -> bool {
    // Non-Windows targets cannot safely ptrace themselves inside a signal handler; Windows is
    // the shipping target where `MiniDumpWriteDump` supports best-effort in-process capture.
    false
}

/// Entry point invoked from `main()` before Tauri when `--crash-monitor <socket>` is passed.
/// Uses `stdin` as the parent keep-alive pipe and returns the process exit code.
#[must_use]
pub fn run_crash_monitor(socket: &str, crash_dir: &Path) -> i32 {
    let cfg = MonitorConfig {
        socket: PathBuf::from(socket),
        crash_dir: crash_dir.to_path_buf(),
        connect_timeout: DEFAULT_MONITOR_TIMEOUT,
        metadata: MonitorMetadata::default(),
        redactor: Redactor::new([0; 16], current_username()),
    };
    match serve_monitor(cfg, io::stdin()) {
        Ok(MonitorOutcome::DumpFailed) => 1,
        Ok(_) => 0,
        Err(err) => {
            let _ = writeln!(io::stderr(), "crash monitor failed: {err}");
            1
        }
    }
}

/// Run the `minidumper` server until a dump finishes, the client disconnects, `pipe` reaches EOF,
/// or `cfg.connect_timeout` elapses with no client connecting.
///
/// # Errors
/// Fails if the socket parent directory cannot be created, the `minidumper` socket cannot bind or
/// poll, or a watcher thread cannot be spawned.
pub fn serve_monitor<R: Read + Send + 'static>(
    cfg: MonitorConfig,
    mut pipe: R,
) -> Result<MonitorOutcome, CrashMonitorError> {
    if let Some(parent) = cfg.socket.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let mut server = Server::with_name(SocketName::Path(&cfg.socket))?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let outcome = Arc::new(Mutex::new(None::<MonitorOutcome>));
    let (cancel_tx, cancel_rx) = crossbeam_channel::bounded::<()>(1);

    let pipe_shutdown = Arc::clone(&shutdown);
    let pipe_outcome = Arc::clone(&outcome);
    let pipe_cancel = cancel_tx.clone();
    // Detached intentionally: stdin stays blocked when exiting early on disconnect or timeout;
    // the OS reclaims it when the monitor process terminates.
    thread::Builder::new()
        .name("crash-monitor-pipe".into())
        .spawn(move || {
            let mut buf = [0u8; 64];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            record_if_unset(&pipe_outcome, MonitorOutcome::PipeClosed);
            pipe_shutdown.store(true, Ordering::Release);
            let _ = pipe_cancel.try_send(());
        })?;

    let timer_shutdown = Arc::clone(&shutdown);
    let timer_outcome = Arc::clone(&outcome);
    let connect_timeout = cfg.connect_timeout;
    let timer = thread::Builder::new()
        .name("crash-monitor-timeout".into())
        .spawn(move || {
            if matches!(
                cancel_rx.recv_timeout(connect_timeout),
                Err(RecvTimeoutError::Timeout)
            ) {
                record_if_unset(&timer_outcome, MonitorOutcome::TimedOut);
                timer_shutdown.store(true, Ordering::Release);
            }
        })?;

    let handler = MonitorHandler::with_hooks(
        cfg.crash_dir,
        cfg.metadata,
        cfg.redactor,
        cancel_tx.clone(),
        Arc::clone(&outcome),
    );
    // Keep-alive is driven by the stdin pipe and socket disconnect rather than periodic pings.
    let run_result = server.run(Box::new(handler), &shutdown, None);
    let _ = cancel_tx.try_send(());
    let _ = timer.join();
    run_result?;

    let final_outcome = (*lock(&outcome)).unwrap_or(MonitorOutcome::PipeClosed);
    Ok(final_outcome)
}

/// [`ServerHandler`] implementation that writes `<id>.dmp` and its redacted `<id>.dmp.json`.
pub struct MonitorHandler {
    crash_dir: PathBuf,
    redactor: Redactor,
    state: Mutex<HandlerState>,
    on_connect: Option<Sender<()>>,
    outcome: Option<Arc<Mutex<Option<MonitorOutcome>>>>,
}

struct HandlerState {
    metadata: MonitorMetadata,
    pending: Option<PendingDump>,
}

struct PendingDump {
    id: String,
    at: String,
    path: PathBuf,
}

impl MonitorHandler {
    #[must_use]
    pub fn new(crash_dir: PathBuf, metadata: MonitorMetadata, redactor: Redactor) -> Self {
        Self {
            crash_dir,
            redactor,
            state: Mutex::new(HandlerState {
                metadata,
                pending: None,
            }),
            on_connect: None,
            outcome: None,
        }
    }

    fn with_hooks(
        crash_dir: PathBuf,
        metadata: MonitorMetadata,
        redactor: Redactor,
        on_connect: Sender<()>,
        outcome: Arc<Mutex<Option<MonitorOutcome>>>,
    ) -> Self {
        Self {
            crash_dir,
            redactor,
            state: Mutex::new(HandlerState {
                metadata,
                pending: None,
            }),
            on_connect: Some(on_connect),
            outcome: Some(outcome),
        }
    }

    fn record_outcome(&self, value: MonitorOutcome) {
        if let Some(slot) = &self.outcome {
            record_if_unset(slot, value);
        }
    }
}

impl ServerHandler for MonitorHandler {
    fn create_minidump_file(&self) -> io::Result<(File, PathBuf)> {
        fs::create_dir_all(&self.crash_dir)?;
        let (id, at) = make_id_and_ts(SystemTime::now());
        let path = self.crash_dir.join(format!("{id}.dmp"));
        let file = File::create(&path)?;
        lock(&self.state).pending = Some(PendingDump {
            id,
            at,
            path: path.clone(),
        });
        Ok((file, path))
    }

    fn on_minidump_created(&self, result: Result<MinidumpBinary, minidumper::Error>) -> LoopAction {
        let (pending, metadata) = {
            let mut st = lock(&self.state);
            (st.pending.take(), st.metadata.clone())
        };
        let Ok(binary) = result else {
            if let Some(p) = pending {
                let _ = fs::remove_file(&p.path);
            }
            self.record_outcome(MonitorOutcome::DumpFailed);
            return LoopAction::Exit;
        };

        let bytes = binary.file.metadata().map_or_else(
            |_| binary.contents.as_ref().map_or(0, |c| c.len() as u64),
            |m| m.len(),
        );
        let dmp_path = binary.path;
        // Close handle before removing on Windows if the file exceeds the limit or sidecar fails.
        drop(binary.file);

        if bytes > MAX_MINIDUMP_BYTES {
            let _ = fs::remove_file(&dmp_path);
            self.record_outcome(MonitorOutcome::DumpFailed);
            return LoopAction::Exit;
        }

        let (id, at) = pending.map_or_else(|| make_id_and_ts(SystemTime::now()), |p| (p.id, p.at));
        let dmp_name = dmp_path
            .file_name()
            .and_then(OsStr::to_str)
            .map_or_else(|| format!("{id}.dmp"), str::to_owned);
        let report = build_sidecar(&id, &at, &dmp_name, bytes, &metadata, &self.redactor);
        let sidecar_path = self.crash_dir.join(format!("{dmp_name}.json"));
        let wrote_sidecar = serde_json::to_vec_pretty(&report)
            .map_err(io::Error::other)
            .and_then(|json| write_atomic(&sidecar_path, &json))
            .is_ok();
        if wrote_sidecar {
            self.record_outcome(MonitorOutcome::DumpWritten);
        } else {
            let _ = fs::remove_file(&dmp_path);
            self.record_outcome(MonitorOutcome::DumpFailed);
        }
        LoopAction::Exit
    }

    fn on_message(&self, kind: u32, buffer: Vec<u8>) {
        if kind != MSG_METADATA || buffer.len() > MAX_MESSAGE_BYTES {
            return;
        }
        if let Ok(meta) = serde_json::from_slice::<MonitorMetadata>(&buffer) {
            lock(&self.state).metadata = meta;
        }
    }

    fn on_client_connected(&self, _num_clients: usize) -> LoopAction {
        if let Some(tx) = &self.on_connect {
            let _ = tx.try_send(());
        }
        LoopAction::Continue
    }

    fn on_client_disconnected(&self, num_clients: usize) -> LoopAction {
        if num_clients == 0 {
            self.record_outcome(MonitorOutcome::ClientDisconnected);
            LoopAction::Exit
        } else {
            LoopAction::Continue
        }
    }
}

#[derive(Serialize)]
struct NativeReport {
    schema_version: u8,
    id: String,
    kind: &'static str,
    at: String,
    app: AppInfo,
    system: SystemInfo,
    native: NativeInfo,
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    build: String,
    api_version: String,
    safe_mode: bool,
}

#[derive(Serialize)]
struct SystemInfo {
    os: String,
    cpu: String,
    ram_bucket_gb: u32,
    gpu: Option<String>,
    gpu_driver: Option<String>,
    backend: Option<String>,
    locale: String,
}

#[derive(Serialize)]
struct NativeInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    exception_code: Option<String>,
    minidump_file: String,
    minidump_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    faulting_module: Option<String>,
}

fn build_sidecar(
    id: &str,
    at: &str,
    dmp_name: &str,
    bytes: u64,
    meta: &MonitorMetadata,
    r: &Redactor,
) -> NativeReport {
    let opt = |v: &Option<String>| v.as_deref().map(|x| r.redact_text(x));
    NativeReport {
        schema_version: 1,
        id: id.to_owned(),
        kind: "native",
        at: at.to_owned(),
        app: AppInfo {
            version: r.redact_text(&meta.app_version),
            build: r.redact_text(&meta.build),
            api_version: r.redact_text(&meta.api_version),
            safe_mode: meta.safe_mode,
        },
        system: SystemInfo {
            os: r.redact_text(&meta.os),
            cpu: r.redact_text(&meta.cpu),
            ram_bucket_gb: meta.ram_bucket_gb,
            gpu: opt(&meta.gpu),
            gpu_driver: meta.gpu_driver.clone(),
            backend: opt(&meta.backend),
            locale: r.redact_text(&meta.locale),
        },
        native: NativeInfo {
            exception_code: meta.exception_code.map(|c| format!("0x{c:08X}")),
            minidump_file: dmp_name.to_owned(),
            minidump_bytes: bytes,
            faulting_module: meta
                .faulting_module
                .as_deref()
                .and_then(|m| module_basename(m, r)),
        },
    }
}

fn module_basename(raw: &str, redactor: &Redactor) -> Option<String> {
    let name = raw.rsplit(['\\', '/']).next()?.trim();
    if name.is_empty() {
        return None;
    }
    Some(redactor.redact_text(name))
}

/// Writes `<path>.tmp`, then renames it over `path`.
///
/// # Errors
/// Returns the I/O error of the write or the rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn record_if_unset(slot: &Mutex<Option<MonitorOutcome>>, value: MonitorOutcome) {
    let mut guard = lock(slot);
    if guard.is_none() {
        *guard = Some(value);
    }
}

// shortcut: small copy of panic.rs's id/rfc3339 helper to stay inside this task's Files list.
fn make_id_and_ts(now: SystemTime) -> (String, String) {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let at = rfc3339(now);
    let nanos = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut h = blake3::Hasher::new();
    h.update(&nanos.to_le_bytes());
    h.update(&u64::from(std::process::id()).to_le_bytes());
    h.update(&COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let digest = h.finalize();
    let suffix: String = digest.as_bytes()[..6]
        .iter()
        .map(|b| char::from(ID_ALPHABET[usize::from(*b) % ID_ALPHABET.len()]))
        .collect();
    let compact: String = at.chars().filter(|c| !matches!(c, '-' | ':')).collect();
    (format!("{compact}-{suffix}"), at)
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
#[allow(clippy::many_single_char_names)]
pub fn rfc3339(t: SystemTime) -> String {
    let s = t
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let (y, m, d) = civil_from_days(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

/// A local crash artifact summary. The ID comes from the report filename.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashEntry {
    pub id: String,
    pub kind: CrashKind,
    pub at: String,
    pub has_minidump: bool,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CrashKind {
    Panic,
    Native,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct LedgerData {
    starts: Vec<Launch>,
    dismissed: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Launch {
    ts: u64,
    clean_exit: bool,
}

/// Startup history and local report acknowledgements (SPEC-F06 §2.3 of the plan).
/// The host starts the ledger after the single-instance plugin accepts the launch.
pub struct CrashLedger(PathBuf);

static LEDGER_LOCK: Mutex<()> = Mutex::new(());
static REPORT_NAME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    #[allow(clippy::expect_used)]
    regex::Regex::new(r"^([0-9]{8}T[0-9]{6}Z-[a-z0-9]{6})(-panic\.json|\.dmp(?:\.json)?)$")
        .expect("constant crash report filename pattern")
});
const CRASH_WINDOW: Duration = Duration::from_mins(10);

impl CrashLedger {
    #[must_use]
    pub const fn new(dir: PathBuf) -> Self {
        Self(dir)
    }

    /// The directory holding the reports.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.0
    }

    /// Cleans retained artifacts and decides safe mode before recording this launch.
    ///
    /// # Errors
    /// Returns an I/O error if the ledger cannot be read or saved.
    pub fn record_start(&self, now: SystemTime) -> io::Result<bool> {
        let _guard = lock(&LEDGER_LOCK);
        let mut data = self.load()?;
        let policy = crate::retention::RetentionPolicy::default();
        let _ = crate::retention::cleanup_crashes(
            &self.0,
            policy.max_crash_reports,
            policy.max_crash_age_days,
            now,
        );
        let reports = self.reports()?;
        data.dismissed
            .retain(|id| reports.iter().any(|r| &r.id == id));
        let ts = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        data.starts
            .retain(|launch| (ts.saturating_sub(CRASH_WINDOW.as_secs())..=ts).contains(&launch.ts));
        let safe_mode = data
            .starts
            .iter()
            .rev()
            .take_while(|launch| !launch.clean_exit)
            .count()
            >= 3;
        data.starts.push(Launch {
            ts,
            clean_exit: false,
        });
        self.save(&data)?;
        Ok(safe_mode)
    }

    /// Records a normal process exit. A clean launch breaks the crash streak.
    ///
    /// # Errors
    /// Returns an I/O error if the ledger cannot be read or saved.
    pub fn record_clean_exit(&self) -> io::Result<()> {
        let _guard = lock(&LEDGER_LOCK);
        let mut data = self.load()?;
        if let Some(launch) = data.starts.last_mut() {
            launch.clean_exit = true;
            self.save(&data)?;
        }
        Ok(())
    }

    /// Lists unacknowledged reports, newest first.
    ///
    /// # Errors
    /// Returns an I/O error if the ledger or report directory cannot be read.
    pub fn pending(&self) -> io::Result<Vec<CrashEntry>> {
        let _guard = lock(&LEDGER_LOCK);
        let data = self.load()?;
        let mut reports = self.reports()?;
        reports.retain(|r| !data.dismissed.contains(&r.id));
        Ok(reports)
    }

    /// Acknowledges an existing report by opaque ID, retaining its files for diagnostics.
    ///
    /// # Errors
    /// Returns an I/O error if the ledger or report directory cannot be read or updated.
    pub fn dismiss(&self, id: &str) -> io::Result<bool> {
        let _guard = lock(&LEDGER_LOCK);
        let mut data = self.load()?;
        if data.dismissed.iter().any(|known| known == id) {
            return Ok(true);
        }
        if !self.reports()?.iter().any(|r| r.id == id) {
            return Ok(false);
        }
        data.dismissed.push(id.to_owned());
        self.save(&data)?;
        Ok(true)
    }

    /// Deletes every local report, half-written ones included. The ledger and other files stay.
    /// Returns the number of files deleted.
    ///
    /// # Errors
    /// Returns the first I/O error, after trying every file.
    pub fn delete_reports(&self) -> io::Result<usize> {
        let _guard = lock(&LEDGER_LOCK);
        let files = match fs::read_dir(&self.0) {
            Ok(files) => files,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(0),
            Err(err) => return Err(err),
        };
        let (mut deleted, mut failed) = (0, None);
        for file in files {
            let file = file?;
            let name = file.file_name();
            let is_report = name.to_str().is_some_and(|name| {
                REPORT_NAME.is_match(name.strip_suffix(".tmp").unwrap_or(name))
            });
            if !is_report {
                continue;
            }
            match fs::remove_file(file.path()) {
                Ok(()) => deleted += 1,
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => failed = failed.or(Some(err)),
            }
        }
        failed.map_or(Ok(deleted), Err)
    }

    fn load(&self) -> io::Result<LedgerData> {
        match fs::read(self.0.join("ledger.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                tracing::warn!("invalid crash ledger, starting with empty history");
                LedgerData::default()
            })),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(LedgerData::default()),
            Err(err) => Err(err),
        }
    }

    fn save(&self, data: &LedgerData) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        write_atomic(&self.0.join("ledger.json"), &serde_json::to_vec(data)?)
    }

    fn reports(&self) -> io::Result<Vec<CrashEntry>> {
        let files = match fs::read_dir(&self.0) {
            Ok(files) => files,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let mut reports = std::collections::BTreeMap::new();
        for file in files {
            let file = file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let name = file.file_name();
            let Some(parts) = name.to_str().and_then(|name| REPORT_NAME.captures(name)) else {
                continue;
            };
            let (_, [id, suffix]) = parts.extract();
            let kind = if suffix == "-panic.json" {
                CrashKind::Panic
            } else {
                CrashKind::Native
            };
            let report = reports
                .entry((id.to_owned(), kind))
                .or_insert_with(|| CrashEntry {
                    id: id.to_owned(),
                    kind,
                    at: format!(
                        "{}-{}-{}T{}:{}:{}Z",
                        &id[..4],
                        &id[4..6],
                        &id[6..8],
                        &id[9..11],
                        &id[11..13],
                        &id[13..15]
                    ),
                    has_minidump: false,
                    bytes: 0,
                });
            report.has_minidump |= suffix == ".dmp";
            report.bytes += file.metadata()?.len();
        }
        Ok(reports.into_values().rev().collect())
    }
}

#[cfg(test)]
mod ledger_tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // TC-INT-LOG-003
    #[test]
    fn three_recent_unclean_starts_enter_safe_mode_until_a_clean_exit() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = CrashLedger::new(dir.path().to_owned());
        let t = UNIX_EPOCH + Duration::from_secs(1000);
        for offset in [0, 5, 10] {
            assert!(
                !ledger
                    .record_start(t + Duration::from_secs(offset))
                    .unwrap()
            );
        }
        assert!(ledger.record_start(t + Duration::from_mins(10)).unwrap());
        ledger.record_clean_exit().unwrap();
        assert!(!ledger.record_start(t + Duration::from_mins(10)).unwrap());
    }

    // TC-INT-LOG-003
    #[test]
    fn pending_groups_native_artifacts_and_dismissal_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let id = "20261226T090000Z-abc123";
        let dump = dir.path().join(format!("{id}.dmp"));
        let sidecar = dir.path().join(format!("{id}.dmp.json"));
        fs::write(&dump, b"MDMP").unwrap();
        fs::write(&sidecar, b"{}").unwrap();
        fs::write(dir.path().join("unrelated.json"), b"{}").unwrap();
        let ledger = CrashLedger::new(dir.path().to_owned());
        let pending = ledger.pending().unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, id);
        assert_eq!(pending[0].at, "2026-12-26T09:00:00Z");
        assert!(pending[0].has_minidump);
        assert_eq!(pending[0].bytes, 6);
        assert!(!ledger.dismiss("../unrelated").unwrap());
        assert!(ledger.dismiss(id).unwrap());
        assert!(
            CrashLedger::new(dir.path().to_owned())
                .pending()
                .unwrap()
                .is_empty()
        );
        assert!(dump.exists() && sidecar.exists());
    }

    // TC-UNIT-LOG-007
    #[test]
    fn startup_retains_only_ten_recent_reports_and_keeps_the_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = CrashLedger::new(dir.path().to_owned());
        let now = SystemTime::now();
        for i in 0..12 {
            let name = format!("20261226T090000Z-{i:06}-panic.json");
            fs::write(dir.path().join(name), b"{}").unwrap();
        }
        let expired = dir.path().join("20261101T090000Z-abcdef.dmp");
        File::create(&expired)
            .unwrap()
            .set_modified(now - Duration::from_hours(31 * 24))
            .unwrap();
        assert!(!ledger.record_start(now).unwrap());
        let pending = ledger.pending().unwrap();
        assert_eq!(pending.len(), 10);
        assert!(pending.iter().all(|entry| !entry.has_minidump));
        assert!(!expired.exists());
        assert!(dir.path().join("ledger.json").is_file());
    }
}
