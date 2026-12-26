//! Panic hook + local JSON crash report (SPEC-F06 T-F06-05, REQ-F06-07).
//!
//! Every string that reaches the report goes through the [`Redactor`]. Nothing is sent anywhere:
//! the report is only written under `crash_dir`, then the previous hook runs and unwinding goes on.
use std::backtrace::Backtrace;
use std::fs;
use std::io;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::redact::Redactor;

const MAX_REPORT_BYTES: usize = 64 * 1024;
const MAX_MESSAGE_CHARS: usize = 4096;
const MAX_BACKTRACE_FRAMES: usize = 128;
const MAX_LOG_LINES: usize = 50;
const MAX_LOG_LINE_CHARS: usize = 400;
const ID_ALPHABET: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

#[derive(Debug, thiserror::Error)]
pub enum PanicReportError {
    #[error("crash report io: {0}")]
    Io(#[from] io::Error),
    #[error("crash report serialisation: {0}")]
    Json(#[from] serde_json::Error),
}

/// Non-identifying machine/app facts (see `contracts/telemetry_types.rs`).
#[derive(Debug, Clone)]
pub struct SystemSummary {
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
}

/// Source of the most recent (already redacted at write time) log lines.
pub type RecentLog = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

pub struct PanicContext {
    pub crash_dir: PathBuf,
    pub system: SystemSummary,
    pub redactor: Redactor,
    pub recent_log: RecentLog,
}

#[derive(Serialize)]
struct Report {
    schema_version: u8,
    id: String,
    kind: &'static str,
    at: String,
    app: AppInfo,
    system: SystemInfo,
    panic: PanicInfo,
    recent_log: Vec<String>,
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
struct PanicInfo {
    thread: String,
    message: String,
    location: String,
    backtrace: Vec<String>,
}

/// Install the hook. It writes `<crash_dir>/<id>-panic.json`, then calls the previous hook and
/// returns, so the panic keeps unwinding (no abort).
pub fn install_panic_hook(ctx: PanicContext) {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // A failing report must never mask the original panic.
        let _ = write_report(&ctx, info, &Backtrace::force_capture().to_string());
        previous(info);
    }));
}

fn write_report(
    ctx: &PanicContext,
    info: &PanicHookInfo<'_>,
    backtrace: &str,
) -> Result<PathBuf, PanicReportError> {
    let now = SystemTime::now();
    let id = make_id(now);
    let report = build_report(ctx, info, backtrace, &id, now);
    let json = fit(report)?;
    fs::create_dir_all(&ctx.crash_dir)?;
    let path = ctx.crash_dir.join(format!("{id}-panic.json"));
    write_atomic(&path, &json)?;
    Ok(path)
}

fn build_report(
    ctx: &PanicContext,
    info: &PanicHookInfo<'_>,
    backtrace: &str,
    id: &str,
    now: SystemTime,
) -> Report {
    let r = &ctx.redactor;
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_owned());
    let location = info.location().map_or_else(String::new, |l| {
        // Workspace sources are relative and stay as-is; absolute (registry/user) paths get hashed.
        format!("{}:{}", r.redact_text(l.file()), l.line())
    });
    let backtrace = backtrace
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(MAX_BACKTRACE_FRAMES)
        .map(|l| r.redact_text(l))
        .collect();
    let recent_log = (ctx.recent_log)();
    let skip = recent_log.len().saturating_sub(MAX_LOG_LINES);
    let recent_log = recent_log
        .iter()
        .skip(skip)
        .map(|l| truncate(&r.redact_text(l), MAX_LOG_LINE_CHARS))
        .collect();
    let s = &ctx.system;
    let opt = |v: &Option<String>| v.as_deref().map(|x| r.redact_text(x));
    Report {
        schema_version: 1,
        id: id.to_owned(),
        kind: "panic",
        at: rfc3339(now),
        app: AppInfo {
            version: s.app_version.clone(),
            build: s.build.clone(),
            api_version: s.api_version.clone(),
            safe_mode: s.safe_mode,
        },
        system: SystemInfo {
            os: r.redact_text(&s.os),
            cpu: r.redact_text(&s.cpu),
            ram_bucket_gb: s.ram_bucket_gb,
            gpu: opt(&s.gpu),
            gpu_driver: s.gpu_driver.clone(),
            backend: opt(&s.backend),
            locale: s.locale.clone(),
        },
        panic: PanicInfo {
            thread: r.redact_text(std::thread::current().name().unwrap_or("<unnamed>")),
            message: truncate(&r.redact_text(&message), MAX_MESSAGE_CHARS),
            location,
            backtrace,
        },
        recent_log,
    }
}

/// Serialise within [`MAX_REPORT_BYTES`]: shed log lines, then backtrace, if needed.
fn fit(mut report: Report) -> Result<Vec<u8>, PanicReportError> {
    loop {
        let json = serde_json::to_vec_pretty(&report)?;
        if json.len() <= MAX_REPORT_BYTES {
            return Ok(json);
        }
        if !report.recent_log.is_empty() {
            report.recent_log.truncate(report.recent_log.len() / 2);
        } else if !report.panic.backtrace.is_empty() {
            report
                .panic
                .backtrace
                .truncate(report.panic.backtrace.len() / 2);
        } else {
            report.panic.message = truncate(&report.panic.message, 1024);
            return Ok(serde_json::to_vec_pretty(&report)?);
        }
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// `YYYYMMDDTHHMMSSZ-xxxxxx` (matches the schema's id pattern).
fn make_id(now: SystemTime) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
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
    let compact: String = rfc3339(now)
        .chars()
        .filter(|c| !matches!(c, '-' | ':'))
        .collect();
    format!("{compact}-{suffix}")
}

/// Howard Hinnant's `civil_from_days`.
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

#[allow(clippy::many_single_char_names)] // y/m/d are the conventional names
pub(crate) fn rfc3339(t: SystemTime) -> String {
    // shortcut: small copy of writer.rs's formatter to keep this task inside its Files list.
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
