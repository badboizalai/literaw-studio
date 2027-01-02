//! SPEC-D03 contract (Approved, CHG-0108): public API of `literaw-app::update` + IPC payloads (tauri-specta).
//! Copy into `crates/literaw-app/src/update/` in T-D03-03/T-D03-06.
//! REQ-D03-01..24; DEC-127..DEC-130, DEC-141, DEC-162.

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

/// User-facing settings owned by D03, persisted by U09 in `settings.json` v2 under `updates`
/// (`snake_case` to match `settings.schema.json` and JSON Pointers `/updates/*`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct UpdateSettings {
    /// Default `true` (07_SEC §5); `false` ⇒ zero network to update hosts (REQ-D03-02).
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

/// Local-only machine state persisted at `AppPaths::data_local/updates/state.json`.
/// Never serialized into `settings.json`, never exposed over IPC, and excluded from diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateLocalState {
    /// Random UUID v4 created once; never transmitted (REQ-D03-04, DEC-128).
    pub install_uuid: String,
    pub last_run_version: Option<String>,
    /// Version the user rolled back from; never re-offered until a higher version exists (DEC-129).
    pub rolled_back_from: Option<String>,
    /// Release notes cached on download for the first-launch "What's New" dialog (REQ-D03-15).
    pub whats_new_notes: Option<String>,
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

/// Client-side state machine (plan §2.2), emitted as `app://update-state` (≤ 16 KB, REQ-F04-08).
/// Uses `u32` (never `u64`) per DEC-162 (`tauri-specta` default BigInt Fail).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "app://update-state")]
#[serde(tag = "state", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate { checked_at: String },
    /// `size` in bytes (max 160 MiB per manifest schema, fits in `u32`).
    Available { version: String, notes: String, size: Option<u32> },
    /// Portable mode: notify only (REQ-D03-18).
    AvailablePortable { version: String, notes: String, download_page: String },
    NeedsLicenseUpgrade { version: String },
    /// `job_id` matches the `JobId` (`j_<base32>`) running as `JobKind::Download` (SPEC-F04).
    Downloading { version: String, job_id: String },
    Verifying { version: String },
    Ready { version: String },
    /// Export/batch/model jobs running or unsaved sidecar (REQ-D03-12).
    Deferred { version: String, reason: DeferReason, install_when_free: bool },
    Installing { version: String },
    Failed { version: Option<String>, error: UpdateFailure },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum DeferReason {
    ExportRunning,
    BatchRunning,
    ModelDownloadRunning,
    UnsavedEdits,
}

/// Structured failure detail carried inside `UpdateState::Failed`.
/// On IPC command errors (`Result<_, IpcError>`), maps strictly to the closed `ErrorCode` set of
/// Approved SPEC-F04 (never invents new `ErrorCode` variants):
/// - `NetworkOff { reason }`  → `E_NETWORK_OFF` (`params.reason`)
/// - `Manifest { detail }`    → `E_UPDATE_SIGNATURE` (`params.reason = "manifest_<detail>"`)
/// - `Signature { layer }`    → `E_UPDATE_SIGNATURE` (`params.reason = "<layer>"`)
/// - `Download { attempts }`  → `E_NETWORK_OFF` (`params.reason = "download_failed"`, `attempts`)
/// - `Install { uac_declined: true, .. }`  → `E_PERMISSION` (`params.reason = "uac_declined"`)
/// - `Install { uac_declined: false, exit_code }` → `E_UNKNOWN` (`params.reason = "install_failed"`)
/// - `RollbackUnavailable`    → `E_INVALID_STATE` (`params.reason = "rollback_unavailable"`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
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
    Install { exit_code: Option<i32>, uac_declined: bool },
    #[error("rollback unavailable")]
    RollbackUnavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum NetOffReason { AutoCheckDisabled, AirGapped, Offline, Timeout, Server }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManifestProblem { Schema, ForeignUrl, Size }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SigLayer { UnknownKey, Minisign, Authenticode }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum InstallWhen { Now, AfterJobs, OnExit }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RollbackInfo {
    pub available: bool,
    pub previous_version: Option<String>,
    /// Sidecars written by the current version will open read-only in the previous one (SPEC-P13).
    pub sidecar_warning: bool,
}

/// Optional license cap injected by SPEC-D04 when licensed; defaults to `None` (trial/unlicensed).
pub trait LicenseMajorLimit: Send + Sync {
    fn licensed_max_major(&self) -> Option<u32>;
}

/// IPC commands (registered per SPEC-F04 in `ipc/mod.rs`, `build.rs`, `capabilities/main.json`;
/// all wrapped in `ipc_guard`, returning `Result<_, IpcError>`):
///   update_get_state() -> UpdateState
///   update_check(manual: bool) -> UpdateState
///   update_download() -> JobId                       // uses `JobKind::Download` ("download")
///   update_install(when: InstallWhen) -> UpdateState
///   update_skip_version(version: String) -> ()
///   update_set_channel(channel: Channel) -> ()
///   update_rollback_info() -> RollbackInfo
///   update_rollback() -> ()                          // runs installer /P /UPDATE /ROLLBACK, app exits
/// Event: app://update-state (UpdateState; registered in REGISTERED_EVENT_NAMES & event_size.rs)
pub trait UpdateService: Send + Sync {
    fn state(&self) -> UpdateState;
    fn check(&self, manual: bool) -> Result<UpdateState, UpdateFailure>;
    fn download(&self) -> Result<String, UpdateFailure>;
    fn install(&self, when: InstallWhen) -> Result<UpdateState, UpdateFailure>;
    fn rollback_info(&self) -> RollbackInfo;
    fn rollback(&self) -> Result<(), UpdateFailure>;
}

/// Hook other modules register to run before the installer is launched (REQ-D03-13):
/// P13 flush `SidecarWriter`, F06 stop `--crash-monitor`, U02/P01 stop `--thumb-decoder` pool.
pub trait BeforeInstallHook: Send + Sync {
    fn name(&self) -> &'static str;
    /// Must complete within 5 s; error ⇒ install aborted, state Failed.
    fn before_install(&self) -> Result<(), String>;
}

/// Hook run once on first launch after a version change (REQ-D03-15).
pub trait VersionChangeHook: Send + Sync {
    fn on_version_change(&self, from: Option<&str>, to: &str) -> Result<(), String>;
}
