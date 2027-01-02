//! Hot GPU switch (`gpu.switch`) and its startup recovery (SPEC-U09, `ipc-settings.md` §3).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use literaw_core::memory::{MachineInfo, MemoryBudget, compute_budget};
use literaw_core::pyramid::level::GpuTier;
use literaw_core::settings::{
    GpuBackend, GpuSettings, PendingSwitch, Settings, SettingsStore, StoreError,
};
use literaw_gpu::adapters::{AdapterEntry, Api, WARP_ID, list_adapters};
use literaw_gpu::develop::{GpuChoice, preview_adapter};
use literaw_gpu::selftest::{SelftestConfig, SelftestError, run_selftest};
use literaw_io::sidecar::SidecarWriter;
use serde_json::json;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, RunEvent, Runtime, Wry};

use crate::commands::onboarding::settings_backend_to_api;
use crate::ipc::ai::{AiActiveAdapter, AiState};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{DegradeReason, DevDegraded, SettingsChanged, emit_checked};
use crate::ipc::gpu::{core_tier, vram_mb};
use crate::ipc::jobs::{JobId, JobKind, JobRegistry};
use crate::ipc::settings::map_store_error;
use crate::ipc::version::{GpuInfo, SessionRegistry};
use crate::session::edit_session::EditSession;

/// Budget of a switch, and again of its rollback (REQ-U09-10, REQ-U09-11).
const SWITCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Share of the switch that may go to saving sidecars.
const SIDECAR_FLUSH: Duration = Duration::from_secs(1);
const FOLLOW_PIPELINE: &str = "follow_pipeline";

const STABLE_STARTUP: Duration = Duration::from_mins(1);

#[derive(Debug, PartialEq, Eq)]
pub enum StartupRecovery {
    Idle,
    Watching(PendingSwitch),
    Reverted,
}

/// Records the launch before GPU initialization, or reverts after two failed starts.
///
/// # Errors
/// Returns a settings error if the recovery decision could not be saved.
pub fn prepare_startup(store: &SettingsStore) -> Result<StartupRecovery, StoreError> {
    if store.get().gpu.pending_switch.is_none() {
        return Ok(StartupRecovery::Idle);
    }

    let mut recovery = StartupRecovery::Idle;
    store.update_internal(|settings| {
        let gpu = &mut settings.gpu;
        let Some(pending) = &mut gpu.pending_switch else {
            return;
        };
        if gpu.adapter == pending.prev_adapter && gpu.backend == pending.prev_backend {
            gpu.pending_switch = None;
        } else if pending.failed_starts >= 2 {
            *gpu = GpuSettings::default();
            recovery = StartupRecovery::Reverted;
        } else {
            pending.failed_starts += 1;
            recovery = StartupRecovery::Watching(pending.clone());
        }
    })?;
    Ok(recovery)
}

/// Clears the launch's marker after 60 seconds or a clean exit.
///
/// # Errors
/// Returns a settings error if clearing the marker could not be saved.
pub fn finish_startup(store: &SettingsStore, pending: &PendingSwitch) -> Result<(), StoreError> {
    store.update_internal(|settings| {
        if settings.gpu.pending_switch.as_ref() == Some(pending) {
            settings.gpu.pending_switch = None;
        }
    })?;
    Ok(())
}

