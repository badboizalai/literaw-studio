//! SPEC-M02 T-M02-08: what the session pool loads, keeps and frees (AC-M02-09).
//! Clock, video memory and backend are fakes. Real VRAM and RAM figures are TC-PERF-AIRT-001 on
//! GPU machines (T-M02-16).

#![allow(clippy::unwrap_used)]

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

use literaw_ai::{
    fault::{Fault, FaultBackend},
    pool::{PooledSession, SessionPool, VideoMemory},
    runtime::{
        AiError, InferenceBackend, ModelLock, Precision, Provider, ResolvedModel, Session,
        SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::fallback::Fallback,
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

const GPU: Provider = Provider::DirectMl { adapter_luid: 7 };
const CPU: Provider = Provider::OrtCpu { threads: 1 };
const GPU_THEN_CPU: [(Provider, Precision); 2] = [(GPU, Precision::Fp32), (CPU, Precision::Fp32)];
const CPU_ONLY: [(Provider, Precision); 1] = [(CPU, Precision::Fp32)];
const GB: u64 = 1_000_000_000;

/// Where the fake clock starts.
fn start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

#[derive(Default)]
struct World {
    clock: Mutex<Duration>,
    /// DXGI budget in bytes; 0 means the query fails.
    budget: AtomicU64,
    integrated: bool,
    polls: AtomicU32,
    inits: AtomicU32,
    loads: AtomicU32,
    /// Sessions that exist now, as `model@gpu` or `model@cpu`.
    live: Mutex<Vec<String>>,
}

impl World {
    fn live(&self) -> Vec<String> {
        let mut live = self.live.lock().unwrap().clone();
        live.sort();
        live
    }
    fn wait(&self, time: Duration) {
        *self.clock.lock().unwrap() += time;
    }
}

/// Models named `fails` and `panics` do that on the GPU; `grows` takes 700 MB there.
struct FakeBackend(Arc<World>);

struct FakeSession {
    world: Arc<World>,
    name: String,
    stats: SessionStats,
}

impl InferenceBackend for FakeBackend {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![GPU, CPU])
    }
    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        self.0.loads.fetch_add(1, SeqCst);
        let gpu = matches!(provider, Provider::DirectMl { .. });
        let id = model.entry.id.as_str();
        match id {
            "fails" if gpu => return Err(AiError::Runtime("no session".into())),
            "panics" if gpu => panic!("load panicked"),
            _ => {}
        }
        let name = format!("{id}@{}", if gpu { "gpu" } else { "cpu" });
        self.0.live.lock().unwrap().push(name.clone());
        Ok(Box::new(FakeSession {
            world: Arc::clone(&self.0),
            name,
            stats: SessionStats {
                provider: Some(provider.clone()),
                precision: Some(precision),
                vram_delta_mb: (gpu && id == "grows").then_some(699.5),
                ..SessionStats::default()
            },
        }))
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        let mut live = self.world.live.lock().unwrap();
        let i = live.iter().position(|n| *n == self.name).unwrap();
        live.remove(i);
    }
}

impl Session for FakeSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        _: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        let copy = |t: &TensorView<'_>| TensorOwned {
            name: t.name.to_owned(),
            shape: t.shape.to_vec(),
            data: t.data.to_vec(),
        };
        Ok(inputs.iter().map(copy).collect())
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

fn model(id: &str, min_vram_mb: Option<u32>, sha: char) -> ResolvedModel {
    let lock = json!({
        "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
            "id": id, "version": "1.0.0", "task": "other",
            "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
            "licenses": {}, "verdict": "GREEN", "commercial": "yes",
            "files": [{"name": "m.onnx", "sha256": sha.to_string().repeat(64), "size": 1,
                       "format": "onnx", "precision": "fp32"}],
            "notice_files": [], "ship": true, "dev_only": false,
            "requirements": {"min_vram_mb": min_vram_mb},
        }],
    });
    let entry = ModelLock::parse(lock.to_string().as_bytes())
        .unwrap()
        .models
        .remove(0);
    ResolvedModel {
        file: entry.files[0].clone(),
        entry: Arc::new(entry),
        path: PathBuf::new(),
    }
}

fn new_pool(world: &Arc<World>, fault: Option<Fault>) -> SessionPool {
    let (init, memory, clock) = (Arc::clone(world), Arc::clone(world), Arc::clone(world));
    SessionPool::new(
        move || {
            init.inits.fetch_add(1, SeqCst);
            let inner = FakeBackend(Arc::clone(&init));
            Ok(match fault {
                Some(fault) => Box::new(FaultBackend { inner, fault }),
                None => Box::new(inner),
            })
        },
        move |luid| {
            assert_eq!(luid, 7);
            memory.polls.fetch_add(1, SeqCst);
            let budget = memory.budget.load(SeqCst);
            (budget > 0).then_some(VideoMemory {
                budget,
                integrated: memory.integrated,
            })
        },
        move || start() + *clock.clock.lock().unwrap(),
    )
}

