//! Crash report preview, sending, the local sent list and local deletion (SPEC-D06 REQ-D06-09,
//! -13, -14, -17, -18, -19). Everything here blocks: call it from a blocking thread.

use super::PrivacyState;
use crate::ipc::error::{ErrorCode, IpcError};
use crate::net::crash::{Allowed, CrashSender, FailReason};
use flate2::read::GzDecoder;
use literaw_io::library::LibraryIndex;
use literaw_telemetry::crash::{CrashLedger, rfc3339, write_atomic};
use literaw_telemetry::privacy::crash_envelope::{
    CrashEnvelope, PrivacyError, SessionOutcome, session_envelope,
};
use literaw_telemetry::privacy::guard::{PiiGuard, RuntimeSensitive};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const SENT_NAME: &str = "crash-sent.jsonl";
const SENT_KEEP: Duration = Duration::from_hours(90 * 24);
/// Same form as `sentry::release_name!()`.
pub const RELEASE: &str = concat!("literaw-app@", env!("CARGO_PKG_VERSION"));
pub const ENVIRONMENT: &str = match option_env!("LITERAW_ENV") {
    Some(name) => name,
    None => "dev",
};

static SENT_LOG: Mutex<()> = Mutex::new(());

/// The JSON part of one envelope, byte for byte as it would be sent (before gzip).
// shortcut: a report close to its 64 KiB cap can exceed the 64 KB IPC budget, which is a `warn`
// in release; page the text if real reports ever get that long.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CrashPreview {
    pub json: String,
    pub bytes: u32,
    pub has_minidump: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum CrashSend {
    Sent { event_id: String },
    Failed { reason: FailReason },
}

/// What was sent, and a sample of the session signal.
#[derive(Debug, Serialize, Type)]
pub struct Outbox {
    pub session: String,
    pub sent: Vec<SentReport>,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SentReport {
    pub event_id: String,
    pub at: String,
    pub bytes: u32,
    pub minidump: bool,
}

/// Event IDs to quote when asking for server-side deletion.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DataDeleted {
    pub event_ids: Vec<String>,
}

/// One line of `crash/crash-sent.jsonl`.
#[derive(Serialize, Deserialize)]
struct SentRecord {
    report_id: String,
    event_id: String,
    at: String,
    bytes: u32,
    minidump: bool,
}

/// Builds the exact JSON of report `id`. Works without consent.
///
/// # Errors
/// `E_NOT_FOUND` for an unknown report, `E_INVALID_ARG{reason}` for one that would never be sent
/// (`pii_blocked`, `too_large`), or an I/O error.
pub fn preview(
    ledger: &CrashLedger,
    index: &LibraryIndex,
    id: &str,
) -> Result<CrashPreview, IpcError> {
    let envelope = CrashEnvelope::build(ledger.dir(), id, false, &guard(index)?).map_err(|e| {
        let reason = match e {
            PrivacyError::PiiBlocked { .. } => "pii_blocked",
            PrivacyError::TooLarge => "too_large",
            other => return envelope_error(&other),
        };
        IpcError::new(ErrorCode::InvalidArg).with_param("reason", reason)
    })?;
    Ok(CrashPreview {
        bytes: size(envelope.json.len()),
        json: String::from_utf8(envelope.json).map_err(|_| IpcError::new(ErrorCode::Unknown))?,
        has_minidump: ledger.dir().join(format!("{id}.dmp")).is_file(),
    })
}

/// Sends one pending report that the user chose, then marks it as handled.
///
/// # Errors
/// `E_NETWORK_OFF` while Air-gapped, `E_CONSENT_REQUIRED` without effective consent (also when it
/// is withdrawn during the send), `E_NOT_FOUND` unless `id` is pending, or an I/O error.
pub fn send(
    privacy: &PrivacyState,
    ledger: &CrashLedger,
    index: &LibraryIndex,
    id: &str,
    include_minidump: bool,
) -> Result<CrashSend, IpcError> {
    // One at a time, so a double click cannot send a report twice.
    let _one = privacy
        .sending
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let sender = gate(privacy)?;
    if !ledger
        .pending()
        .map_err(|e| io_error(&e))?
        .iter()
        .any(|report| report.id == id)
    {
        return Err(IpcError::new(ErrorCode::NotFound));
    }
    let built = CrashEnvelope::build(ledger.dir(), id, include_minidump, &guard(index)?)
        .and_then(|envelope| Ok((envelope.to_gzip()?, envelope)));
    let (body, envelope) = match built {
        Ok(built) => built,
        Err(PrivacyError::PiiBlocked { .. }) => {
            return Ok(CrashSend::Failed {
                reason: FailReason::PiiBlocked,
            });
        }
        Err(PrivacyError::TooLarge) => {
            return Ok(CrashSend::Failed {
                reason: FailReason::TooLarge,
            });
        }
        Err(other) => return Err(envelope_error(&other)),
    };
    let bytes = size(body.len());
    let consent = Arc::clone(&privacy.consent);
    let allowed: Allowed = Arc::new(move || consent.crash_allowed());
    if let Err(reason) = sender.send(body, &allowed) {
        gate(privacy)?;
        return Ok(CrashSend::Failed { reason });
    }
    // The report has left: a local bookkeeping failure must not read as "not sent".
    let now = SystemTime::now();
    let record = SentRecord {
        report_id: id.to_owned(),
        event_id: envelope.event_id.clone(),
        at: rfc3339(now),
        bytes,
        minidump: envelope.minidump.is_some(),
    };
    if let Err(err) = sent_log(ledger.dir(), now, Some(record)) {
        tracing::warn!(error = %err, "sent crash report not recorded");
    }
    if let Err(err) = ledger.dismiss(id) {
        tracing::warn!(error = %err, "sent crash report still pending");
    }
    Ok(CrashSend::Sent {
        event_id: envelope.event_id,
    })
}

