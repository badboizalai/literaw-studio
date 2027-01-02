//! Offline Sentry envelopes for F06 crash reports and aggregate sessions (SPEC-D06).

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::{Compression, write::GzEncoder};
use regex::Regex;
use sentry::protocol::{
    Attachment, AttachmentType, Envelope, Event, SessionAggregateItem, SessionAggregates,
    SessionAttributes, Uuid,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::guard::{GuardVerdict, PiiGuard};
use crate::crash::MAX_MINIDUMP_BYTES;

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_REPORT_BYTES: u64 = 64 * 1024;
static REPORT_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[0-9]{8}T[0-9]{6}Z-[a-z0-9]{6}\z").ok());
static PATH_HASH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"<h:[0-9a-fA-F]{8}>").ok());

#[derive(Debug, thiserror::Error)]
pub enum PrivacyError {
    #[error("io")]
    Io(#[from] io::Error),
    #[error("json")]
    Json(#[from] serde_json::Error),
    #[error("not_found")]
    NotFound,
    #[error("invalid_report")]
    InvalidReport,
    #[error("pii_blocked")]
    PiiBlocked { category: &'static str },
    #[error("too_large")]
    TooLarge,
    #[error("invalid_timestamp")]
    InvalidTimestamp(#[from] std::time::SystemTimeError),
}

pub struct CrashEnvelope {
    pub event_id: String,
    /// The wire bytes of the envelope header and event item, suitable for preview.
    pub json: Vec<u8>,
    /// A scrubbed copy of the optional dump.
    pub minidump: Option<Vec<u8>>,
}

impl CrashEnvelope {
    /// Builds a deterministic envelope from a local F06 report.
    ///
    /// # Errors
    /// Returns an error for missing or invalid artifacts, I/O errors, size limits or a PII hit.
    pub fn build(
        crash_dir: &Path,
        id: &str,
        include_minidump: bool,
        guard: &PiiGuard,
    ) -> Result<Self, PrivacyError> {
        if !REPORT_ID
            .as_ref()
            .is_some_and(|pattern| pattern.is_match(id))
        {
            return Err(PrivacyError::NotFound);
        }
        let (file, native) = match File::open(crash_dir.join(format!("{id}-panic.json"))) {
            Ok(file) => (file, false),
            Err(err) if err.kind() == io::ErrorKind::NotFound => (
                open_artifact(&crash_dir.join(format!("{id}.dmp.json")))?,
                true,
            ),
            Err(err) => return Err(err.into()),
        };
        let report: Report = serde_json::from_slice(&read_limited(file, MAX_REPORT_BYTES)?)?;
        if report.schema_version != 1
            || report.id != id
            || native != matches!(report.details, Details::Native { .. })
        {
            return Err(PrivacyError::InvalidReport);
        }
        let mut report = serde_json::to_value(report)?;
        let path_hash = PATH_HASH.as_ref().ok_or(PrivacyError::InvalidReport)?;
        replace_path_hashes(&mut report, path_hash);

        let mut digest = [0; 16];
        digest.copy_from_slice(&blake3::hash(id.as_bytes()).as_bytes()[..16]);
        let event_id = Uuid::from_bytes(digest).simple().to_string();
        let message = if native {
            report["native"]["exception_code"]
                .as_str()
                .unwrap_or("Native crash")
        } else {
            report["panic"]["message"].as_str().unwrap_or("Rust panic")
        };
        let event: Event<'static> = serde_json::from_value(json!({
            "event_id": event_id,
            "timestamp": report["at"],
            "message": message,
            "extra": { "crash_report": report }
        }))?;
        if let GuardVerdict::Blocked { category } = guard.check(&serde_json::to_value(&event)?) {
            return Err(PrivacyError::PiiBlocked { category });
        }

        let mut envelope = Envelope::new();
        envelope.add_item(event);
        let mut json = Vec::new();
        envelope.to_writer(&mut json)?;
        let minidump = if native && include_minidump {
            let file = open_artifact(&crash_dir.join(format!("{id}.dmp")))?;
            let mut bytes = read_limited(file, MAX_MINIDUMP_BYTES)?;
            if !bytes.starts_with(b"MDMP") {
                return Err(PrivacyError::InvalidReport);
            }
            guard.scrub_minidump(&mut bytes);
            Some(bytes)
        } else {
            None
        };
        Ok(Self {
            event_id,
            json,
            minidump,
        })
    }

    /// Compresses the exact preview bytes and any scrubbed attachment for transport.
    ///
    /// # Errors
    /// Returns an error if serialization fails or the compressed envelope exceeds the size limit.
    pub fn to_gzip(&self) -> Result<Vec<u8>, PrivacyError> {
        let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
        gzip.write_all(&self.json)?;
        if let Some(bytes) = &self.minidump {
            Attachment {
                buffer: bytes.clone(),
                filename: "crash.dmp".to_owned(),
                content_type: None,
                ty: Some(AttachmentType::Minidump),
            }
            .to_writer(&mut gzip)?;
            gzip.write_all(b"\n")?;
        }
        finish_gzip(gzip)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionOutcome {
    Exited,
    Crashed,
    Abnormal,
}

/// Returns a gzipped `sessions` item for one hour-rounded session. Pass build metadata for the
/// release and environment.
///
/// # Errors
/// Returns an error if the timestamp is invalid or the envelope cannot be serialized within budget.
pub fn session_envelope(
    started: SystemTime,
    outcome: SessionOutcome,
    release: &str,
    environment: &str,
) -> Result<Vec<u8>, PrivacyError> {
    let seconds = started.duration_since(UNIX_EPOCH)?.as_secs();
    let item = SessionAggregateItem {
        started: UNIX_EPOCH + Duration::from_secs(seconds / 3600 * 3600),
        distinct_id: None,
        exited: u32::from(outcome == SessionOutcome::Exited),
        errored: 0,
        abnormal: u32::from(outcome == SessionOutcome::Abnormal),
        crashed: u32::from(outcome == SessionOutcome::Crashed),
    };
    let mut envelope = Envelope::new();
    envelope.add_item(SessionAggregates {
        aggregates: vec![item],
        attributes: SessionAttributes {
            release: Cow::Owned(release.to_owned()),
            environment: Some(Cow::Owned(environment.to_owned())),
            ip_address: None,
            user_agent: None,
        },
    });
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    envelope.to_writer(&mut gzip)?;
    finish_gzip(gzip)
}

fn finish_gzip(gzip: GzEncoder<Vec<u8>>) -> Result<Vec<u8>, PrivacyError> {
    let bytes = gzip.finish()?;
    if bytes.len() > MAX_BYTES {
        return Err(PrivacyError::TooLarge);
    }
    Ok(bytes)
}

fn open_artifact(path: &Path) -> Result<File, PrivacyError> {
    File::open(path).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            PrivacyError::NotFound
        } else {
            err.into()
        }
    })
}

