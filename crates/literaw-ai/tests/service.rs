//! SPEC-M02 T-M02-09: order, latest-wins and cancellation of AI requests (AC-M02-10), and the
//! service on top of the pool, the canary and the CPU fallback. Backend and GPU are fakes.

#![allow(clippy::unwrap_used, clippy::float_cmp)] // doubling is exact

use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};

use literaw_ai::{
    pool::VideoMemory,
    provider::{AdapterInfo, HealthFile, ProviderPrefs, ProviderSelector},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, ModelLock, Precision, Provider, ProviderClass,
        ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{
        FrameListener, Host, InferRequest, InferResult, InferenceService, Priority,
        fallback::{ChangeReason, RuntimeChanged},
    },
};
use serde_json::json;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use Priority::{AutoRetouch, Background, Interactive};

/// Long enough for a spawned thread to have queued its request.
const QUEUED: Duration = Duration::from_millis(200);
const CANCEL_LIMIT: Duration =
    Duration::from_millis(if cfg!(debug_assertions) { 2_000 } else { 200 });

struct World {
    dir: TempDir,
    inits: AtomicU32,
    live: AtomicU32,
    /// First input value of every run that started, in order.
    started: Mutex<Vec<f32>>,
    /// Runs with input value 0 wait until this is true.
    gate: Mutex<bool>,
    changed: Condvar,
    gpu_lost: AtomicBool,
    events: Mutex<Vec<RuntimeChanged>>,
}

impl World {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            dir: tempfile::tempdir().unwrap(),
            inits: AtomicU32::new(0),
            live: AtomicU32::new(0),
            started: Mutex::default(),
            gate: Mutex::new(false),
            changed: Condvar::new(),
            gpu_lost: AtomicBool::new(false),
            events: Mutex::default(),
        })
    }
    fn health_path(&self) -> PathBuf {
        self.dir.path().join("ai-health.json")
    }
    fn open_gate(&self) {
        *self.gate.lock().unwrap() = true;
        self.changed.notify_all();
    }
    fn started(&self) -> Vec<f32> {
        self.started.lock().unwrap().clone()
    }
    fn wait_started(&self, count: usize) {
        let limit = Instant::now() + Duration::from_secs(10);
        while self.started().len() < count {
            assert!(Instant::now() < limit, "run #{count} never started");
            thread::sleep(Duration::from_millis(1));
        }
    }
}

struct FakeHost(Arc<World>);

impl Host for FakeHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        self.0.inits.fetch_add(1, SeqCst);
        Ok(Box::new(FakeBackend(Arc::clone(&self.0))))
    }
    fn selector(&self) -> ProviderSelector {
        let gpu = AdapterInfo {
            luid: 7,
            vendor_id: 0x10de,
            device_id: 0x1f82,
            driver_version: "31.0.15.5222".to_owned(),
            name: "test".to_owned(),
            dedicated_vram_mb: 4096,
            is_integrated: false,
            is_software: false,
        };
        ProviderSelector::new(vec![gpu], HealthFile::open(self.0.health_path()))
    }
    /// `gpu` may use the GPU, every other model is CPU only.
    fn resolve(&self, id: &str, _: Precision) -> Result<ResolvedModel, AiError> {
        assert_ne!(id, "resolve-panics");
        if id == "absent" {
            return Err(AiError::ModelRequired {
                model_id: id.to_owned(),
                size_bytes: 1,
            });
        }
        let tensor = |name: &str| json!({"name": name, "shape": [1, 4], "dtype": "f32"});
        let providers = if id == "gpu" {
            json!(["directml", "cpu"])
        } else {
            json!(["cpu"])
        };
        let lock = json!({
            "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
                "id": id, "version": "1.0.0", "task": "other",
                "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
                "licenses": {}, "verdict": "GREEN", "commercial": "yes",
                "files": [{"name": "m.onnx", "sha256": "0".repeat(64), "size": 1,
                           "format": "onnx", "precision": "fp32"}],
                "io": {"inputs": [tensor("x")], "outputs": [tensor("y")],
                       "canary": {"seed": 42, "tol_max_abs": 0.001}},
                "requirements": {"min_vram_mb": 100, "providers": providers},
                "notice_files": [], "ship": true, "dev_only": false,
            }],
        });
        let entry = ModelLock::parse(lock.to_string().as_bytes())
            .unwrap()
            .models
            .remove(0);
        Ok(ResolvedModel {
            file: entry.files[0].clone(),
            entry: Arc::new(entry),
            path: PathBuf::new(),
        })
    }
    fn prefs(&self) -> ProviderPrefs {
        ProviderPrefs::default()
    }
    fn blocklist(&self) -> Vec<BlocklistRule> {
        Vec::new()
    }
    fn video_memory(&self, _: u64) -> Option<VideoMemory> {
        Some(VideoMemory {
            budget: 8_000_000_000,
            integrated: false,
        })
    }
    fn runtime_changed(&self, event: RuntimeChanged) {
        self.0.events.lock().unwrap().push(event);
    }
}

