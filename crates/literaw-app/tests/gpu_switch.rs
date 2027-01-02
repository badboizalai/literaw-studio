//! SPEC-U09 T-U09-07 integration tests: hot GPU switch (`gpu.switch`), rollback,
//! AI `follow_pipeline`, and startup recovery (TC-INT-SET-003, TC-INT-SET-004, TC-INT-SET-005).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, PoisonError};
use std::time::{Duration, Instant};

use literaw_ai::registry::Policy;
use literaw_ai::runtime::{BuildProfile, Date};
use literaw_app::gpu_switch::{
    ActivatedGpu, GpuSwitchDriver, GpuSwitchError, GpuSwitchEventSink, GpuSwitchState,
    StartupRecovery, SwitchContext, finish_startup, prepare_startup, start_switch,
};
use literaw_app::ipc::ai::{AiConfig, AiEvent, AiEventSink, AiState};
use literaw_app::ipc::error::{ErrorCode, ParamValue};
use literaw_app::ipc::events::{DegradeReason, DevDegraded, SettingsChanged};
use literaw_app::ipc::jobs::{JobDone, JobEvent, JobEventSink, JobFailed, JobId, JobRegistry};
use literaw_app::ipc::version::{GpuInfo, SessionRegistry, app_info_with_gpu};
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::Roi;
use literaw_core::params::SourceKind;
use literaw_core::pyramid::level::GpuTier as CoreTier;
use literaw_core::settings::{GpuBackend, GpuSettings, PendingSwitch, SettingsStore};
use literaw_gpu::adapters::{AdapterEntry, Api, Tier, WARP_ID};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use serde_json::json;
use tauri::WebviewWindowBuilder;
use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tempfile::TempDir;

const IGPU_ID: &str = "8086:1234:0";
const DGPU_ID: &str = "10de:2504:0";
const BLOCKED_ID: &str = "1002:67df:0";

fn mock_adapters() -> Vec<AdapterEntry> {
    vec![
        AdapterEntry {
            id: IGPU_ID.into(),
            name: "Intel Iris Xe Graphics".into(),
            vendor: "Intel".into(),
            vendor_id: 0x8086,
            device_id: 0x1234,
            integrated: true,
            backends: vec![Api::Dx12, Api::Vulkan],
            tier: Tier::B,
            driver_version: Some("31.0.101.5000".into()),
            blocked_reason: None,
        },
        AdapterEntry {
            id: DGPU_ID.into(),
            name: "NVIDIA GeForce RTX 3060".into(),
            vendor: "NVIDIA".into(),
            vendor_id: 0x10DE,
            device_id: 0x2504,
            integrated: false,
            backends: vec![Api::Dx12, Api::Vulkan],
            tier: Tier::A,
            driver_version: Some("560.94".into()),
            blocked_reason: None,
        },
        AdapterEntry {
            id: BLOCKED_ID.into(),
            name: "AMD Radeon RX 480 (Old Driver)".into(),
            vendor: "AMD".into(),
            vendor_id: 0x1002,
            device_id: 0x67DF,
            integrated: false,
            backends: vec![Api::Dx12],
            tier: Tier::C,
            driver_version: Some("19.1.1".into()),
            blocked_reason: Some("common.settings.gpu.blocked.old_driver".into()),
        },
        AdapterEntry {
            id: WARP_ID.into(),
            name: "Microsoft Basic Render Driver (WARP)".into(),
            vendor: "Microsoft".into(),
            vendor_id: 0x1414,
            device_id: 0,
            integrated: true,
            backends: vec![Api::Warp],
            tier: Tier::C,
            driver_version: None,
            blocked_reason: None,
        },
    ]
}