/// Install after the single-instance plugin, before the renderer is initialized.
#[must_use]
pub fn startup_plugin() -> TauriPlugin<Wry> {
    Builder::<_, ()>::new("gpu-startup")
        .setup(|app, _| {
            let store = app.state::<Arc<SettingsStore>>();
            let recovery = prepare_startup(&store).unwrap_or_else(|err| {
                tracing::warn!(error = %err, "GPU startup recovery could not be saved");
                StartupRecovery::Idle
            });
            if recovery == StartupRecovery::Reverted {
                tracing::warn!("restored automatic DX12 selection after two failed starts");
            }
            app.manage(recovery);
            Ok(())
        })
        .on_event(|app, event| {
            if !matches!(event, RunEvent::Ready | RunEvent::Exit) {
                return;
            }
            let StartupRecovery::Watching(pending) = app.state::<StartupRecovery>().inner() else {
                return;
            };
            let store = Arc::clone(app.state::<Arc<SettingsStore>>().inner());
            let pending = pending.clone();
            let finish = move || {
                if let Err(err) = finish_startup(&store, &pending) {
                    tracing::warn!(error = %err, "GPU startup marker could not be cleared");
                }
            };
            if matches!(event, RunEvent::Ready) {
                if let Err(err) = std::thread::Builder::new()
                    .name("gpu-startup".into())
                    .spawn(move || {
                        std::thread::sleep(STABLE_STARTUP);
                        finish();
                    })
                {
                    tracing::warn!(error = %err, "GPU startup timer could not start");
                }
            } else {
                finish();
            }
        })
        .build()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GpuSwitchError {
    #[error("the adapter could not be opened")]
    Unavailable,
    #[error("the GPU device was lost")]
    DeviceLost,
    #[error("the GPU switch ran out of time")]
    Timeout,
}

impl From<GpuSwitchError> for IpcError {
    fn from(err: GpuSwitchError) -> Self {
        Self::new(match err {
            GpuSwitchError::Unavailable => ErrorCode::GpuUnavailable,
            GpuSwitchError::DeviceLost => ErrorCode::GpuDeviceLost,
            GpuSwitchError::Timeout => ErrorCode::Timeout,
        })
    }
}

/// The adapter a switch opened.
#[derive(Clone, Debug)]
pub struct ActivatedGpu {
    /// Resolved id, never `auto`.
    pub adapter_id: String,
    pub backend: GpuBackend,
    pub info: GpuInfo,
    pub vendor_id: u32,
    pub device_id: u32,
    pub integrated: bool,
    pub tier: GpuTier,
}

/// The device side of a switch. Both calls run on their own thread and may outlive `remaining`;
/// a late result is dropped.
pub trait GpuSwitchDriver: Send + Sync + 'static {
    /// The adapter the preview uses for `settings.gpu`; `None` if it renders on the CPU.
    fn detect(&self, gpu: &GpuSettings) -> Option<ActivatedGpu>;

    /// Drops the old context and opens the requested adapter.
    ///
    /// # Errors
    /// The adapter cannot be opened, is lost, or is too slow.
    fn create_context(
        &self,
        adapter_id: &str,
        backend: GpuBackend,
        remaining: Duration,
    ) -> Result<ActivatedGpu, GpuSwitchError>;

    /// Renders an open session again.
    ///
    /// # Errors
    /// The render fails on the new adapter.
    fn rerender_session(
        &self,
        session: &Arc<EditSession>,
        activated: &ActivatedGpu,
        remaining: Duration,
    ) -> Result<(), GpuSwitchError>;
}

/// Proves that the adapter works with the compute self-test.
// shortcut: the app has no shared GPU context yet, so the tested device is dropped and the
// re-render does not run on it; keep the device here when T-P11-21 adds the GPU chain.
struct SelftestDriver;

impl GpuSwitchDriver for SelftestDriver {
    fn detect(&self, gpu: &GpuSettings) -> Option<ActivatedGpu> {
        let (_, found) = preview_adapter(&GpuChoice {
            adapter: gpu.adapter.clone(),
            backend: settings_backend_to_api(gpu.backend),
        })
        .inspect_err(|err| tracing::info!(error = %err, "no GPU for the preview"))
        .ok()?;
        let listed = |id: &str| listed_gpu(id, found.warp, found.backend, &found.adapter_name);
        // A card that is gone falls back to `auto`.
        listed(&gpu.adapter).or_else(|| listed("auto"))
    }

    fn create_context(
        &self,
        adapter_id: &str,
        backend: GpuBackend,
        remaining: Duration,
    ) -> Result<ActivatedGpu, GpuSwitchError> {
        let api = settings_backend_to_api(backend);
        let report = run_selftest(&SelftestConfig {
            adapter: adapter_id.to_owned(),
            backend: api,
            deadline: remaining,
        })
        .map_err(|err| match err {
            SelftestError::GpuUnavailable => GpuSwitchError::Unavailable,
            SelftestError::DeviceLost => GpuSwitchError::DeviceLost,
            SelftestError::Timeout => GpuSwitchError::Timeout,
        })?;
        // The self-test silently falls back to another adapter or backend. Only the default
        // choice (auto + DX12) may do that.
        let is_default = adapter_id == "auto" && backend == GpuBackend::Dx12;
        if report.backend != api && !is_default {
            return Err(GpuSwitchError::Unavailable);
        }
        listed_gpu(
            adapter_id,
            report.warp,
            report.backend,
            &report.adapter_name,
        )
        .ok_or(GpuSwitchError::Unavailable)
    }

    fn rerender_session(
        &self,
        session: &Arc<EditSession>,
        _activated: &ActivatedGpu,
        _remaining: Duration,
    ) -> Result<(), GpuSwitchError> {
        session.request_rerender();
        Ok(())
    }
}

