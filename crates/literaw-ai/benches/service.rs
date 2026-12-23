//! TC-PERF-AIRT-003: what `InferenceService` adds to a run with a 256² × 3 tensor, queue and
//! copies included (p95 ≤ 2 ms). The model costs nothing here: it returns an empty output.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use criterion::{Criterion, criterion_group, criterion_main};
use literaw_ai::{
    provider::{HealthFile, ProviderPrefs, ProviderSelector},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, ModelLock, Precision, Provider, ResolvedModel,
        Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{Host, InferRequest, InferenceService, Priority, fallback::RuntimeChanged},
};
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
    println!("infer_overhead_256x256x3 p95: {:?}", times[1900]);

    c.bench_function("infer_overhead_256x256x3", |b| b.iter(infer));
}

criterion_group!(benches, overhead);
criterion_main!(benches);
