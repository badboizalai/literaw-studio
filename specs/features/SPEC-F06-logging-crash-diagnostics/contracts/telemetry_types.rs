//! PHÁC THẢO — SPEC-F06. Vị trí đề xuất: crates/literaw-telemetry (xem plan §2.1).
//! Deps: tracing, tracing-subscriber (json, env-filter), crossbeam-channel, blake3, regex,
//! crash-handler, minidumper, zip (Q-F06-01), serde/serde_json. tracing-tracy chỉ feature "tracy" (dev).

use std::path::{Path, PathBuf};

// ───────── Che PII ─────────
pub struct Redactor { home: Option<PathBuf>, username: Option<String>, salt: [u8; 16] }
impl Redactor {
    pub fn new(home: Option<PathBuf>, username: Option<String>, salt: [u8; 16]) -> Self { unimplemented!() }
    /// "C:\Users\Hạnh\Pictures\Cưới\Chị Lan.ARW" -> "~\<h:1a2b3c4d>\<h:9f8e7d6c>\<h:0a1b2c3d>.ARW"
    pub fn path(&self, p: &Path) -> String { unimplemented!() }
    /// Regex lần 2 trên văn bản tự do (đường dẫn Windows/UNC/POSIX, email, IP, username).
    pub fn text(&self, s: &str) -> std::borrow::Cow<'_, str> { unimplemented!() }
    /// blake3(salt ‖ component) -> 8 hex
    fn h(&self, component: &str) -> String { unimplemented!() }
}
pub fn global_redactor() -> &'static Redactor { unimplemented!() }

/// Dùng trong macro log: `info!(file = %PathField(&p), "opened")`
pub struct PathField<'a>(pub &'a Path);
impl std::fmt::Display for PathField<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(&global_redactor().path(self.0)) }
}
/// Bọc giá trị nhạy cảm bất kỳ: Display -> "<redacted>"; Debug -> "<redacted>".
pub struct Redacted<T>(pub T);

// ───────── Khởi tạo ─────────
#[derive(Debug, Clone)]
pub struct LogConfig {
    pub dir: PathBuf,                 // %LOCALAPPDATA%/LiteRAW/logs
    pub filter: String,               // "info" | EnvFilter directive; LITERAW_LOG ghi đè
    pub verbose_until: Option<std::time::SystemTime>, // REQ-F06-02 (24h)
    pub max_file_bytes: u64,          // 10 * 1024 * 1024
    pub max_files: usize,             // 7
    pub max_age_days: u32,            // 7
    pub queue_capacity: usize,        // 8192
    pub console: bool,                // dev
}
pub struct LogGuard { /* flush writer thread on drop */ }
pub fn init_logging(cfg: LogConfig, redactor: Redactor) -> Result<LogGuard, TelemetryError> { unimplemented!() }
pub fn set_filter(directive: &str) -> Result<(), TelemetryError> { unimplemented!() } // reload handle
pub fn recent_lines(n: usize) -> Vec<String> { unimplemented!() }                    // ring buffer (đã che)
pub fn dropped_count() -> u64 { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    #[error("io")] Io(#[from] std::io::Error),
    #[error("filter")] Filter(String),
    #[error("monitor unavailable")] MonitorUnavailable,
}

// ───────── Panic & crash ─────────
pub fn install_panic_hook(crash_dir: PathBuf, sys: SystemSummary) { unimplemented!() }

/// Chạy khi argv chứa "--crash-monitor <socket>"; trả exit code. Gọi từ main() TRƯỚC khi khởi tạo Tauri.
pub fn run_crash_monitor(socket: &str, crash_dir: &Path) -> i32 { unimplemented!() }
/// Spawn monitor + attach crash-handler. Err -> fallback in-process (REQ-F06-09).
pub fn attach_crash_handler(crash_dir: &Path) -> Result<CrashGuard, TelemetryError> { unimplemented!() }
pub struct CrashGuard { /* giữ child process + CrashHandler */ }

#[derive(Debug, Clone, serde::Serialize)]
pub struct SystemSummary {
    pub app_version: String, pub build: String, pub os: String,
    pub cpu: String, pub ram_bucket_gb: u32,
    pub gpu: Option<String>, pub gpu_driver: Option<String>, pub backend: Option<String>,
    pub locale: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CrashEntry { pub id: String, pub kind: CrashKind, pub at: String, pub has_minidump: bool, pub bytes: u64 }
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrashKind { Panic, Native }

pub struct CrashLedger;
impl CrashLedger {
    pub fn record_start(dir: &Path) {}
    pub fn record_clean_exit(dir: &Path) {}
    /// ≥ 3 lần không sạch trong 10 phút -> true (REQ-F06-11)
    pub fn should_enter_safe_mode(dir: &Path) -> bool { unimplemented!() }
    pub fn pending(dir: &Path) -> Vec<CrashEntry> { unimplemented!() }
    pub fn dismiss(dir: &Path, id: &str) {}
    pub fn cleanup(dir: &Path, keep: usize /*10*/, max_age_days: u32 /*30*/) {}
}

// ───────── Gói chẩn đoán ─────────
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BundleItem { pub path_in_zip: String, pub bytes: u32, pub kind: BundleKind, pub text_preview: Option<String> }
#[derive(Debug, Clone, Copy, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum BundleKind { Manifest, System, Settings, Log, PanicReport, Minidump }

pub struct DiagnosticsBundle;
impl DiagnosticsBundle {
    pub fn preview(include_minidump: bool) -> Vec<BundleItem> { unimplemented!() }
    /// Chạy trong job (SPEC-F04); trả đường dẫn zip; ≤ 20 MB; kiểm PII lần cuối (grep regex) -> Err nếu còn.
    pub fn create(dest_dir: &Path, include_minidump: bool, cancel: &tokio_util::sync::CancellationToken)
        -> Result<PathBuf, TelemetryError> { unimplemented!() }
}

// ───────── IPC (đăng ký theo SPEC-F04) ─────────
// app_log_frontend { level: "error"|"warn"|"info", message: String (≤4KB), stack: Option<String> } -> ()   [rate limit 20/phút]
// app_crash_list {} -> Vec<CrashEntry> ; app_crash_dismiss { id } -> ()
// app_diagnostics_preview { includeMinidump } -> Vec<BundleItem>
// app_diagnostics_create { destDir, includeMinidump } -> { jobId }
// dev_debug_crash { kind: "panic"|"access_violation"|"stack_overflow"|"abort"|"cpp_throw" } -> ()  [cfg(feature="debug-commands")]
