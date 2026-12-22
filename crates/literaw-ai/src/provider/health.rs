//! `ai-health.json`: which GPU configurations work on this machine (`cdn-layout.md` §5).

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{AdapterInfo, model_key};
use crate::runtime::{LockEntry, Precision};

const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Status {
    /// Being tried. If this is still there at startup, the driver took the process down.
    Pending,
    Ok,
    Bad,
}

/// Without the LUID, which Windows changes on every boot (CHG-0037). A new driver is a new key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Key {
    vendor: String,
    device: String,
    driver: String,
    model: String,
    precision: String,
}

impl Key {
    pub(super) fn new(adapter: &AdapterInfo, entry: &LockEntry, precision: Precision) -> Self {
        Self {
            vendor: format!("0x{:04X}", adapter.vendor_id),
            device: format!("0x{:04X}", adapter.device_id),
            driver: adapter.driver_version.clone(),
            model: model_key(entry),
            precision: format!("{precision:?}").to_lowercase(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// Hashed LUID, for diagnostics only.
    adapter: String,
    #[serde(flatten)]
    key: Key,
    status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    at: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Document {
    version: u32,
    entries: Vec<Entry>,
}

#[derive(Debug)]
pub struct HealthFile {
    path: PathBuf,
    entries: Mutex<Vec<Entry>>,
}

impl HealthFile {
    /// Open it once per app start: a leftover `pending` entry counts as a crash and becomes `bad`.
    /// An unreadable file counts as empty, because the canary finds a bad GPU again.
    #[must_use]
    pub fn open(path: PathBuf) -> Self {
        let mut entries = read(&path).unwrap_or_else(|error| {
            tracing::warn!(%error, "ai-health.json ignored");
            Vec::new()
        });
        let mut crashed = false;
        for entry in entries.iter_mut().filter(|e| e.status == Status::Pending) {
            tracing::warn!(model = %entry.key.model, "GPU session crashed the last run");
            entry.status = Status::Bad;
            entry.reason = Some("crash".to_owned());
            crashed = true;
        }
        if crashed && let Err(error) = write(&path, &entries) {
            tracing::warn!(error = %error.kind(), "ai-health.json not written");
        }
        Self {
            path,
            entries: Mutex::new(entries),
        }
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn status(&self, key: &Key) -> Option<Status> {
        let entries = self.entries();
        entries.iter().find(|e| e.key == *key).map(|e| e.status)
    }

    /// Holds for this process even if the file cannot be written.
    pub(super) fn set(
        &self,
        adapter: &AdapterInfo,
        key: &Key,
        status: Status,
        reason: Option<&str>,
    ) -> io::Result<()> {
        let mut entries = self.entries();
        entries.retain(|e| e.key != *key);
        entries.push(Entry {
            adapter: adapter.luid_hash(),
            key: key.clone(),
            status,
            reason: reason.map(str::to_owned),
            at: now(),
        });
        write(&self.path, &entries)
    }
}

fn read(path: &Path) -> Result<Vec<Entry>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.kind().to_string()),
    };
    let document: Document = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if document.version != VERSION {
        return Err(format!("version {}", document.version));
    }
    Ok(document.entries)
}

fn write(path: &Path, entries: &[Entry]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let document = Document {
        version: VERSION,
        entries: entries.to_vec(),
    };
    let tmp = path.with_extension("json.tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(&document)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

/// UTC as `YYYY-MM-DDThh:mm:ssZ`.
fn now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // Howard Hinnant's `civil_from_days`, for days since 1970 only.
    let z = secs / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (hour, minute, second) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}