/// The list row of an opened adapter; `adapter_id` may be `auto`.
fn listed_gpu(
    adapter_id: &str,
    warp: bool,
    backend: Api,
    adapter_name: &str,
) -> Option<ActivatedGpu> {
    let entry = list_adapters().iter().find(|e| {
        let opened = if warp {
            e.id == WARP_ID
        } else {
            // The report may cut a long name.
            e.name.trim().starts_with(adapter_name)
        };
        opened && (adapter_id == "auto" || e.id == adapter_id)
    })?;
    let (backend, backend_name) = match backend {
        Api::Dx12 => (GpuBackend::Dx12, "dx12"),
        Api::Vulkan => (GpuBackend::Vulkan, "vulkan"),
        Api::Warp => (GpuBackend::Warp, "warp"),
    };
    Some(ActivatedGpu {
        adapter_id: entry.id.clone(),
        backend,
        info: GpuInfo {
            name: entry.name.clone(),
            vendor: entry.vendor.clone(),
            backend: backend_name.to_owned(),
            vram_mb: vram_mb(entry),
            // shortcut: the self-test does not report it; read it from the shared device.
            f16: false,
        },
        vendor_id: entry.vendor_id,
        device_id: entry.device_id,
        integrated: entry.integrated,
        tier: core_tier(entry.tier),
    })
}

/// Events of a switch besides `job://*`.
pub trait GpuSwitchEventSink: Send + Sync + 'static {
    fn degraded(&self, event: DevDegraded);
    fn settings_changed(&self, event: SettingsChanged);
}

impl<R: Runtime> GpuSwitchEventSink for AppHandle<R> {
    fn degraded(&self, event: DevDegraded) {
        let _ = emit_checked(self, &event);
    }

    fn settings_changed(&self, event: SettingsChanged) {
        let _ = emit_checked(self, &event);
    }
}

/// The GPU in use. `None` until [`GpuSwitchState::detect`] or a switch found one.
pub struct GpuSwitchState {
    driver: Arc<dyn GpuSwitchDriver>,
    adapters: OnceLock<Vec<AdapterEntry>>,
    active: Mutex<Option<(ActivatedGpu, MemoryBudget)>>,
    detected: Once,
    switching: AtomicBool,
    timeout: Duration,
}

impl Default for GpuSwitchState {
    fn default() -> Self {
        Self {
            driver: Arc::new(SelftestDriver),
            adapters: OnceLock::new(),
            active: Mutex::default(),
            detected: Once::new(),
            switching: AtomicBool::new(false),
            timeout: SWITCH_TIMEOUT,
        }
    }
}

impl GpuSwitchState {
    #[must_use]
    pub fn with_driver(
        driver: Arc<dyn GpuSwitchDriver>,
        adapters: Vec<AdapterEntry>,
        active: impl Into<Option<ActivatedGpu>>,
        timeout: Duration,
    ) -> Self {
        let active = active.into().map(|gpu| {
            let budget = budget_for(&gpu, &Settings::default());
            (gpu, budget)
        });
        Self {
            driver,
            adapters: OnceLock::from(adapters),
            active: Mutex::new(active),
            detected: Once::new(),
            switching: AtomicBool::new(false),
            timeout,
        }
    }

    /// Slow on the first call: enumerates the adapters.
    fn adapters(&self) -> &[AdapterEntry] {
        self.adapters.get_or_init(|| list_adapters().to_vec())
    }

    fn active(&self) -> MutexGuard<'_, Option<(ActivatedGpu, MemoryBudget)>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Finds the GPU of the saved settings, once per run; later callers wait for the result. Slow:
    /// enumerates the adapters. A switch that already opened one wins.
    pub fn detect(&self, settings: &Settings) {
        self.detected.call_once(|| {
            if self.active().is_some() {
                return;
            }
            let (driver, gpu) = (Arc::clone(&self.driver), settings.gpu.clone());
            // A driver that hangs or panics must not block the UI bootstrap.
            match within(Instant::now() + self.timeout, move |_| {
                Ok(driver.detect(&gpu))
            }) {
                Ok(Some(gpu)) => {
                    let budget = budget_for(&gpu, settings);
                    self.active().get_or_insert((gpu, budget));
                }
                Ok(None) => {}
                Err(err) => tracing::warn!(error = %err, "GPU detection failed"),
            }
        });
    }

    #[must_use]
    pub fn active_gpu_info(&self) -> Option<GpuInfo> {
        self.active().as_ref().map(|(gpu, _)| gpu.info.clone())
    }

    #[must_use]
    pub fn active_budget(&self) -> Option<MemoryBudget> {
        self.active().as_ref().map(|(_, budget)| *budget)
    }