fn setup(budget: u64) -> (Arc<World>, SessionPool) {
    let world = Arc::new(World {
        budget: budget.into(),
        ..World::default()
    });
    let pool = new_pool(&world, None);
    (world, pool)
}

/// Acquires `id`, which needs `mb` of VRAM: on the GPU if possible, else on the CPU.
fn acquire<'a>(pool: &'a SessionPool, id: &str, mb: u32) -> Result<PooledSession<'a>, AiError> {
    pool.acquire(&GPU_THEN_CPU, |_| Ok(model(id, Some(mb), '0')))
}

fn acquire_cpu<'a>(pool: &'a SessionPool, id: &str) -> Result<PooledSession<'a>, AiError> {
    pool.acquire(&CPU_ONLY, |_| Ok(model(id, None, '0')))
}

// TC-INT-AI-008: REQ-M02-15, no DLL, no session and no DXGI query until the AI is used.
#[test]
fn nothing_is_loaded_before_the_first_use() {
    let (world, pool) = setup(8 * GB);
    let untouched = || {
        world.inits.load(SeqCst) == 0
            && world.polls.load(SeqCst) == 0
            && world.loads.load(SeqCst) == 0
    };
    for _ in 0..100 {
        assert_eq!(pool.maintain(), None, "no reason to wake up");
        world.wait(secs(5));
    }
    assert_eq!(pool.vram().ai_budget_mb(), None);
    assert_eq!(pool.vram().resident_mb(), 0);
    assert!(untouched());

    // A model that still has to be downloaded does not need the runtime either.
    let missing = pool.acquire(&GPU_THEN_CPU, |_| {
        Err(AiError::ModelRequired {
            model_id: "m".into(),
            size_bytes: 1,
        })
    });
    assert!(matches!(missing, Err(AiError::ModelRequired { .. })));
    assert!(untouched());

    drop(acquire_cpu(&pool, "a").unwrap());
    drop(acquire_cpu(&pool, "b").unwrap());
    assert_eq!(world.inits.load(SeqCst), 1);
    assert_eq!(world.polls.load(SeqCst), 0, "the CPU needs no VRAM budget");
}

// TC-INT-AI-008: a runtime that cannot be loaded is an error, and the next use tries again.
#[test]
fn a_failed_runtime_init_is_retried() {
    let tries = AtomicU32::new(0);
    let world = Arc::new(World::default());
    let backend = Arc::clone(&world);
    let pool = SessionPool::new(
        move || match tries.fetch_add(1, SeqCst) {
            0 => Err(AiError::ProviderUnavailable("no onnxruntime.dll".into())),
            _ => Ok(Box::new(FakeBackend(Arc::clone(&backend)))),
        },
        |_| None,
        Instant::now,
    );
    assert!(matches!(
        acquire_cpu(&pool, "a"),
        Err(AiError::ProviderUnavailable(_))
    ));
    assert!(acquire_cpu(&pool, "a").is_ok());
}

// TC-INT-AI-008: REQ-M02-14, min(0.4 x budget, 1.2 GB); AC-M02-09 expects 800 MB for 2 GB.
#[test]
fn ai_budget_follows_the_dxgi_budget() {
    for (budget, integrated, expected) in [
        (2 * GB, false, Some(800)),
        (3 * GB, false, Some(1200)),
        (24 * GB, false, Some(1200)),
        (GB, true, Some(400)),
        (8 * GB, true, Some(512)),
        (0, false, None),
    ] {
        let world = Arc::new(World {
            budget: budget.into(),
            integrated,
            ..World::default()
        });
        let pool = new_pool(&world, None);
        drop(acquire(&pool, "a", 1).unwrap());
        assert_eq!(pool.vram().ai_budget_mb(), expected, "{budget}");
        let on = if expected.is_some() { "a@gpu" } else { "a@cpu" };
        assert_eq!(world.live(), [on]);
    }
}