/// The sent list and a sample session signal for "Data transparency".
///
/// # Errors
/// An I/O error if the sent list cannot be read.
pub fn outbox(ledger: &CrashLedger) -> Result<Outbox, IpcError> {
    let now = SystemTime::now();
    let sample = session_envelope(now, SessionOutcome::Exited, RELEASE, ENVIRONMENT)
        .map_err(|e| envelope_error(&e))?;
    let mut session = String::new();
    GzDecoder::new(sample.as_slice())
        .read_to_string(&mut session)
        .map_err(|e| io_error(&e))?;
    let sent = sent_log(ledger.dir(), now, None).map_err(|e| io_error(&e))?;
    Ok(Outbox {
        session,
        sent: sent
            .into_iter()
            .map(|r| SentReport {
                event_id: r.event_id,
                at: r.at,
                bytes: r.bytes,
                minidump: r.minidump,
            })
            .collect(),
    })
}

/// Deletes every local crash report; the consent choice, the ledger and the sent list stay.
///
/// # Errors
/// An I/O error if a report cannot be deleted or the sent list cannot be read.
pub fn delete_my_data(ledger: &CrashLedger) -> Result<DataDeleted, IpcError> {
    ledger.delete_reports().map_err(|e| io_error(&e))?;
    let sent = sent_log(ledger.dir(), SystemTime::now(), None).map_err(|e| io_error(&e))?;
    Ok(DataDeleted {
        event_ids: sent.into_iter().map(|r| r.event_id).collect(),
    })
}

fn gate(privacy: &PrivacyState) -> Result<&CrashSender, IpcError> {
    if privacy.settings.get().privacy.air_gapped {
        return Err(IpcError::new(ErrorCode::NetworkOff));
    }
    privacy
        .sender
        .as_ref()
        .filter(|_| privacy.crash_allowed())
        .ok_or_else(|| IpcError::new(ErrorCode::ConsentRequired))
}

/// The guard with what this machine knows. An unreadable library index is an error: sending
/// without the file names would skip a check.
fn guard(index: &LibraryIndex) -> Result<PiiGuard, IpcError> {
    let names = index
        .read(|conn| {
            conn.prepare(
                "SELECT filename, filename_nfc FROM images ORDER BY src_mtime DESC LIMIT 200",
            )?
            .query_map([], |row| Ok([row.get::<_, String>(0)?, row.get(1)?]))?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|err| {
            tracing::warn!(error = %err, "library names unavailable for the PII guard");
            IpcError::new(ErrorCode::Unknown)
        })?;
    let mut stems: Vec<String> = names
        .iter()
        .flatten()
        .filter_map(|name| Some(Path::new(name).file_stem()?.to_str()?.to_owned()))
        .collect();
    stems.sort_unstable();
    stems.dedup();
    let env = |windows: &str, unix: &str| std::env::var(windows).or_else(|_| std::env::var(unix));
    Ok(PiiGuard::new(RuntimeSensitive {
        home: env("USERPROFILE", "HOME").ok(),
        username: env("USERNAME", "USER").ok(),
        computer_name: env("COMPUTERNAME", "HOSTNAME").ok(),
        recent_file_stems: stems,
        ..RuntimeSensitive::default()
    }))
}

/// Reads the sent list, adds `new`, and rewrites the file if that or the 90-day limit changed it.
fn sent_log(dir: &Path, now: SystemTime, new: Option<SentRecord>) -> io::Result<Vec<SentRecord>> {
    let _guard = SENT_LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let path = dir.join(SENT_NAME);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err),
    };
    // `at` is always `YYYY-MM-DDTHH:MM:SSZ`, so text order is time order.
    let oldest = rfc3339(now.checked_sub(SENT_KEEP).unwrap_or(SystemTime::UNIX_EPOCH));
    let mut records: Vec<SentRecord> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .filter(|record: &SentRecord| record.at >= oldest)
        .collect();
    let changed = new.is_some() || records.len() != text.lines().count();
    records.extend(new);
    if changed {
        let mut bytes = Vec::new();
        for record in &records {
            serde_json::to_writer(&mut bytes, record)?;
            bytes.push(b'\n');
        }
        write_atomic(&path, &bytes)?;
    }
    Ok(records)
}

fn size(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn envelope_error(err: &PrivacyError) -> IpcError {
    match err {
        PrivacyError::NotFound => IpcError::new(ErrorCode::NotFound),
        PrivacyError::Io(err) => io_error(err),
        other => {
            tracing::warn!(error = %other, "crash report unusable");
            IpcError::new(ErrorCode::Unknown)
        }
    }
}

fn io_error(err: &io::Error) -> IpcError {
    tracing::warn!(error = %err, "crash report I/O failed");
    IpcError::new(match err.kind() {
        io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        _ => ErrorCode::Unknown,
    })
}
