//! TC-PERF-AIRT-003: what `InferenceService` adds to a run with a 256² × 3 tensor, queue and
//! copies included (p95 ≤ 2 ms), and first-time file verification (≥ 400 MB/s).
//! The overhead fixture model returns an empty output.

use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use literaw_ai::{
    provider::{HealthFile, ProviderPrefs, ProviderSelector},
    registry::{ModelRegistry, Policy},
    runtime::{
        AiError, BlocklistRule, BuildProfile, InferenceBackend, ModelLock, Precision, Provider,
        ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{Host, InferRequest, InferenceService, Priority, fallback::RuntimeChanged},
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const LOCK: &str = r#"{
    "schema_version": 2, "lock_seq": 1, "generated_by": "bench", "models": [{
        "id": "m", "version": "1.0.0", "task": "other",
        "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
        "licenses": {}, "verdict": "GREEN", "commercial": "yes",
        "files": [{"name": "m.onnx", "size": 1, "format": "onnx", "precision": "fp32",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000"}],
        "notice_files": [], "ship": true, "dev_only": false
    }]
}"#;

struct Fake(ResolvedModel);

struct NoOp(SessionStats);

impl Host for Fake {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(Fake(self.0.clone())))
    }
    fn selector(&self) -> ProviderSelector {
        ProviderSelector::new(Vec::new(), HealthFile::open(PathBuf::new()))
    }
    fn resolve(&self, _: &str, _: Precision) -> Result<ResolvedModel, AiError> {
        Ok(self.0.clone())
    }
    fn prefs(&self) -> ProviderPrefs {
        ProviderPrefs::default()
    }
    fn blocklist(&self) -> Vec<BlocklistRule> {
        Vec::new()
    }
    fn runtime_changed(&self, _: RuntimeChanged) {}
}

impl InferenceBackend for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(Vec::new())
    }
    fn load(
        &self,
        _: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        Ok(Box::new(NoOp(SessionStats {
            provider: Some(provider.clone()),
            precision: Some(precision),
            ..SessionStats::default()
        })))
    }
}

impl Session for NoOp {
    fn run(
        &mut self,
        _: &[TensorView<'_>],
        _: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        Ok(Vec::new())
    }
    fn stats(&self) -> &SessionStats {
        &self.0
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

// TC-PERF-AIRT-003
fn overhead(c: &mut Criterion) {
    let mut lock = ModelLock::parse(LOCK.as_bytes()).unwrap_or_else(|e| panic!("lock: {e}"));
    let entry = lock.models.remove(0);
    let service = InferenceService::new(Fake(ResolvedModel {
        file: entry.files[0].clone(),
        entry: Arc::new(entry),
        path: PathBuf::new(),
    }))
    .unwrap_or_else(|e| panic!("service: {e}"));
    let data = vec![0.5; 256 * 256 * 3];
    let infer = || {
        let result = service.infer(InferRequest {
            model_id: "m",
            inputs: vec![TensorView {
                name: "x",
                shape: &[1, 256, 256, 3],
                data: &data,
            }],
            priority: Priority::Interactive,
            coalesce_key: Some((1, "mask")),
            cancel: CancellationToken::new(),
        });
        result.unwrap_or_else(|e| panic!("infer: {e}"))
    };

    // The budget is a p95, which criterion does not report.
    let time = |_| {
        let from = Instant::now();
        infer();
        from.elapsed()
    };
    let mut times: Vec<Duration> = (0..2000).map(time).collect();
    times.sort_unstable();
    let p95 = times[(times.len() * 95).div_ceil(100) - 1];
    println!("infer_overhead_256x256x3 p95: {p95:?}");
    assert!(
        p95 <= Duration::from_millis(2),
        "TC-PERF-AIRT-003: service p95 {p95:?}"
    );

    c.bench_function("infer_overhead_256x256x3", |b| b.iter(infer));
}

// TC-PERF-AIRT-003
fn sha256_throughput(c: &mut Criterion) {
    const SIZE: u32 = 20_000_000;
    const SAMPLES: u32 = 20;
    let bytes = vec![0x5a; SIZE as usize];
    let sha256 = "464cb44bcbf7c00eb6faf34612b9d4b186ba9ffcf3976dd68d423d2f2aaefe0e";
    let mut lock: Value =
        serde_json::from_str(LOCK).unwrap_or_else(|error| panic!("lock: {error}"));
    let model = &mut lock["models"][0];
    let license =
        json!({"id": "MIT", "evidence": [{"ref": "synthetic fixture", "grade": "primary"}]});
    model["licenses"] = json!({"code": license, "weights": license, "dataset": license});
    model["files"][0]["size"] = json!(SIZE);
    model["files"][0]["sha256"] = json!(sha256);

    let root = tempfile::tempdir().unwrap_or_else(|error| panic!("model directory: {error}"));
    let store = root.path().join("store");
    let model_dir = store.join("m/1.0.0");
    fs::create_dir_all(&model_dir).unwrap_or_else(|error| panic!("model directory: {error}"));
    fs::write(model_dir.join("m.onnx"), bytes)
        .unwrap_or_else(|error| panic!("synthetic model: {error}"));
    let policy = Policy {
        profile: BuildProfile::Release,
        bundled_lock: lock.to_string().into_bytes(),
        ..Policy::production()
    };
    // The OS may cache the file, but a new registry has an empty verified-file cache.
    let registry = || {
        ModelRegistry::open(root.path().join("bundled"), store.clone(), policy.clone())
            .unwrap_or_else(|error| panic!("registry: {error}"))
    };
    let verify = |registry: &mut ModelRegistry| {
        registry
            .resolve("m", Precision::Fp32)
            .unwrap_or_else(|error| panic!("verify model file: {error}"))
    };

    let mut elapsed = Duration::ZERO;
    for _ in 0..SAMPLES {
        let mut fresh = registry();
        let start = Instant::now();
        verify(&mut fresh);
        elapsed += start.elapsed();
    }
    let mb_per_second =
        (f64::from(SIZE) * f64::from(SAMPLES) / 1_000_000.0) / elapsed.as_secs_f64();
    println!("sha256_file_20mb: {mb_per_second:.1} MB/s");
    assert!(
        mb_per_second >= 400.0,
        "TC-PERF-AIRT-003: file verification {mb_per_second:.1} MB/s"
    );

    let mut group = c.benchmark_group("model_integrity");
    group.throughput(Throughput::Bytes(u64::from(SIZE)));
    group.bench_function("sha256_file_20mb", |b| {
        b.iter_batched_ref(registry, verify, BatchSize::SmallInput);
    });
    group.finish();
}

criterion_group!(benches, sha256_throughput, overhead);
criterion_main!(benches);