struct FakeBackend(Arc<World>);

/// Doubles its input.
struct FakeSession {
    world: Arc<World>,
    model_id: String,
    stats: SessionStats,
}

impl InferenceBackend for FakeBackend {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![])
    }
    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        assert_eq!(thread::current().name(), Some("ai-pool"));
        self.0.live.fetch_add(1, SeqCst);
        Ok(Box::new(FakeSession {
            world: Arc::clone(&self.0),
            model_id: model.entry.id.clone(),
            stats: SessionStats {
                provider: Some(provider.clone()),
                precision: Some(precision),
                ..SessionStats::default()
            },
        }))
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.world.live.fetch_sub(1, SeqCst);
    }
}

impl Session for FakeSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        let on_gpu = matches!(self.stats.provider, Some(Provider::DirectMl { .. }));
        if on_gpu && self.world.gpu_lost.load(SeqCst) {
            return Err(AiError::Runtime("HRESULT 887A0005".into()));
        }
        assert_ne!(self.model_id, "run-panics");
        let value = inputs[0].data[0];
        self.world.started.lock().unwrap().push(value);
        if value == 0.0 {
            // Like ONNX Runtime, a run that has begun does not look at `cancel`.
            let closed = self.world.gate.lock().unwrap();
            drop(self.world.changed.wait_while(closed, |open| !*open));
        }
        let double = |t: &TensorView<'_>| TensorOwned {
            name: t.name.to_owned(),
            shape: t.shape.to_vec(),
            data: t.data.iter().map(|v| v * 2.0).collect(),
        };
        Ok(inputs.iter().map(double).collect())
    }
    fn stats(&self) -> &SessionStats {
        &self.stats
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

fn setup() -> (Arc<World>, InferenceService) {
    let world = World::new();
    let service = launch(&world);
    (world, service)
}

fn launch(world: &Arc<World>) -> InferenceService {
    InferenceService::new(FakeHost(Arc::clone(world))).unwrap()
}

type Key = Option<(u64, &'static str)>;

fn infer_as(
    service: &InferenceService,
    model_id: &str,
    value: f32,
    priority: Priority,
    coalesce_key: Key,
    cancel: &CancellationToken,
) -> Result<InferResult, AiError> {
    service.infer(InferRequest {
        model_id,
        inputs: vec![TensorView {
            name: "x",
            shape: &[1, 4],
            data: &[value; 4],
        }],
        priority,
        coalesce_key,
        cancel: cancel.clone(),
    })
}

fn infer(service: &InferenceService, value: f32, priority: Priority) -> f32 {
    let never = CancellationToken::new();
    let got = infer_as(service, "m", value, priority, None, &never).unwrap();
    got.outputs[0].data[0]
}

fn is_cancelled(result: &Result<InferResult, AiError>) -> bool {
    matches!(result, Err(AiError::Cancelled))
}

// TC-INT-AIRT-009: AC-M02-10, a mask starts before the background job gets its next tile.
#[test]
fn interactive_requests_go_before_the_next_background_tile() {
    let (world, service) = setup();
    thread::scope(|s| {
        s.spawn(|| {
            for tile in [0.0, 1.0, 2.0] {
                assert_eq!(infer(&service, tile, Background), tile * 2.0);
            }
        });
        world.wait_started(1);
        // Queued in the opposite order of their priority.
        for (value, priority) in [
            (30.0, Background),
            (20.0, AutoRetouch),
            (10.0, Interactive),
            (11.0, Interactive),
        ] {
            let service = &service;
            s.spawn(move || assert_eq!(infer(service, value, priority), value * 2.0));
            thread::sleep(QUEUED);
        }
        world.open_gate();
    });
    let order = world.started();
    assert_eq!(order[..5], [0.0, 10.0, 11.0, 20.0, 30.0]);
    assert_eq!(order[5..], [1.0, 2.0]);
}

// TC-INT-AIRT-009: a cancelled caller is free in 200 ms, whether its request waits or runs.
#[test]
fn cancelling_takes_at_most_200_ms() {
    let (world, service) = setup();
    let (running, waiting) = (CancellationToken::new(), CancellationToken::new());
    let run = |value, cancel| {
        let result = infer_as(&service, "m", value, Background, None, cancel);
        (result, Instant::now())
    };
    thread::scope(|s| {
        let first = s.spawn(|| run(0.0, &running));
        world.wait_started(1);
        let second = s.spawn(|| run(1.0, &waiting));
        thread::sleep(QUEUED);
        for (cancel, request) in [(&waiting, second), (&running, first)] {
            let from = Instant::now();
            cancel.cancel();
            let (result, at) = request.join().unwrap();
            assert!(is_cancelled(&result));
            assert!(at - from <= CANCEL_LIMIT, "{:?}", at - from);
        }
    });
    world.open_gate();
    assert_eq!(infer(&service, 2.0, Background), 4.0);
    assert_eq!(world.started(), [0.0, 2.0], "the waiting one never ran");

    let result = infer_as(&service, "m", 3.0, Interactive, None, &running);
    assert!(is_cancelled(&result), "cancelled before the call");
}

// TC-INT-AIRT-009: latest-wins for the same (session, task), and only for that.
#[test]
fn a_newer_request_replaces_the_older_one() {
    let (world, service) = setup();
    let owner = CancellationToken::new();
    let request = |value, key: Key| infer_as(&service, "m", value, Interactive, key, &owner);
    let mask = Some((1, "mask"));
    thread::scope(|s| {
        let running = s.spawn(|| request(0.0, mask));
        world.wait_started(1);
        let others = [Some((1, "face")), Some((2, "mask")), None].map(|key| {
            let request = &request;
            s.spawn(move || request(5.0, key))
        });
        let older = s.spawn(|| request(1.0, mask));
        // It returns although the gate is still closed.
        assert!(is_cancelled(&running.join().unwrap()));
        thread::sleep(QUEUED);
        let newest = s.spawn(|| request(2.0, mask));
        assert!(is_cancelled(&older.join().unwrap()));

        world.open_gate();
        assert_eq!(newest.join().unwrap().unwrap().outputs[0].data[0], 4.0);
        for other in others {
            assert!(other.join().unwrap().is_ok());
        }
    });
    assert!(!world.started().contains(&1.0));
    assert!(!owner.is_cancelled(), "the caller's own token is untouched");
}

// TC-INT-AIRT-009: plan §2.5, frames over 50 ms while the AI runs hold background jobs back.
#[test]
fn slow_frames_hold_background_jobs_back() {
    let (world, service) = setup();
    let slow = Duration::from_millis(51);
    service.frame_rendered(slow); // No AI is running, so it is not the reason.
    let from = Instant::now();
    infer(&service, 1.0, Background);
    assert!(from.elapsed() < Duration::from_millis(240));

    thread::scope(|s| {
        s.spawn(|| infer(&service, 0.0, Background));
        world.wait_started(2);
        service.frame_rendered(Duration::from_millis(50));
        service.frame_rendered(slow);
        let from = Instant::now();
        world.open_gate();
        infer(&service, 2.0, Background);
        let held = from.elapsed();
        assert!(held >= Duration::from_millis(240), "{held:?}");
    });
}

// TC-INT-AIRT-009: the hold is for background jobs only.
#[test]
fn slow_frames_do_not_hold_masks_back() {
    let (world, service) = setup();
    thread::scope(|s| {
        s.spawn(|| infer(&service, 0.0, Background));
        world.wait_started(1);
        let held = s.spawn(|| infer(&service, 1.0, Background));
        thread::sleep(QUEUED);
        service.frame_rendered(Duration::from_secs(1));
        world.open_gate();
        infer(&service, 2.0, Interactive);
        infer(&service, 3.0, AutoRetouch);
        held.join().unwrap();
    });
    assert_eq!(world.started(), [0.0, 2.0, 3.0, 1.0]);
}

// TC-INT-AIRT-009: DoD, 10 000 requests from many threads and no deadlock.
#[test]
fn ten_thousand_requests_all_get_an_answer() {
    const THREADS: u16 = 16;
    let (world, service) = setup();
    world.open_gate();
    let done = AtomicU32::new(0);
    thread::scope(|s| {
        for t in 0..THREADS {
            let (service, done) = (&service, &done);
            s.spawn(move || {
                for i in 0..10_000 / THREADS {
                    let n = i * THREADS + t;
                    let priority = [Interactive, AutoRetouch, Background][usize::from(n % 3)];
                    let key = n.is_multiple_of(2).then_some((u64::from(n % 4), "mask"));
                    let cancel = CancellationToken::new();
                    if n.is_multiple_of(7) {
                        cancel.cancel();
                    }
                    match infer_as(service, "m", f32::from(n), priority, key, &cancel) {
                        Ok(got) => assert_eq!(got.outputs[0].data, [f32::from(n) * 2.0; 4]),
                        Err(AiError::Cancelled) => assert!(key.is_some() || n.is_multiple_of(7)),
                        Err(error) => panic!("{error}"),
                    }
                    done.fetch_add(1, SeqCst);
                }
            });
        }
    });
    assert_eq!(done.load(SeqCst), 10_000);
}

// TC-INT-AI-008: REQ-M02-15, the runtime loads with the first runnable request, on `ai-pool`
// (checked in `FakeBackend::load`).
#[test]
fn the_runtime_loads_with_the_first_request() {
    let (world, service) = setup();
    let never = CancellationToken::new();
    let absent = infer_as(&service, "absent", 1.0, Interactive, None, &never);
    assert!(matches!(absent, Err(AiError::ModelRequired { .. })));
    assert_eq!(world.inits.load(SeqCst), 0);
    infer(&service, 1.0, Interactive);
    infer(&service, 1.0, Interactive);
    assert_eq!(world.inits.load(SeqCst), 1);
    assert_eq!(world.live.load(SeqCst), 1);
}

// TC-INT-AIRT-008: a panic is an error for its own request only.
#[test]
fn the_service_survives_panics() {
    let (world, service) = setup();
    let never = CancellationToken::new();
    for id in ["resolve-panics", "run-panics"] {
        let got = infer_as(&service, id, 1.0, Interactive, None, &never);
        assert!(matches!(got, Err(AiError::Panic)), "{id}");
    }
    assert_eq!(world.live.load(SeqCst), 0, "a broken session is not kept");
    assert_eq!(infer(&service, 1.0, Interactive), 2.0);
}

// TC-INT-AI-007, TC-INT-AIRT-008: AC-M02-08 through the service: right result, one event, and
// `ai-health.json` keeps the next start off that GPU.
#[test]
fn a_lost_gpu_ends_on_the_cpu_and_is_remembered() {
    let (world, service) = setup();
    let never = CancellationToken::new();
    let request = |service: &InferenceService| {
        let got = infer_as(service, "gpu", 1.5, Interactive, None, &never).unwrap();
        assert_eq!(got.outputs[0].data, [3.0; 4]);
        (
            matches!(got.provider, Provider::DirectMl { .. }),
            got.fell_back,
        )
    };
    assert_eq!(
        request(&service),
        (true, false),
        "healthy GPU, canary passed"
    );

    world.gpu_lost.store(true, SeqCst);
    assert_eq!(request(&service), (false, true));
    assert_eq!(request(&service), (false, false), "stays on the CPU");
    let expected = RuntimeChanged {
        provider: ProviderClass::Cpu,
        reason: ChangeReason::DeviceLost,
        model_id: "gpu".to_owned(),
    };
    assert_eq!(*world.events.lock().unwrap(), [expected]);
    assert_eq!(world.live.load(SeqCst), 1, "the GPU session is gone");

    world.gpu_lost.store(false, SeqCst);
    let health = fs::read_to_string(world.health_path()).unwrap();
    assert!(health.contains("\"bad\""), "{health}");
    assert_eq!(request(&launch(&world)), (false, false), "next start");
}

// TC-INT-AI-008: the pool alone is tested with a fake clock; this is its timer in the service.
#[test]
#[ignore = "takes 61 s"]
fn idle_sessions_are_freed_without_new_requests() {
    let (world, service) = setup();
    infer(&service, 1.0, Interactive);
    thread::sleep(Duration::from_secs(59));
    assert_eq!(world.live.load(SeqCst), 1);
    thread::sleep(Duration::from_secs(2));
    assert_eq!(world.live.load(SeqCst), 0);
}