    #[must_use]
    pub fn is_switching(&self) -> bool {
        self.switching.load(Ordering::Acquire)
    }

    /// Call before starting GPU work.
    ///
    /// # Errors
    /// `E_INVALID_STATE` while a switch runs.
    pub fn check_accepting(&self) -> Result<(), IpcError> {
        if self.is_switching() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        Ok(())
    }
}

/// Holds the "switching" flag, also across a panic.
struct Switching(Arc<GpuSwitchState>);

impl Switching {
    fn begin(state: &Arc<GpuSwitchState>) -> Result<Self, IpcError> {
        if state.switching.swap(true, Ordering::AcqRel) {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        Ok(Self(Arc::clone(state)))
    }
}

impl Drop for Switching {
    fn drop(&mut self) {
        self.0.switching.store(false, Ordering::Release);
    }
}

pub struct SwitchContext {
    pub state: Arc<GpuSwitchState>,
    pub settings: Arc<SettingsStore>,
    pub sessions: SessionRegistry,
    pub writer: Arc<SidecarWriter>,
    pub ai: Option<Arc<AiState>>,
    pub jobs: JobRegistry,
    pub events: Arc<dyn GpuSwitchEventSink>,
}

/// Starts the `gpu.switch` job. Failures of the switch arrive as `job://failed`, after the
/// previous adapter is back. The job is bounded, so `job_cancel` does not stop it.
///
/// # Errors
/// `E_INVALID_ARG{path}` for an unknown or blocked adapter or a backend it does not support,
/// `E_INVALID_STATE` while another switch runs.
pub fn start_switch(
    ctx: SwitchContext,
    adapter_id: String,
    backend: GpuBackend,
) -> Result<JobId, IpcError> {
    check_target(ctx.state.adapters(), &adapter_id, backend)?;
    let switching = Switching::begin(&ctx.state)?;
    let job = ctx.jobs.start(JobKind::GpuSwitch);
    let id = job.id().clone();
    thread::Builder::new()
        .name("gpu-switch".into())
        .spawn(move || {
            let started = Instant::now();
            let result = run_switch(&ctx, &adapter_id, backend);
            drop(switching);
            match result {
                Ok(adapter) => {
                    let ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
                    job.done(json!({ "ms": ms, "adapter": adapter }));
                }
                Err(err) => job.fail(err),
            }
        })
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    Ok(id)
}

fn check_target(
    adapters: &[AdapterEntry],
    adapter_id: &str,
    backend: GpuBackend,
) -> Result<(), IpcError> {
    let api = settings_backend_to_api(backend);
    let usable = |e: &&AdapterEntry| {
        e.blocked_reason.is_none() && (adapter_id == "auto" || e.id == adapter_id)
    };
    let bad = |path: &str| Err(IpcError::new(ErrorCode::InvalidArg).with_param("path", path));
    // auto + DX12 is the default: valid on every machine, it falls back to WARP.
    if adapter_id == "auto" && backend == GpuBackend::Dx12 {
        Ok(())
    } else if !adapters.iter().any(|e| usable(&e)) {
        bad("adapterId")
    } else if !adapters
        .iter()
        .filter(usable)
        .any(|e| e.backends.contains(&api))
    {
        bad("backend")
    } else {
        Ok(())
    }
}

/// The numbered steps are those of `ipc-settings.md` §3.
fn run_switch(
    ctx: &SwitchContext,
    adapter_id: &str,
    backend: GpuBackend,
) -> Result<String, IpcError> {
    let deadline = Instant::now() + ctx.state.timeout;
    let prev = ctx.settings.get().gpu;
    // 1. Marker first, so a crash from here on is recovered at the next start.
    update_settings(ctx, |s| {
        s.gpu.pending_switch = Some(PendingSwitch {
            at_unix: unix_now(),
            prev_adapter: prev.adapter.clone(),
            prev_backend: prev.backend,
            failed_starts: 0,
        });
    })?;
    // 2. A failed save must not block the switch: the edits stay in memory.
    for (_, res) in ctx.writer.flush_all(SIDECAR_FLUSH.min(ctx.state.timeout)) {
        if let Err(err) = res {
            tracing::warn!(error = %err, "sidecar flush before the GPU switch failed");
        }
    }
    // 3. New GPU work is refused by the `Switching` flag.
    let sessions: Vec<Arc<EditSession>> = ctx
        .sessions
        .briefs()
        .iter()
        .filter_map(|b| ctx.sessions.get(&b.session_id).ok())
        .collect();
    for session in &sessions {
        ctx.events.degraded(DevDegraded {
            session_id: session.id().to_owned(),
            reason: DegradeReason::GpuSwitch,
            path: None,
        });
    }
    // 4-7.
    let switched = activate(ctx, adapter_id, backend, deadline, &sessions)
        .map_err(IpcError::from)
        .and_then(|resolved| {
            update_settings(ctx, |s| {
                adapter_id.clone_into(&mut s.gpu.adapter);
                s.gpu.backend = backend;
            })?;
            Ok(resolved)
        });
    if let Err(err) = &switched {
        tracing::warn!(code = err.code.as_str(), "GPU switch failed; rolling back");
        let deadline = Instant::now() + ctx.state.timeout;
        if let Err(err) = activate(ctx, &prev.adapter, prev.backend, deadline, &sessions) {
            tracing::error!(error = %err, "the previous GPU could not be restored");
            *ctx.state.active() = None;
            follow_pipeline(ctx, None);
        }
        if let Err(err) = update_settings(ctx, |s| s.gpu.pending_switch = None) {
            tracing::warn!(code = err.code.as_str(), "GPU switch marker not cleared");
        }
    }
    switched
}

/// Steps 4-6: open the adapter, move budget and AI to it, render the open sessions again.
fn activate(
    ctx: &SwitchContext,
    adapter_id: &str,
    backend: GpuBackend,
    deadline: Instant,
    sessions: &[Arc<EditSession>],
) -> Result<String, GpuSwitchError> {
    let driver = Arc::clone(&ctx.state.driver);
    let id = adapter_id.to_owned();
    let gpu = within(deadline, move |left| {
        driver.create_context(&id, backend, left)
    })?;
    // shortcut: `AtomicLedger` cannot change its budget, so only `active_budget` follows; give
    // the ledger a setter when GPU renders reserve memory from it.
    let budget = budget_for(&gpu, &ctx.settings.get());
    *ctx.state.active() = Some((gpu.clone(), budget));
    follow_pipeline(ctx, Some(&gpu));
    for session in sessions {
        let driver = Arc::clone(&ctx.state.driver);
        let (session, gpu) = (Arc::clone(session), gpu.clone());
        within(deadline, move |left| {
            driver.rerender_session(&session, &gpu, left)
        })?;
    }
    Ok(gpu.adapter_id)
}

/// Runs `step` on its own thread, so a driver that hangs cannot hold the switch past `deadline`.
fn within<T: Send + 'static>(
    deadline: Instant,
    step: impl FnOnce(Duration) -> Result<T, GpuSwitchError> + Send + 'static,
) -> Result<T, GpuSwitchError> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(GpuSwitchError::Timeout);
    }
    let (tx, rx) = sync_channel(1);
    thread::Builder::new()
        .name("gpu-switch-step".into())
        .spawn(move || {
            // The receiver is gone after a timeout.
            let _ = tx.send(step(left));
        })
        .map_err(|_| GpuSwitchError::Unavailable)?;
    rx.recv_timeout(left).unwrap_or_else(|err| {
        Err(match err {
            RecvTimeoutError::Timeout => GpuSwitchError::Timeout,
            // The step panicked.
            RecvTimeoutError::Disconnected => GpuSwitchError::DeviceLost,
        })
    })
}