// TC-INT-AI-008
#[test]
fn at_most_two_sessions_stay_and_the_least_recently_used_goes() {
    let (world, pool) = setup(8 * GB);
    drop(acquire(&pool, "a", 100).unwrap());
    drop(acquire(&pool, "b", 100).unwrap());
    drop(acquire(&pool, "a", 100).unwrap());
    assert_eq!(world.loads.load(SeqCst), 2, "a was reused");
    assert_eq!(pool.vram().resident_mb(), 200);

    drop(acquire(&pool, "c", 50).unwrap());
    assert_eq!(world.live(), ["a@gpu", "c@gpu"]);
    assert_eq!(pool.vram().resident_mb(), 150);

    // CPU sessions count too; sessions in use are never taken away.
    let a = acquire(&pool, "a", 100).unwrap();
    let d = acquire_cpu(&pool, "d").unwrap();
    assert_eq!(world.live(), ["a@gpu", "d@cpu"]);
    assert!(acquire_cpu(&pool, "e").is_err());
    assert!(acquire(&pool, "a", 100).is_err(), "a is in use");
    drop((a, d));
    assert_eq!(world.live(), ["a@gpu", "d@cpu"]);
}

// TC-INT-AI-008: AC-M02-09, VRAM returns to 0 after 60 s.
#[test]
fn idle_sessions_are_freed_after_60_s() {
    let (world, pool) = setup(8 * GB);
    drop(acquire(&pool, "a", 100).unwrap());
    world.wait(secs(30));
    drop(acquire_cpu(&pool, "b").unwrap());

    // The pool names its next wake-up: every 5 s while it holds VRAM, then when b expires.
    let mut wakes = vec![];
    while let Some(next) = pool.maintain() {
        assert_eq!(
            world.live().contains(&"a@gpu".to_owned()),
            next <= start() + secs(60)
        );
        let now = *world.clock.lock().unwrap();
        world.wait(next.duration_since(start()).saturating_sub(now));
        wakes.push(next.duration_since(start()).as_secs());
    }
    assert_eq!(wakes, [35, 40, 45, 50, 55, 60, 90]);
    assert!(world.live().is_empty());
    assert_eq!(pool.vram().resident_mb(), 0);

    // The idle time starts when a run ends.
    let long_run = acquire(&pool, "a", 100).unwrap();
    world.wait(secs(300));
    pool.maintain();
    assert_eq!(world.live(), ["a@gpu"]);
    drop(long_run);
    world.wait(secs(59));
    pool.maintain();
    assert_eq!(world.live(), ["a@gpu"]);
    world.wait(secs(1));
    pool.maintain();
    assert!(world.live().is_empty());
}

// TC-INT-AI-008: DEC-035, load one after the other within the budget (800 MB here).
#[test]
fn models_that_do_not_fit_together_are_loaded_in_turn() {
    let (world, pool) = setup(2 * GB);
    drop(acquire(&pool, "a", 500).unwrap());
    drop(acquire(&pool, "b", 500).unwrap());
    assert_eq!(world.live(), ["b@gpu"], "a made room");
    assert_eq!(pool.vram().resident_mb(), 500);

    // While b is in use there is no room, so a runs on the CPU.
    let b = acquire(&pool, "b", 500).unwrap();
    let a = acquire(&pool, "a", 500).unwrap();
    assert_eq!(world.live(), ["a@cpu", "b@gpu"]);
    drop((a, b));
}

// TC-INT-AI-008: REQ-M02-14, a model over the budget runs on the CPU and evicts nothing.
#[test]
fn a_model_over_the_budget_runs_on_the_cpu() {
    let (world, pool) = setup(2 * GB);
    drop(acquire(&pool, "a", 300).unwrap());
    drop(acquire(&pool, "big", 801).unwrap());
    assert_eq!(world.live(), ["a@gpu", "big@cpu"]);
    drop(acquire(&pool, "big", 800).unwrap());
    assert_eq!(world.live(), ["big@cpu", "big@gpu"]);

    // Without a stated size the budget cannot be kept.
    let (world, pool) = setup(2 * GB);
    let unknown = pool.acquire(&GPU_THEN_CPU, |_| Ok(model("a", None, '0')));
    drop(unknown.unwrap());
    assert_eq!(world.live(), ["a@cpu"]);

    let gpu_only = pool.acquire(&GPU_THEN_CPU[..1], |_| Ok(model("a", Some(801), '0')));
    assert!(matches!(gpu_only, Err(AiError::Vram)));
    let nowhere = pool.acquire(&[], |_| Ok(model("a", Some(1), '0')));
    assert!(matches!(nowhere, Err(AiError::ProviderUnavailable(_))));
}