fn activated_for(adapter_id: &str, backend: GpuBackend) -> ActivatedGpu {
    let resolved = if adapter_id == "auto" {
        if backend == GpuBackend::Warp {
            WARP_ID
        } else {
            DGPU_ID
        }
    } else {
        adapter_id
    };
    let entry = mock_adapters()
        .into_iter()
        .find(|e| e.id == resolved)
        .expect("adapter in mock table");
    let backend_name = match backend {
        GpuBackend::Dx12 => "dx12",
        GpuBackend::Vulkan => "vulkan",
        GpuBackend::Warp => "warp",
    };
    let (vram_mb, core_tier) = match entry.tier {
        Tier::A => (12_288, CoreTier::A),
        Tier::B => (4_096, CoreTier::B),
        Tier::C => (0, CoreTier::C),
    };
    ActivatedGpu {
        adapter_id: entry.id,
        backend,
        info: GpuInfo {
            name: entry.name,
            vendor: entry.vendor,
            backend: backend_name.into(),
            vram_mb,
            f16: true,
        },
        vendor_id: entry.vendor_id,
        device_id: entry.device_id,
        integrated: entry.integrated,
        tier: core_tier,
    }
}

#[derive(Default)]
struct EventRecorder {
    jobs: Mutex<Vec<JobEvent>>,
    degraded: Mutex<Vec<DevDegraded>>,
    settings_changed: Mutex<Vec<SettingsChanged>>,
}