fn follow_pipeline(ctx: &SwitchContext, gpu: Option<&ActivatedGpu>) {
    if let Some(ai) = &ctx.ai
        && ctx.settings.get().ai.adapter == FOLLOW_PIPELINE
    {
        ai.set_pipeline_adapter(gpu.map(|g| AiActiveAdapter {
            name: g.info.name.clone(),
            vram_mb: g.info.vram_mb,
            integrated: g.integrated,
        }));
    }
}

fn budget_for(gpu: &ActivatedGpu, settings: &Settings) -> MemoryBudget {
    let machine = MachineInfo::detect(gpu.vendor_id, gpu.device_id, gpu.integrated, gpu.tier);
    let max_sessions = u8::try_from(settings.performance.max_sessions).unwrap_or(u8::MAX);
    compute_budget(&machine, 24.0, max_sessions)
}

fn update_settings(
    ctx: &SwitchContext,
    mutate: impl FnOnce(&mut Settings),
) -> Result<(), IpcError> {
    let (_, paths) = ctx
        .settings
        .update_internal(mutate)
        .map_err(map_store_error)?;
    if !paths.is_empty() {
        ctx.events.settings_changed(SettingsChanged { paths });
    }
    Ok(())
}

fn unix_now() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u32::try_from(d.as_secs()).unwrap_or(u32::MAX))
}
