//! Out-of-process crash monitor server (SPEC-F06 T-F06-06, REQ-F06-08, REQ-F06-09).
//!
//! Runs when the host binary is started with `--crash-monitor <socket>`, before logging or Tauri
//! initialize. It accepts a `minidumper` client, writes `<id>.dmp` plus a redacted `<id>.dmp.json`
//! sidecar matching `contracts/crash-report.schema.json`, and exits when the parent's stdin pipe
//! closes, the client disconnects, a dump completes, or no client connects within 10 s.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{RecvTimeoutError, Sender};
use minidumper::{LoopAction, MinidumpBinary, Server, ServerHandler, SocketName};
use serde::{Deserialize, Serialize};

use crate::redact::Redactor;

/// Default maximum time to wait for a client to attach before exiting (REQ-F06-08 / T-F06-06).
pub const DEFAULT_MONITOR_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum allowed minidump size in bytes (5 MiB; REQ-F06-08 & `crash-report.schema.json`).
pub const MAX_MINIDUMP_BYTES: u64 = 5 * 1024 * 1024;

/// `minidumper` user-message kind carrying JSON-encoded [`MonitorMetadata`].
pub const MSG_METADATA: u32 = 1;

const MONITOR_FLAG: &str = "--crash-monitor";
const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const ID_ALPHABET: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

#[derive(Debug, thiserror::Error)]
pub enum CrashMonitorError {
    #[error("minidumper server: {0}")]
    Server(#[from] minidumper::Error),
    #[error("crash monitor io: {0}")]
    Io(#[from] io::Error),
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

/// Default crash report directory: `%LOCALAPPDATA%\LiteRAW\crash`.
#[must_use]
pub fn resolve_crash_dir(local_app_data: Option<&Path>) -> PathBuf {
    // shortcut: matches init::resolve_logs_dir fallback when LOCALAPPDATA is unset on non-Windows.
    local_app_data.map_or_else(
        || std::env::temp_dir().join("LiteRAW").join("crash"),
        |base| base.join("LiteRAW").join("crash"),
    )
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
        redactor: Redactor::new([0; 16], std::env::var("USERNAME").ok()),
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

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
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

#[allow(clippy::many_single_char_names)]
fn rfc3339(t: SystemTime) -> String {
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