impl JobEventSink for EventRecorder {
    fn emit(&self, event: JobEvent) {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

impl AiEventSink for EventRecorder {
    fn emit(&self, _event: AiEvent) {}
}

impl GpuSwitchEventSink for EventRecorder {
    fn degraded(&self, event: DevDegraded) {
        self.degraded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    fn settings_changed(&self, event: SettingsChanged) {
        self.settings_changed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

impl EventRecorder {
    fn wait_done(&self, id: &JobId) -> JobDone {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let events = self.jobs.lock().unwrap();
            if let Some(done) = events.iter().find_map(|e| match e {
                JobEvent::Done(d) if d.job_id == *id => Some(d.clone()),
                _ => None,
            }) {
                return done;
            }
            if let Some(failed) = events.iter().find_map(|e| match e {
                JobEvent::Failed(f) if f.job_id == *id => Some(f.clone()),
                _ => None,
            }) {
                panic!("expected job://done, got job://failed: {failed:?}");
            }
            drop(events);
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for job://done");
    }

    fn wait_failed(&self, id: &JobId) -> JobFailed {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let events = self.jobs.lock().unwrap();
            if let Some(failed) = events.iter().find_map(|e| match e {
                JobEvent::Failed(f) if f.job_id == *id => Some(f.clone()),
                _ => None,
            }) {
                return failed;
            }
            if let Some(done) = events.iter().find_map(|e| match e {
                JobEvent::Done(d) if d.job_id == *id => Some(d.clone()),
                _ => None,
            }) {
                panic!("expected job://failed, got job://done: {done:?}");
            }
            drop(events);
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for job://failed");
    }

    fn saw_paused(&self) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, JobEvent::Paused(_)))
    }
}

struct MockDriver {
    fail_create: Mutex<Option<(String, GpuSwitchError)>>,
    fail_rerender_for: Mutex<Option<(String, GpuSwitchError)>>,
    delay_create: Mutex<Option<(String, Duration)>>,
    gate_barrier: Mutex<Option<Arc<Barrier>>>,
    rerender_count: AtomicUsize,
    detect_count: AtomicUsize,
    rolled_back_before_failed: AtomicBool,
}

impl Default for MockDriver {
    fn default() -> Self {
        Self {
            fail_create: Mutex::default(),
            fail_rerender_for: Mutex::default(),
            delay_create: Mutex::default(),
            gate_barrier: Mutex::default(),
            rerender_count: AtomicUsize::new(0),
            detect_count: AtomicUsize::new(0),
            rolled_back_before_failed: AtomicBool::new(false),
        }
    }
}

impl GpuSwitchDriver for MockDriver {
    fn detect(&self, gpu: &GpuSettings) -> Option<ActivatedGpu> {
        self.detect_count.fetch_add(1, Ordering::SeqCst);
        (gpu.adapter != "auto").then(|| activated_for(&gpu.adapter, gpu.backend))
    }

    fn create_context(
        &self,
        adapter_id: &str,
        backend: GpuBackend,
        _remaining: Duration,
    ) -> Result<ActivatedGpu, GpuSwitchError> {
        if let Some(barrier) = self.gate_barrier.lock().unwrap().clone() {
            barrier.wait();
            barrier.wait();
        }

        // Bound first: the lock must not be held while this adapter stalls.
        let delay = self.delay_create.lock().unwrap().clone();
        if let Some((target, delay)) = delay
            && target == adapter_id
        {
            std::thread::sleep(delay);
        }

        if let Some((target, err)) = self.fail_create.lock().unwrap().clone()
            && target == adapter_id
        {
            return Err(err);
        }

        let activated = activated_for(adapter_id, backend);
        if adapter_id == IGPU_ID {
            self.rolled_back_before_failed.store(true, Ordering::SeqCst);
        }
        Ok(activated)
    }

    fn rerender_session(
        &self,
        session: &Arc<EditSession>,
        activated: &ActivatedGpu,
        _remaining: Duration,
    ) -> Result<(), GpuSwitchError> {
        if let Some((target, err)) = self.fail_rerender_for.lock().unwrap().clone()
            && target == activated.adapter_id
        {
            return Err(err);
        }
        session.request_rerender();
        self.rerender_count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn make_ai(dir: &TempDir, events: Arc<EventRecorder>) -> Arc<AiState> {
    let lock = serde_json::to_vec(&json!({
        "schema_version": 1,
        "generated_by": "test",
        "models": []
    }))
    .unwrap();
    let cfg = AiConfig {
        data_dir: dir.path().join("data"),
        bundled_dir: dir.path().join("bundled"),
        policy: Policy {
            profile: BuildProfile::Release,
            dev_models: false,
            app_version: "0.1.0".into(),
            bundled_lock: lock,
            pubkeys: Vec::new(),
            today: || "2026-12-30".parse::<Date>(),
        },
        base_url: "https://example.invalid".into(),
        backoff: [Duration::from_millis(1); 3],
    };
    Arc::new(AiState::new(cfg, events).unwrap())
}

fn open_session_with_30_edits(
    dir: &TempDir,
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
) -> (Arc<EditSession>, PathBuf) {
    let image = dir.path().join("portrait_24mp.arw");
    fs::write(&image, b"synthetic-24mp-raw-header").unwrap();
    let req = OpenRequest {
        session_id: "sess-1".into(),
        image_id: "img-24mp".into(),
        image: &image,
        source: SourceInfo {
            filename: "portrait_24mp.arw".into(),
            kind: SourceKind::Raw,
            size: 25,
            fast_hash: "blake3:0123456789abcdef".into(),
            camera: None,
            orientation: None,
            extra: serde_json::Map::new(),
        },
        view: (
            Roi {
                x: 0,
                y: 0,
                w: 1500,
                h: 1000,
            },
            2,
        ),
        stamp: "20261230T090000",
    };
    open_session(sessions, writer, req, |_| {}, |_| {}, |_| {}).unwrap();
    let session = sessions.get("sess-1").unwrap();
    // Apply 30 distinct non-coalescing edits (AC-U09-08).
    for i in 1..=30_i32 {
        session
            .set_params(
                &json!({ "tone": { "shadows": i } }),
                Some(format!("edit-{i}")),
                Some(format!("key-{i}")),
            )
            .unwrap();
    }
    (session, image)
}

fn base_store(dir: &TempDir, initial_adapter: &str, ai_adapter: &str) -> Arc<SettingsStore> {
    let store = Arc::new(SettingsStore::load(dir.path().join("settings.json")));
    store
        .update_internal(|s| {
            s.gpu.adapter = initial_adapter.into();
            s.gpu.backend = GpuBackend::Dx12;
            s.gpu.pending_switch = None;
            s.ai.adapter = ai_adapter.into();
        })
        .unwrap();
    store
}

// TC-INT-SET-003
#[test]
fn hot_switch_preserves_30_edits_history_flushes_sidecar_updates_info_and_ai() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, IGPU_ID, "follow_pipeline");
    let events = Arc::new(EventRecorder::default());
    let jobs = JobRegistry::with_sink(events.clone());
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let ai = make_ai(&dir, events.clone());
    let driver = Arc::new(MockDriver::default());

    let (session, image_path) = open_session_with_30_edits(&dir, &sessions, &writer);
    let before_params = session.params();
    assert_eq!(before_params.params_version, 30);

    let initial = activated_for(IGPU_ID, GpuBackend::Dx12);
    let state = Arc::new(GpuSwitchState::with_driver(
        driver.clone(),
        mock_adapters(),
        initial.clone(),
        Duration::from_secs(5),
    ));
    let before_info = app_info_with_gpu(state.active_gpu_info());
    assert_eq!(before_info.gpu.as_ref().unwrap().name, initial.info.name);
    let before_budget = state.active_budget().unwrap();

    let job_id = start_switch(
        SwitchContext {
            state: state.clone(),
            settings: settings.clone(),
            sessions: sessions.clone(),
            writer: writer.clone(),
            ai: Some(ai.clone()),
            jobs: jobs.clone(),
            events: events.clone(),
        },
        DGPU_ID.into(),
        GpuBackend::Dx12,
    )
    .unwrap();

    let done = events.wait_done(&job_id);
    assert_eq!(done.summary["adapter"], DGPU_ID);
    assert!(done.summary["ms"].is_u64());
    assert!(!events.saw_paused(), "must never emit job://paused");

    // 1. `app_get_info.gpu` changed to discrete GPU.
    let after_info = app_info_with_gpu(state.active_gpu_info());
    let gpu = after_info.gpu.expect("active gpu after switch");
    assert_eq!(gpu.name, "NVIDIA GeForce RTX 3060");
    assert_eq!(gpu.vendor, "NVIDIA");
    assert_eq!(gpu.backend, "dx12");

    // 2. Settings committed with `pending_switch` kept until a subsequent stable launch.
    let saved = settings.get();
    assert_eq!(saved.gpu.adapter, DGPU_ID);
    assert_eq!(saved.gpu.backend, GpuBackend::Dx12);
    let pending = saved
        .gpu
        .pending_switch
        .expect("pending_switch kept after switch");
    assert_eq!(pending.prev_adapter, IGPU_ID);
    assert_eq!(pending.prev_backend, GpuBackend::Dx12);
    assert_eq!(pending.failed_starts, 0);

    // 3. Params (30 edits) and sidecar on disk intact (no edits lost).
    assert_eq!(session.params().params_version, 30);
    assert_eq!(session.params().params.0["tone"]["shadows"], 30);
    let sidecar_bytes = fs::read_to_string(sidecar_path(&image_path)).unwrap();
    let sidecar_json: serde_json::Value = serde_json::from_str(&sidecar_bytes).unwrap();
    assert_eq!(sidecar_json["params"]["tone"]["shadows"], 30);

    // 4. `dev://degraded{reason: 'gpu_switch'}` emitted for open session.
    let degraded = events.degraded.lock().unwrap();
    assert_eq!(degraded.len(), 1);
    assert_eq!(degraded[0].session_id, "sess-1");
    assert_eq!(degraded[0].reason, DegradeReason::GpuSwitch);

    // 5. Session re-rendered on new adapter.
    assert_eq!(driver.rerender_count.load(Ordering::SeqCst), 1);

    // 6. MemoryBudget recalculated for the new tier.
    let after_budget = state.active_budget().unwrap();
    assert!(after_budget.vram_preview >= before_budget.vram_preview);

    // 7. AI in `follow_pipeline` switched to the new pipeline adapter.
    // `provider` stays empty: no inference service runs in the app yet.
    let ai_adapter = ai.runtime().adapter.expect("AI adapter after switch");
    assert_eq!(ai_adapter.name, "NVIDIA GeForce RTX 3060");
    assert!(!ai_adapter.integrated);

    // 8. `settings://changed` emitted for `/gpu/*`.
    let changed = events.settings_changed.lock().unwrap();
    assert!(
        changed
            .iter()
            .any(|ev| ev.paths.iter().any(|p| p == "/gpu/adapter")),
        "expected /gpu/adapter in settings://changed, got {changed:?}"
    );
}

// TC-INT-SET-003
#[test]
fn explicit_ai_adapter_does_not_follow_pipeline_switch() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, IGPU_ID, IGPU_ID);
    let events = Arc::new(EventRecorder::default());
    let jobs = JobRegistry::with_sink(events.clone());
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let ai = make_ai(&dir, events.clone());
    let driver = Arc::new(MockDriver::default());
    let state = Arc::new(GpuSwitchState::with_driver(
        driver,
        mock_adapters(),
        activated_for(IGPU_ID, GpuBackend::Dx12),
        Duration::from_secs(5),
    ));

