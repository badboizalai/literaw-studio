//! SPEC-D03 auto-update: types from `contracts/update_types.rs`, settings and the license cap.
//! The schedule, network and IPC commands come with T-D03-06.

pub mod check;
pub mod keys;
pub mod state;

use literaw_core::settings::SettingsStore;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// `updates.channel` (REQ-D03-16).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

/// User-facing settings under `updates` in `settings.json` v2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct UpdateSettings {
    /// `false` means zero traffic to update hosts (REQ-D03-02).
    pub auto_check: bool,
    pub channel: Channel,
    pub skipped_versions: Vec<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            auto_check: true,
            channel: Channel::Stable,
            skipped_versions: Vec::new(),
        }
    }
}

impl UpdateSettings {
    /// Reads each field on its own, so one bad value cannot reset the others to their defaults.
    /// An unreadable `auto_check` counts as off.
    #[must_use]
    pub fn from_store(store: &SettingsStore) -> Self {
        let mut updates = store.get().updates;
        let default = Self::default();
        Self {
            auto_check: updates
                .get("auto_check")
                .map_or(default.auto_check, |v| v.as_bool().unwrap_or(false)),
            channel: updates
                .remove("channel")
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            skipped_versions: updates
                .remove("skipped_versions")
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
        }
    }
}

/// Client-side state machine (plan §2.2), emitted as `app://update-state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "app://update-state")]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate {
        checked_at: String,
    },
    Available {
        version: String,
        notes: String,
        size: Option<u32>,
    },
    /// Portable mode: notify only (REQ-D03-18).
    AvailablePortable {
        version: String,
        notes: String,
        download_page: String,
    },
    NeedsLicenseUpgrade {
        version: String,
    },
    Downloading {
        version: String,
        job_id: String,
    },
    Verifying {
        version: String,
    },
    Ready {
        version: String,
    },
    Deferred {
        version: String,
        reason: DeferReason,
        install_when_free: bool,
    },
    Installing {
        version: String,
    },
    Failed {
        version: Option<String>,
        error: UpdateFailure,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeferReason {
    ExportRunning,
    BatchRunning,
    ModelDownloadRunning,
    UnsavedEdits,
}

/// Failure detail inside `UpdateState::Failed`; the IPC `ErrorCode` mapping is in the contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum UpdateFailure {
    #[error("network unavailable or disabled")]
    NetworkOff { reason: NetOffReason },
    #[error("manifest invalid")]
    Manifest { detail: ManifestProblem },
    #[error("signature verification failed")]
    Signature { layer: SigLayer },
    #[error("download failed after retries")]
    Download { attempts: u8 },
    #[error("installer failed")]
    Install {
        exit_code: Option<i32>,
        uac_declined: bool,
    },
    #[error("rollback unavailable")]
    RollbackUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NetOffReason {
    AutoCheckDisabled,
    AirGapped,
    Offline,
    Timeout,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManifestProblem {
    Schema,
    ForeignUrl,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SigLayer {
    UnknownKey,
    Minisign,
    Authenticode,
}

/// License cap injected by SPEC-D04 when licensed.
pub trait LicenseMajorLimit: Send + Sync {
    fn licensed_max_major(&self) -> Option<u32>;
}

/// Trial or unlicensed, and the default until SPEC-D04 is wired.
pub struct NoLicenseLimit;

impl LicenseMajorLimit for NoLicenseLimit {
    fn licensed_max_major(&self) -> Option<u32> {
        None
    }
}

/// `X-Install-Bucket` (DEC-128).
#[must_use]
#[allow(clippy::cast_possible_truncation)] // the remainder is below 100
pub fn install_bucket(install_uuid: &str) -> u8 {
    let mut h = blake3::Hasher::new();
    h.update(b"literaw-bucket-v1");
    h.update(install_uuid.as_bytes());
    let digest = h.finalize();
    let b = digest.as_bytes();
    (u16::from_le_bytes([b[0], b[1]]) % 100) as u8
}