fn read_limited(file: File, max: u64) -> Result<Vec<u8>, PrivacyError> {
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(PrivacyError::TooLarge);
    }
    Ok(bytes)
}

fn replace_path_hashes(value: &mut Value, pattern: &Regex) {
    match value {
        Value::String(text) => {
            if let Cow::Owned(redacted) = pattern.replace_all(text, "<h:0>") {
                *text = redacted;
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|v| replace_path_hashes(v, pattern)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|v| replace_path_hashes(v, pattern)),
        _ => {}
    }
}

// Project through the F06 report schema so unknown keys cannot become outbound fields.
#[derive(Deserialize, Serialize)]
struct Report {
    schema_version: u8,
    id: String,
    at: String,
    app: AppInfo,
    system: SystemInfo,
    #[serde(flatten)]
    details: Details,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recent_log: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<State>,
}

#[derive(Deserialize, Serialize)]
struct AppInfo {
    version: String,
    build: String,
    api_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    safe_mode: Option<bool>,
}

#[derive(Deserialize, Serialize)]
struct SystemInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    os: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cpu: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ram_bucket_gb: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gpu: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gpu_driver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Details {
    Panic { panic: PanicInfo },
    Native { native: NativeInfo },
}

#[derive(Deserialize, Serialize)]
struct PanicInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    thread: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    backtrace: Vec<String>,
}

#[derive(Deserialize, Serialize)]
struct NativeInfo {
    // The local minidump filename is unnecessary on the wire.
    #[serde(skip_serializing_if = "Option::is_none")]
    exception_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minidump_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    faulting_module: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    open_sessions: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    running_jobs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_command: Option<String>,
}