    let job_id = start_switch(
        SwitchContext {
            state,
            settings,
            sessions,
            writer,
            ai: Some(ai.clone()),
            jobs,
            events: events.clone(),
        },
        DGPU_ID.into(),
        GpuBackend::Dx12,
    )
    .unwrap();

    events.wait_done(&job_id);
    assert!(ai.runtime().adapter.is_none());
}

// TC-INT-SET-003
#[test]
fn validation_rejects_unknown_blocked_unsupported_and_concurrent_switch() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, IGPU_ID, "follow_pipeline");
    let events = Arc::new(EventRecorder::default());
    let jobs = JobRegistry::with_sink(events.clone());
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let driver = Arc::new(MockDriver::default());
    let state = Arc::new(GpuSwitchState::with_driver(
        driver.clone(),
        mock_adapters(),
        activated_for(IGPU_ID, GpuBackend::Dx12),
        Duration::from_secs(5),
    ));

    let mk_ctx = || SwitchContext {
        state: state.clone(),
        settings: settings.clone(),
        sessions: sessions.clone(),
        writer: writer.clone(),
        ai: None,
        jobs: jobs.clone(),
        events: events.clone(),
    };

    // Unknown adapter -> E_INVALID_ARG{path: "adapterId"}
    let err = start_switch(mk_ctx(), "9999:9999:0".into(), GpuBackend::Dx12).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(
        err.params.as_ref().and_then(|p| p.get("path")),
        Some(&ParamValue::Str("adapterId".into()))
    );

    // Blocked adapter -> E_INVALID_ARG{path: "adapterId"}
    let err = start_switch(mk_ctx(), BLOCKED_ID.into(), GpuBackend::Dx12).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(
        err.params.as_ref().and_then(|p| p.get("path")),
        Some(&ParamValue::Str("adapterId".into()))
    );

    // Unsupported backend for adapter -> E_INVALID_ARG{path: "backend"}
    let err = start_switch(mk_ctx(), DGPU_ID.into(), GpuBackend::Warp).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(
        err.params.as_ref().and_then(|p| p.get("path")),
        Some(&ParamValue::Str("backend".into()))
    );

    // Pause mid-switch to verify concurrent switch rejection and GPU work gate blocking.
    let barrier = Arc::new(Barrier::new(2));
    *driver.gate_barrier.lock().unwrap() = Some(barrier.clone());

    let job_id = start_switch(mk_ctx(), DGPU_ID.into(), GpuBackend::Dx12).unwrap();
    // Wait until the background switch reaches step 4 (inside exclusive GPU gate).
    barrier.wait();

    assert!(state.is_switching());
    assert_eq!(
        state.check_accepting().unwrap_err().code,
        ErrorCode::InvalidState,
        "new GPU work must be refused while switching"
    );
    let concurrent = start_switch(mk_ctx(), WARP_ID.into(), GpuBackend::Warp).unwrap_err();
    assert_eq!(concurrent.code, ErrorCode::InvalidState);

    // Release switch thread and wait for completion.
    barrier.wait();
    events.wait_done(&job_id);
    assert!(!state.is_switching());
    assert!(state.check_accepting().is_ok());
}