// TC-INT-AI-008: plan §2.6, the measured size replaces a smaller estimate.
#[test]
fn a_measured_size_corrects_the_estimate() {
    let (_, pool) = setup(8 * GB);
    drop(acquire(&pool, "grows", 100).unwrap());
    assert_eq!(pool.vram().resident_mb(), 700);

    // Budget 400 MB: the estimate fits, the measurement does not. It is tried only once.
    let (small, pool) = setup(GB);
    for _ in 0..3 {
        drop(acquire(&pool, "grows", 100).unwrap());
        assert_eq!(small.live(), ["grows@cpu"]);
        assert_eq!(pool.vram().resident_mb(), 0);
    }
    assert_eq!(small.loads.load(SeqCst), 2);
}

// TC-INT-AI-008: plan §2.6, poll every 5 s and drop all GPU sessions under pressure.
#[test]
fn a_shrinking_budget_frees_the_gpu() {
    let (world, pool) = setup(2 * GB);
    drop(acquire(&pool, "a", 600).unwrap());
    let cpu = acquire_cpu(&pool, "b").unwrap();
    assert_eq!(world.polls.load(SeqCst), 1);

    world.budget.store(GB, SeqCst);
    world.wait(secs(4));
    pool.maintain();
    assert_eq!(world.polls.load(SeqCst), 1);
    assert_eq!(world.live(), ["a@gpu", "b@cpu"]);
    world.wait(secs(1));
    pool.maintain();
    assert_eq!(world.polls.load(SeqCst), 2);
    assert_eq!(world.live(), ["b@cpu"]);
    assert_eq!(pool.vram().resident_mb(), 0);
    drop(cpu);

    // A session in use goes as soon as its run ends. A lost adapter has no budget at all.
    let a = acquire(&pool, "a", 300).unwrap();
    world.budget.store(0, SeqCst);
    world.wait(secs(5));
    pool.maintain();
    assert_eq!(world.live(), ["a@gpu", "b@cpu"]);
    assert_eq!(pool.vram().resident_mb(), 300);
    drop(a);
    assert_eq!(world.live(), ["b@cpu"]);
    assert_eq!(pool.vram().resident_mb(), 0);
}

// TC-INT-AI-008: a failed load moves on to the next provider and gives its VRAM back.
#[test]
fn a_failed_load_holds_no_vram() {
    for id in ["fails", "panics"] {
        let (world, pool) = setup(8 * GB);
        drop(acquire(&pool, id, 100).unwrap());
        assert_eq!(world.live(), [format!("{id}@cpu")]);
        assert_eq!(pool.vram().resident_mb(), 0);
    }
}

// TC-INT-AI-008
#[test]
fn a_new_model_file_replaces_the_old_session() {
    let (world, pool) = setup(8 * GB);
    for sha in ['0', '1', '1'] {
        let session = pool.acquire(&GPU_THEN_CPU, |_| Ok(model("a", Some(100), sha)));
        drop(session.unwrap());
        assert_eq!(world.live(), ["a@gpu"]);
        assert_eq!(pool.vram().resident_mb(), 100);
    }
    assert_eq!(world.loads.load(SeqCst), 2);
}

// TC-INT-AI-008: a session that failed or panicked is not used again.
#[test]
fn broken_sessions_do_not_return_to_the_pool() {
    let (world, pool) = setup(8 * GB);
    acquire(&pool, "a", 100).unwrap().discard();
    assert!(world.live().is_empty());
    assert_eq!(pool.vram().resident_mb(), 0);

    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _session = acquire(&pool, "a", 100).unwrap();
        panic!("run panicked");
    }));
    assert!(panicked.is_err());
    assert!(world.live().is_empty());
    assert_eq!(pool.vram().resident_mb(), 0);
}

// TC-INT-AI-008, TC-INT-AIRT-008: the pool provides both sessions of a CPU fallback.
#[test]
fn a_lost_device_falls_back_within_the_pool() {
    let world = Arc::new(World {
        budget: (8 * GB).into(),
        ..World::default()
    });
    let pool = new_pool(&world, Some(Fault::DeviceLost));
    let fallback = Fallback::new(|_| {});
    drop(acquire(&pool, "other", 100).unwrap());

    let mut gpu = acquire(&pool, "a", 100).unwrap();
    let input = [TensorView {
        name: "x",
        shape: &[2],
        data: &[1.0, 2.0],
    }];
    let cpu = || acquire_cpu(&pool, "a");
    let got = fallback
        .run("a", &mut *gpu, cpu, &input, &CancellationToken::new())
        .unwrap();
    assert!(got.fell_back);
    assert_eq!(got.outputs[0].data, [1.0, 2.0]);

    pool.drop_gpu_sessions();
    drop(gpu);
    assert_eq!(world.live(), ["a@cpu"]);
    assert_eq!(pool.vram().resident_mb(), 0);
}
