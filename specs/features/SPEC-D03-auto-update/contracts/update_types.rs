//! DRAFT — SPEC-D03 contract: public API of `literaw-app::update` + IPC payloads (tauri-specta).
//! Copy into crates/literaw-app/src/update/ in T-D03-03/T-D03-06. Names stable once Approved.
//! REQ-D03-01..24; DEC-127..DEC-130.

use serde::{Deserialize, Serialize};
use specta::Type;

/// `updates.channel` (REQ-D03-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Stable,
    Beta,
}

/// Settings owned by D03, persisted by U09 under `updates.*`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    /// Default `true` (07_SEC §5); `false` ⇒ zero network to update hosts (REQ-D03-02).
    pub auto_check: bool,
    pub channel: Channel,
    pub skipped_versions: Vec<String>,
    /// Local only, never transmitted (REQ-D03-04). Not exposed over IPC.
    #[serde(skip_serializing)]
    #[specta(skip)]
    pub install_uuid: String,
    pub last_run_version: Option<String>,
    /// Version the user rolled back from; never re-offered until a higher version exists (DEC-129).
    pub rolled_back_from: Option<String>,
}

/// Bucket sent as `X-Install-Bucket` (DEC-128).
/// `u16::from_le_bytes(blake3("literaw-bucket-v1" ‖ install_uuid)[0..2]) % 100`.
pub fn install_bucket(install_uuid: &str) -> u8 {
    let mut h = blake3::Hasher::new();
    h.update(b"literaw-bucket-v1");
    h.update(install_uuid.as_bytes());
    let d = h.finalize();
    let b = d.as_bytes();
    (u16::from_le_bytes([b[0], b[1]]) % 100) as u8
}

/// Client-side state machine (plan §2.2), emitted as `app://update-state`.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate { checked_at: String },
    Available { version: String, notes: String, size: Option<u64> },
    /// Portable mode: notify only (REQ-D03-18).
    AvailablePortable { version: String, notes: String, download_page: String },
    NeedsLicenseUpgrade { version: String },
    Downloading { version: String, job_id: String },
    Verifying { version: String },
    Ready { version: String },
    /// Export/batch/model jobs running or unsaved sidecar (REQ-D03-12).
    Deferred { version: String, reason: DeferReason, install_when_free: bool },
    Installing { version: String },
    Failed { version: Option<String>, error: UpdateError },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeferReason {
    ExportRunning,
    BatchRunning,
    ModelDownloadRunning,
    UnsavedEdits,
}

/// Maps 1-1 to `common.error.<code>` (DEC-011) via IpcError.
#[derive(Debug, Clone, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(tag = "code", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum UpdateError {
    #[error("network unavailable or disabled")]
    ENetworkOff { reason: NetOffReason },
    #[error("manifest invalid")]
    EUpdateManifest { detail: ManifestProblem },
    #[error("signature verification failed")]
    EUpdateSignature { layer: SigLayer },
    #[error("download failed after retries")]
    EUpdateDownload { attempts: u8 },
    #[error("installer failed")]
    EUpdateInstall { exit_code: Option<i32>, uac_declined: bool },
    #[error("rollback unavailable")]
    EUpdateRollbackUnavailable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NetOffReason { AutoCheckDisabled, AirGapped, Offline, Timeout, Server }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManifestProblem { Schema, ForeignUrl, Size }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SigLayer { UnknownKey, Minisign, Authenticode }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum InstallWhen { Now, AfterJobs, OnExit }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RollbackInfo {
    pub available: bool,
    pub previous_version: Option<String>,
    /// Sidecars written by the current version will open read-only in the previous one (SPEC-P13).
    pub sidecar_warning: bool,
}

/// IPC commands (registered per SPEC-F04; all return Result<_, IpcError>):
///   update_get_state() -> UpdateState
///   update_check(manual: bool) -> UpdateState
///   update_download() -> JobId                       // job kind "update.download" (DEC-030)
///   update_install(when: InstallWhen) -> UpdateState
///   update_skip_version(version: String) -> ()
///   update_set_channel(channel: Channel) -> ()
///   update_rollback_info() -> RollbackInfo
///   update_rollback() -> ()                          // runs installer /P /UPDATE /ROLLBACK, app exits
/// Event: app://update-state (UpdateState)
pub trait UpdateService: Send + Sync {
    fn state(&self) -> UpdateState;
    fn check(&self, manual: bool) -> Result<UpdateState, UpdateError>;
    fn download(&self) -> Result<String, UpdateError>;
    fn install(&self, when: InstallWhen) -> Result<UpdateState, UpdateError>;
    fn rollback_info(&self) -> RollbackInfo;
    fn rollback(&self) -> Result<(), UpdateError>;
}

/// Hook other modules register to run before the installer is launched (REQ-D03-13):
/// P13 flush autosave, F06 stop crash monitor, P01 stop decoder pool.
pub trait BeforeInstallHook: Send + Sync {
    fn name(&self) -> &'static str;
    /// Must complete within 5 s; error ⇒ install aborted, state Failed.
    fn before_install(&self) -> Result<(), String>;
}

/// Hook run once on first launch after a version change (REQ-D03-15).
pub trait VersionChangeHook: Send + Sync {
    fn on_version_change(&self, from: Option<&str>, to: &str) -> Result<(), String>;
}