// TC-INT-SET-004
#[test]
fn failed_adapter_init_rolls_back_before_job_failed_and_keeps_settings() {
    for (err_kind, expected_code) in [
        (GpuSwitchError::Unavailable, ErrorCode::GpuUnavailable),
        (GpuSwitchError::DeviceLost, ErrorCode::GpuDeviceLost),
    ] {
        let dir = TempDir::new().unwrap();
        let settings = base_store(&dir, IGPU_ID, "follow_pipeline");
        let events = Arc::new(EventRecorder::default());
        let jobs = JobRegistry::with_sink(events.clone());
        let sessions = SessionRegistry::default();
        let writer = Arc::new(SidecarWriter::start());
        let ai = make_ai(&dir, events.clone());
        let driver = Arc::new(MockDriver::default());
        *driver.fail_create.lock().unwrap() = Some((DGPU_ID.into(), err_kind));

        let (session, _) = open_session_with_30_edits(&dir, &sessions, &writer);
        let state = Arc::new(GpuSwitchState::with_driver(
            driver.clone(),
            mock_adapters(),
            activated_for(IGPU_ID, GpuBackend::Dx12),
            Duration::from_secs(5),
        ));

        let job_id = start_switch(
            SwitchContext {
                state: state.clone(),
                settings: settings.clone(),
                sessions: sessions.clone(),
                writer: writer.clone(),
                ai: Some(ai.clone()),
                jobs: jobs.clone(),
                events: events.clone(),
            },
            DGPU_ID.into(),
            GpuBackend::Dx12,
        )
        .unwrap();

        let failed = events.wait_failed(&job_id);
        assert_eq!(failed.error.code, expected_code);
        assert!(
            driver.rolled_back_before_failed.load(Ordering::SeqCst),
            "rollback must finish before job://failed is emitted"
        );

        // Settings untouched and `pending_switch` cleared.
        let saved = settings.get();
        assert_eq!(saved.gpu.adapter, IGPU_ID);
        assert_eq!(saved.gpu.backend, GpuBackend::Dx12);
        assert_eq!(saved.gpu.pending_switch, None);

        // Active GPU and open session remain intact on previous adapter.
        assert_eq!(
            state.active_gpu_info().unwrap().name,
            "Intel Iris Xe Graphics"
        );
        assert_eq!(session.params().params_version, 30);
        assert_eq!(driver.rerender_count.load(Ordering::SeqCst), 1);
    }
}

