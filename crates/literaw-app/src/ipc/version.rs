//! `apiVersion` handshake and webview resync (SPEC-F04 REQ-F04-13/15/20).

use super::error::{ErrorCode, IpcError};
use super::jobs::{JobBrief, JobRegistry};
use super::retouch_guardrails::GuardSink;
use crate::batch::autosync::AutoSync;
use crate::gpu_switch::GpuSwitchState;
use crate::session::edit_session::EditSession;
use crate::session::thumbnail::PriorityGate;
use literaw_core::compare::{CompareBase, CompareMode};
use literaw_core::memory::MachineInfo;
use literaw_core::pyramid::level::GpuTier;
use literaw_core::settings::SettingsStore;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

/// Semver of the IPC contract. Bump the minor when `ipc-schema.json` gains something, the major
/// on a breaking change (pre-1.0: minor). `UI_API_VERSION` in `client.ts` must match.
pub const API_VERSION: &str = "0.63.0";

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub backend: String,
    pub vram_mb: u32,
    pub f16: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub api_version: String,
    /// Short git sha, `"dev"` outside CI.
    pub build: String,
    pub os: String,
    pub gpu: Option<GpuInfo>,
    pub ai_providers: Vec<String>,
    pub cpu_cores: u32,
    pub ram_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SessionBrief {
    pub session_id: String,
    pub image_id: String,
    pub params_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub open_sessions: Vec<SessionBrief>,
    pub running_jobs: Vec<JobBrief>,
    pub safe_mode: bool,
}

/// Open edit sessions, held by the core so they outlive a webview reload.
#[derive(Clone, Default)]
pub struct SessionRegistry {
    safe_mode: bool,
    open: Arc<Mutex<BTreeMap<String, Arc<EditSession>>>>,
    gate: Arc<PriorityGate>,
    context_io: Arc<Mutex<()>>,
    auto_sync: Arc<OnceLock<Weak<AutoSync>>>,
    guard_sink: Arc<OnceLock<GuardSink>>,
}

impl SessionRegistry {
    #[must_use]
    pub fn new(safe_mode: bool) -> Self {
        Self {
            safe_mode,
            ..Self::default()
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<EditSession>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shared by the renders of every session and the thumbnails.
    #[must_use]
    pub fn gate(&self) -> &Arc<PriorityGate> {
        &self.gate
    }

    pub(crate) fn bind_auto_sync(&self, auto_sync: &Arc<AutoSync>) {
        let _ = self.auto_sync.set(Arc::downgrade(auto_sync));
    }

    /// Where `dev://guard-*` goes; the first one stays.
    pub fn bind_guard_events(&self, sink: GuardSink) {
        let _ = self.guard_sink.set(sink);
    }

    pub(crate) fn guard_sink(&self) -> Option<&GuardSink> {
        self.guard_sink.get()
    }

    pub fn open(&self, mut session: EditSession) {
        session.auto_sync = Arc::clone(&self.auto_sync);
        session.gate = Arc::clone(&self.gate);
        session.guard_sink = Arc::clone(&self.guard_sink);
        self.lock()
            .insert(session.id().to_owned(), Arc::new(session));
    }

    /// # Errors
    /// `E_NOT_FOUND` if no such session is open.
    pub fn get(&self, session_id: &str) -> Result<Arc<EditSession>, IpcError> {
        self.lock()
            .get(session_id)
            .cloned()
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))
    }

    /// Forgets the session, cancels its decode and renders and ends its render thread.
    pub fn close(&self, session_id: &str) {
        let _io = self.context_io();
        if let Some(session) = self.lock().remove(session_id) {
            session.end();
            session.scheduler().cancel_all();
            session.set_compare(CompareMode::Off, CompareBase::Original);
        }
    }

    /// Serializes context read/modify/write with sidecar loading and session removal.
    pub(crate) fn context_io(&self) -> MutexGuard<'_, ()> {
        self.context_io
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn session_for_image(&self, image_id: &str) -> Option<Arc<EditSession>> {
        self.lock()
            .values()
            .find(|session| session.image_id() == image_id)
            .cloned()
    }

    #[must_use]
    pub fn briefs(&self) -> Vec<SessionBrief> {
        self.lock()
            .values()
            .map(|session| SessionBrief {
                session_id: session.id().to_owned(),
                image_id: session.image_id().to_owned(),
                params_version: session.version(),
            })
            .collect()
    }
}

#[must_use]
pub fn app_info_with_gpu(gpu: Option<GpuInfo>) -> AppInfo {
    // Only `ram_total` is read; the GPU arguments do not affect it.
    let ram = MachineInfo::detect(0, 0, true, GpuTier::C).ram_total;
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        api_version: API_VERSION.to_owned(),
        build: option_env!("GITHUB_SHA")
            .and_then(|sha| sha.get(..7))
            .unwrap_or("dev")
            .to_owned(),
        os: std::env::consts::OS.to_owned(),
        gpu,
        // shortcut: no AI runtime in the host yet; fill when `main` creates it.
        ai_providers: Vec::new(),
        cpu_cores: std::thread::available_parallelism()
            .map_or(1, |n| u32::try_from(n.get()).unwrap_or(u32::MAX)),
        ram_mb: u32::try_from(ram >> 20).unwrap_or(u32::MAX),
    }
}

