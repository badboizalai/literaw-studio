//! `queue.json`: the unfinished `export.batch` jobs (SPEC-U08 `contracts/queue.schema.json`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use literaw_io::export::ExportSettings;
use literaw_io::sidecar::write_atomic;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::commands::onboarding::backup_corrupt;
use crate::export::job::validate_settings;
use crate::ipc::error::ErrorCode;
use crate::ipc::jobs::{JobId, JobKind};

const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueFile<J> {
    schema_version: u32,
    jobs: Vec<J>,
}

/// One job. Has no `Debug`: the settings hold the folder the user chose (REQ-U08-27).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedJob {
    pub job_id: JobId,
    pub kind: JobKind,
    pub state: SavedState,
    pub created_at: String,
    pub export_settings: ExportSettings,
    pub items: Vec<SavedItem>,
    /// Sparse `DevelopParams` JSON by `params_hash`.
    pub params_snapshots: BTreeMap<String, Value>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum SavedState {
    Queued,
    Running,
    Paused,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedItem {
    pub image_id: String,
    pub seq: u32,
    pub status: ItemStatus,
    pub params_hash: String,
    /// Why the image failed. On a pending image: its params could not be read, so it will fail.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "error_code"
    )]
    pub error: Option<ErrorCode>,
}

fn error_code<'de, D: Deserializer<'de>>(json: D) -> Result<Option<ErrorCode>, D::Error> {
    let name = String::deserialize(json)?;
    let known = ErrorCode::ALL.iter().find(|code| code.as_str() == name);
    Ok(Some(known.copied().unwrap_or(ErrorCode::Unknown)))
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum ItemStatus {
    Pending,
    Done,
    Failed,
    Skipped,
}

impl SavedJob {
    fn is_valid(&self) -> bool {
        let id = self.job_id.0.strip_prefix("j_");
        let mut seqs = BTreeSet::new();
        id.is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
            && self.kind == JobKind::ExportBatch
            && validate_settings(&self.export_settings).is_ok()
            && self.items.iter().all(|item| {
                item.seq > 0
                    && seqs.insert(item.seq)
                    && self.params_snapshots.contains_key(&item.params_hash)
            })
    }
}

/// The saved jobs, or `None` if the file must be left as it is: a newer version wrote it, or it
/// can be neither read nor moved aside. A broken file is renamed to `.corrupt-<ts>`.
pub(super) fn load(path: &Path) -> Option<Vec<SavedJob>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(Vec::new()),
        Err(e) => {
            tracing::error!(error = %e.kind(), "export queue not read");
            return None;
        }
    };
    let json = serde_json::from_slice::<Value>(&bytes).ok();
    let version = json.as_ref().and_then(|v| v["schema_version"].as_u64());
    if version.is_some_and(|v| v > u64::from(SCHEMA_VERSION)) {
        tracing::error!("export queue written by a newer version, not loaded");
        return None;
    }
    let file = json.and_then(|v| serde_json::from_value::<QueueFile<SavedJob>>(v).ok());
    if let Some(file) = file
        && file.schema_version == SCHEMA_VERSION
        && file.jobs.iter().all(SavedJob::is_valid)
    {
        return Some(file.jobs);
    }
    let moved = backup_corrupt(path);
    tracing::error!(moved, "export queue is corrupt");
    moved.then(Vec::new)
}

pub(super) fn save<'a>(path: &Path, jobs: impl Iterator<Item = &'a SavedJob>) {
    let file = QueueFile {
        schema_version: SCHEMA_VERSION,
        jobs: jobs.collect(),
    };
    let written = serde_json::to_vec(&file)
        .map_err(|_| ErrorKind::InvalidData)
        .and_then(|bytes| {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).map_err(|e| e.kind())?;
            }
            write_atomic(path, &bytes, false).map_err(|_| ErrorKind::Other)
        });
    if let Err(error) = written {
        // The export itself can go on; only its recovery after a crash is lost.
        tracing::warn!(%error, "export queue not saved");
    }
}