// TC-INT-SET-004
#[test]
fn timeout_exceeding_budget_rolls_back_and_emits_e_timeout() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, IGPU_ID, "follow_pipeline");
    let events = Arc::new(EventRecorder::default());
    let jobs = JobRegistry::with_sink(events.clone());
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let driver = Arc::new(MockDriver::default());
    // Simulate a driver stall longer than the switch timeout (short budget in test).
    *driver.delay_create.lock().unwrap() = Some((DGPU_ID.into(), Duration::from_secs(3)));

    let state = Arc::new(GpuSwitchState::with_driver(
        driver.clone(),
        mock_adapters(),
        activated_for(IGPU_ID, GpuBackend::Dx12),
        Duration::from_millis(300),
    ));

    let started = Instant::now();
    let job_id = start_switch(
        SwitchContext {
            state: state.clone(),
            settings: settings.clone(),
            sessions,
            writer,
            ai: None,
            jobs,
            events: events.clone(),
        },
        DGPU_ID.into(),
        GpuBackend::Dx12,
    )
    .unwrap();

    let failed = events.wait_failed(&job_id);
    assert_eq!(failed.error.code, ErrorCode::Timeout);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "timeout + rollback must not wait on stalled adapter"
    );
    assert!(driver.rolled_back_before_failed.load(Ordering::SeqCst));
    assert_eq!(settings.get().gpu.adapter, IGPU_ID);
    assert_eq!(settings.get().gpu.pending_switch, None);
    assert!(!state.is_switching());
}