#[must_use]
pub fn app_state(sessions: &SessionRegistry, jobs: &JobRegistry) -> AppState {
    AppState {
        open_sessions: sessions.briefs(),
        running_jobs: jobs.list(),
        safe_mode: sessions.safe_mode,
    }
}

/// Version and machine info, the first call of the UI bootstrap. Waits for the GPU detection that
/// `setup` started.
///
/// # Errors
/// Never fails today; the `IpcError` type fixes the wire contract.
#[tauri::command]
pub async fn app_get_info(
    gpu: tauri::State<'_, Arc<GpuSwitchState>>,
    settings: tauri::State<'_, Arc<SettingsStore>>,
) -> Result<AppInfo, IpcError> {
    let (state, settings) = (Arc::clone(&gpu), settings.get());
    if let Err(err) = tauri::async_runtime::spawn_blocking(move || state.detect(&settings)).await {
        tracing::warn!(error = %err, "GPU detection did not finish");
    }
    Ok(app_info_with_gpu(gpu.active_gpu_info()))
}

/// What the core still holds, for resync after a webview reload.
///
/// # Errors
/// Never fails today; the `IpcError` type fixes the wire contract.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State by value.
pub fn app_get_state(
    sessions: tauri::State<'_, SessionRegistry>,
    jobs: tauri::State<'_, JobRegistry>,
) -> Result<AppState, IpcError> {
    Ok(app_state(&sessions, &jobs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::jobs::{JobEvent, JobEventSink, JobKind};
    use literaw_core::graph::Roi;
    use literaw_core::params::{DevelopParams, ParamStore, SourceKind};

    struct NoopSink;
    impl JobEventSink for NoopSink {
        fn emit(&self, _: JobEvent) {}
    }

    // TC-INT-LOG-003: the next webview bootstrap receives the safe-mode decision.
    #[test]
    fn safe_mode_is_exposed_in_app_state() {
        let sessions = SessionRegistry::new(true);
        let jobs = JobRegistry::with_sink(Arc::new(NoopSink));
        let state = serde_json::to_value(app_state(&sessions, &jobs)).expect("serialize AppState");
        assert_eq!(state["safeMode"], true);
        assert_eq!(state["openSessions"], serde_json::json!([]));
    }

    // TC-INT-IPC-010 (core half): the state a reloaded webview reads is unchanged.
    #[test]
    fn sessions_and_jobs_survive_a_second_read() {
        let sessions = SessionRegistry::default();
        let jobs = JobRegistry::with_sink(Arc::new(NoopSink));
        let view = Roi {
            x: 0,
            y: 0,
            w: 64,
            h: 64,
        };
        let store = ParamStore::new(DevelopParams::default(), SourceKind::Raw);
        let (history, _changes) = std::sync::mpsc::channel();
        sessions.open(EditSession::new(
            "s1",
            "img1",
            store,
            (view, 1),
            history,
            |_| {},
        ));
        let session = sessions.get("s1").expect("open");
        for shadows in 1..=20 {
            session
                .set_params(
                    &serde_json::json!({"tone": {"shadows": shadows}}),
                    None,
                    None,
                )
                .expect("valid patch");
        }
        let job = jobs.start(JobKind::Scan);

        let first = app_state(&sessions, &jobs);
        assert_eq!(first, app_state(&sessions, &jobs));
        assert_eq!(first.open_sessions[0].params_version, 20);
        assert_eq!(first.running_jobs.len(), 1);

        drop(job);
        sessions.close("s1");
        assert!(app_state(&sessions, &jobs).open_sessions.is_empty());
        assert!(sessions.get("s1").is_err());
    }

    #[test]
    fn app_info_reports_contract_version_and_machine() {
        let info = app_info_with_gpu(None);
        assert_eq!(info.api_version, API_VERSION);
        assert!(info.cpu_cores > 0 && info.ram_mb > 0);
    }

    // TC-UNIT-IPC-007 (bump check): the wire surface cannot change silently.
    #[test]
    fn schema_change_requires_api_version_bump() {
        const SNAPSHOT: (&str, u64) = ("0.63.0", 16_857_432_281_124_341_342);
        let schema =
            include_str!("../../../../specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json");
        // FNV-1a, ignoring CR so a Windows checkout hashes the same.
        let hash = schema
            .bytes()
            .filter(|b| *b != b'\r')
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        assert_eq!(
            (API_VERSION, hash),
            SNAPSHOT,
            "ipc-schema.json or API_VERSION changed: bump API_VERSION (REQ-F04-20), then update SNAPSHOT"
        );
        let client = include_str!("../../../../ui/src/lib/ipc/client.ts");
        assert!(
            client.contains(&format!("UI_API_VERSION = \"{API_VERSION}\"")),
            "client.ts UI_API_VERSION must equal API_VERSION"
        );
    }
}