// TC-INT-SET-004
#[test]
fn rerender_failure_after_device_creation_rolls_back_gpu_and_ai() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, IGPU_ID, "follow_pipeline");
    let events = Arc::new(EventRecorder::default());
    let jobs = JobRegistry::with_sink(events.clone());
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let ai = make_ai(&dir, events.clone());
    let driver = Arc::new(MockDriver::default());
    *driver.fail_rerender_for.lock().unwrap() = Some((DGPU_ID.into(), GpuSwitchError::DeviceLost));

    let (_session, _) = open_session_with_30_edits(&dir, &sessions, &writer);
    let state = Arc::new(GpuSwitchState::with_driver(
        driver.clone(),
        mock_adapters(),
        activated_for(IGPU_ID, GpuBackend::Dx12),
        Duration::from_secs(5),
    ));

    let job_id = start_switch(
        SwitchContext {
            state: state.clone(),
            settings: settings.clone(),
            sessions,
            writer,
            ai: Some(ai.clone()),
            jobs,
            events: events.clone(),
        },
        DGPU_ID.into(),
        GpuBackend::Dx12,
    )
    .unwrap();

    let failed = events.wait_failed(&job_id);
    assert_eq!(failed.error.code, ErrorCode::GpuDeviceLost);
    assert_eq!(settings.get().gpu.adapter, IGPU_ID);
    assert_eq!(settings.get().gpu.pending_switch, None);
    assert_eq!(
        state.active_gpu_info().unwrap().name,
        "Intel Iris Xe Graphics"
    );
    // AI was restored back to iGPU after step 6 failed.
    assert_eq!(
        ai.runtime().adapter.as_ref().map(|a| a.name.as_str()),
        Some("Intel Iris Xe Graphics")
    );
}

// TC-INT-SET-003: without a switch, `app_get_info` names the GPU the preview renders on.
#[test]
fn app_get_info_reports_the_gpu_before_any_switch() {
    for (adapter, expected) in [
        (DGPU_ID, json!("NVIDIA GeForce RTX 3060")),
        ("auto", json!(null)),
    ] {
        let dir = TempDir::new().unwrap();
        let driver = Arc::new(MockDriver::default());
        let app = mock_builder()
            .manage(Arc::new(GpuSwitchState::with_driver(
                driver.clone(),
                mock_adapters(),
                None,
                Duration::from_secs(5),
            )))
            .manage(base_store(&dir, adapter, "follow_pipeline"))
            .invoke_handler(tauri::generate_handler![
                literaw_app::ipc::version::app_get_info
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let view = WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        for _ in 0..2 {
            let info: serde_json::Value = get_ipc_response(
                &view,
                InvokeRequest {
                    cmd: "app_get_info".into(),
                    callback: CallbackFn(0),
                    error: CallbackFn(1),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::default(),
                    headers: HeaderMap::default(),
                    invoke_key: INVOKE_KEY.into(),
                },
            )
            .unwrap()
            .deserialize()
            .unwrap();
            assert_eq!(info["gpu"]["name"], expected);
        }
        assert_eq!(driver.detect_count.load(Ordering::SeqCst), 1);
    }
}

// TC-INT-SET-003: the production driver on whatever adapter this machine has, if any.
#[test]
fn default_driver_reports_a_listed_adapter_or_leaves_settings_alone() {
    let dir = TempDir::new().unwrap();
    let settings = base_store(&dir, "auto", "follow_pipeline");
    let events = Arc::new(EventRecorder::default());
    let state = Arc::new(GpuSwitchState::default());
    assert!(state.active_gpu_info().is_none());

    start_switch(
        SwitchContext {
            state: state.clone(),
            settings: settings.clone(),
            sessions: SessionRegistry::default(),
            writer: Arc::new(SidecarWriter::start()),
            ai: None,
            jobs: JobRegistry::with_sink(events.clone()),
            events: events.clone(),
        },
        "auto".into(),
        GpuBackend::Dx12,
    )
    .unwrap();

    let deadline = Instant::now() + Duration::from_secs(20);
    let terminal = loop {
        let found = events.jobs.lock().unwrap().iter().find_map(|e| match e {
            JobEvent::Done(d) => Some(Ok(d.summary["adapter"].clone())),
            JobEvent::Failed(f) => Some(Err(f.error.code)),
            _ => None,
        });
        if let Some(found) = found {
            break found;
        }
        assert!(Instant::now() < deadline, "no terminal event");
        std::thread::sleep(Duration::from_millis(10));
    };
    println!(
        "terminal: {terminal:?}, active: {:?}",
        state.active_gpu_info()
    );
    match terminal {
        Ok(adapter) => {
            let entry = literaw_gpu::adapters::list_adapters()
                .iter()
                .find(|e| adapter == e.id.as_str())
                .expect("listed adapter");
            assert_eq!(state.active_gpu_info().unwrap().name, entry.name);
        }
        Err(_) => assert_eq!(settings.get().gpu.pending_switch, None),
    }
    assert_eq!(settings.get().gpu.adapter, "auto");
}

fn switched_settings(dir: &TempDir, committed: bool) -> SettingsStore {
    let store = SettingsStore::load(dir.path().join("settings.json"));
    store
        .update_internal(|settings| {
            settings.gpu.adapter = IGPU_ID.into();
            settings.gpu.backend = if committed {
                GpuBackend::Vulkan
            } else {
                GpuBackend::Dx12
            };
            settings.gpu.pending_switch = Some(PendingSwitch {
                at_unix: 1,
                prev_adapter: IGPU_ID.into(),
                prev_backend: GpuBackend::Dx12,
                failed_starts: 0,
            });
        })
        .unwrap();
    store
}

// TC-INT-SET-005
#[test]
fn third_launch_after_two_failed_starts_restores_auto_dx12() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("settings.json");
    switched_settings(&dir, true);

    for expected in 1..=2 {
        let store = SettingsStore::load(&path);
        let StartupRecovery::Watching(pending) = prepare_startup(&store).unwrap() else {
            panic!("the first two attempts must continue with the selected GPU");
        };
        assert_eq!(pending.failed_starts, expected);
        let gpu = SettingsStore::load(&path).get().gpu;
        assert_eq!(gpu.adapter, IGPU_ID);
        assert_eq!(gpu.backend, GpuBackend::Vulkan);
        assert_eq!(gpu.pending_switch, Some(pending));
        // Dropping the process's store without finishing simulates an early crash.
    }

    assert_eq!(
        prepare_startup(&SettingsStore::load(&path)).unwrap(),
        StartupRecovery::Reverted
    );
    let store = SettingsStore::load(&path);
    assert_eq!(store.get().gpu, GpuSettings::default());
    assert_eq!(prepare_startup(&store).unwrap(), StartupRecovery::Idle);
}

// TC-INT-SET-005
#[test]
fn interrupted_switch_keeps_the_previous_selection() {
    let dir = TempDir::new().unwrap();
    let store = switched_settings(&dir, false);
    assert_eq!(prepare_startup(&store).unwrap(), StartupRecovery::Idle);
    let gpu = SettingsStore::load(dir.path().join("settings.json"))
        .get()
        .gpu;
    assert_eq!(gpu.adapter, IGPU_ID);
    assert_eq!(gpu.backend, GpuBackend::Dx12);
    assert_eq!(gpu.pending_switch, None);
}

// TC-INT-SET-005
#[test]
fn completed_startup_clears_the_marker_but_leaves_a_later_switch_alone() {
    let dir = TempDir::new().unwrap();
    let store = switched_settings(&dir, true);
    let StartupRecovery::Watching(pending) = prepare_startup(&store).unwrap() else {
        panic!("startup must track the saved switch");
    };
    finish_startup(&store, &pending).unwrap();

    let path = dir.path().join("settings.json");
    let gpu = SettingsStore::load(&path).get().gpu;
    assert_eq!(gpu.backend, GpuBackend::Vulkan);
    assert_eq!(gpu.pending_switch, None);

    let replacement = PendingSwitch {
        at_unix: pending.at_unix,
        prev_adapter: IGPU_ID.into(),
        prev_backend: GpuBackend::Vulkan,
        failed_starts: 0,
    };
    store
        .update_internal(|settings| settings.gpu.pending_switch = Some(replacement.clone()))
        .unwrap();
    finish_startup(&store, &pending).unwrap();
    assert_eq!(
        SettingsStore::load(&path).get().gpu.pending_switch,
        Some(replacement)
    );
}
