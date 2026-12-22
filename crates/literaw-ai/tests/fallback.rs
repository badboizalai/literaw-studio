//! SPEC-M02 T-M02-07: GPU faults end in a correct CPU result, never in a panic.
//! The GPU is a mock wrapped in [`FaultBackend`]; real DirectML runs belong to TC-INT-AIRT-007.

#![allow(clippy::unwrap_used)]

use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
};

use literaw_ai::{
    fault::{Fault, FaultBackend},
    runtime::{
        AiError, InferenceBackend, ModelLock, Precision, Provider, ProviderClass, ResolvedModel,
        Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::fallback::{ChangeReason, Fallback, RunOutput, RuntimeChanged},
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

const GPU: Provider = Provider::DirectMl { adapter_luid: 7 };
const CPU: Provider = Provider::OrtCpu { threads: 1 };
const INPUT: [f32; 3] = [0.25, -1.0, 3.0];

/// Doubles its input on every provider.
struct Doubler;

struct DoublerSession(SessionStats);

impl InferenceBackend for Doubler {
    fn name(&self) -> &'static str {
        "doubler"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![GPU, CPU])
    }
    fn load(
        &self,
        _: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        Ok(Box::new(DoublerSession(SessionStats {
            provider: Some(provider.clone()),
            precision: Some(precision),
            ..SessionStats::default()
        })))
    }
}

impl Session for DoublerSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        let double = |t: &TensorView<'_>| TensorOwned {
            name: t.name.to_owned(),
            shape: t.shape.to_vec(),
            data: t.data.iter().map(|v| v * 2.0).collect(),
        };
        Ok(inputs.iter().map(double).collect())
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

fn model() -> ResolvedModel {
    let lock = json!({
        "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
            "id": "m", "version": "1.0.0", "task": "other",
            "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
            "licenses": {}, "verdict": "GREEN", "commercial": "yes",
            "files": [{"name": "m.onnx", "sha256": "0".repeat(64), "size": 1, "format": "onnx",
                       "precision": "fp32"}],
            "notice_files": [], "ship": true, "dev_only": false,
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

fn load(backend: &dyn InferenceBackend, provider: &Provider) -> Box<dyn Session> {
    backend.load(&model(), provider, Precision::Fp32).unwrap()
}

fn faulty(fault: Fault) -> FaultBackend<Doubler> {
    FaultBackend {
        inner: Doubler,
        fault,
    }
}

type Events = Arc<Mutex<Vec<RuntimeChanged>>>;

fn recording() -> (Fallback, Events) {
    let events = Events::default();
    let sink = Arc::clone(&events);
    let fallback = Fallback::new(move |event| sink.lock().unwrap().push(event));
    (fallback, events)
}

/// One request that starts on the GPU of `backend`; the CPU session comes from there too.
fn request(
    fallback: &Fallback,
    backend: &dyn InferenceBackend,
    id: &str,
    data: &[f32],
) -> Result<RunOutput, AiError> {
    fallback.run(
        id,
        &mut *load(backend, &GPU),
        || Ok(load(backend, &CPU)),
        &view(data),
        &CancellationToken::new(),
    )
}

fn view(data: &[f32]) -> [TensorView<'_>; 1] {
    [TensorView {
        name: "x",
        shape: &[3],
        data,
    }]
}

fn no_cpu() -> Result<Box<dyn Session>, AiError> {
    panic!("the CPU session must not be loaded")
}

// TC-INT-AIRT-008
#[test]
fn thousand_random_faults_give_the_cpu_result() {
    let faults = [Fault::RunError, Fault::Nan, Fault::DeviceLost, Fault::Panic];
    let (fallback, events) = recording();
    // Knuth's MMIX generator with a fixed seed, so a failure can be replayed.
    let mut state = 0x4c52_5753_u64;
    let mut random = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u16::try_from(state >> 48).unwrap()
    };
    for i in 0..1000 {
        let fault = faults[usize::from(random() % 4)];
        let data = [(); 3].map(|()| f32::from(random()) / 256.0 - 128.0);
        let on_cpu = load(&Doubler, &CPU)
            .run(&view(&data), &CancellationToken::new())
            .unwrap();

        let got = request(&fallback, &faulty(fault), &format!("m{i}"), &data).unwrap();
        assert!(got.fell_back, "#{i} {fault:?}");
        assert_eq!(got.outputs, on_cpu, "#{i} {fault:?}");
    }
    assert_eq!(events.lock().unwrap().len(), 1000, "one event per model");
}

// TC-INT-AI-007, TC-INT-AIRT-008: AC-M02-08, one event per model and session.
#[test]
fn a_fault_degrades_the_model_and_is_reported_once() {
    for (fault, reason) in [
        (Fault::RunError, ChangeReason::CpuFallback),
        (Fault::Nan, ChangeReason::CpuFallback),
        (Fault::Panic, ChangeReason::CpuFallback),
        (Fault::DeviceLost, ChangeReason::DeviceLost),
    ] {
        let (fallback, events) = recording();
        assert!(!fallback.is_degraded("a"));
        for _ in 0..3 {
            request(&fallback, &faulty(fault), "a", &INPUT).unwrap();
        }
        assert!(fallback.is_degraded("a"));
        assert!(!fallback.is_degraded("b"), "other models keep the GPU");
        let expected = RuntimeChanged {
            provider: ProviderClass::Cpu,
            reason,
            model_id: "a".to_owned(),
        };
        assert_eq!(*events.lock().unwrap(), [expected], "{fault:?}");

        // Later requests skip the GPU, even one that would work again.
        assert!(request(&fallback, &Doubler, "a", &INPUT).unwrap().fell_back);
    }
}

// TC-INT-AIRT-008
#[test]
fn a_healthy_run_stays_on_its_provider() {
    let (fallback, events) = recording();
    for provider in [GPU, CPU] {
        let got = fallback
            .run(
                "m",
                &mut *load(&Doubler, &provider),
                no_cpu,
                &view(&INPUT),
                &CancellationToken::new(),
            )
            .unwrap();
        assert!(!got.fell_back);
        assert_eq!(got.outputs[0].data, [0.5, -2.0, 6.0]);
    }
    assert!(events.lock().unwrap().is_empty());
}

// TC-INT-AIRT-008: the CPU gets one try; its failure is an error, not a panic or a loop.
#[test]
fn a_cpu_failure_is_returned() {
    let (fallback, events) = recording();
    let cancel = CancellationToken::new();
    let input = [f32::NAN; 3];

    let on_cpu = fallback.run(
        "m",
        &mut *load(&Doubler, &CPU),
        no_cpu,
        &view(&input),
        &cancel,
    );
    assert!(matches!(on_cpu, Err(AiError::NonFinite)));
    assert!(events.lock().unwrap().is_empty(), "no GPU was involved");

    let after_gpu = fallback.run(
        "m",
        &mut *load(&faulty(Fault::RunError), &GPU),
        no_cpu, // panics
        &view(&INPUT),
        &cancel,
    );
    assert!(matches!(after_gpu, Err(AiError::Panic)));
    assert_eq!(events.lock().unwrap().len(), 1);
}

// TC-INT-AIRT-008: an aborted run says nothing about the GPU.
#[test]
fn cancelling_does_not_degrade() {
    let (fallback, events) = recording();
    let cancel = CancellationToken::new();
    cancel.cancel();
    // `RunError` stands for a runtime that reports the abort as a generic error.
    for backend in [&Doubler as &dyn InferenceBackend, &faulty(Fault::RunError)] {
        let got = fallback.run(
            "m",
            &mut *load(backend, &GPU),
            no_cpu,
            &view(&INPUT),
            &cancel,
        );
        assert!(matches!(got, Err(AiError::Cancelled)));
    }
    assert!(!fallback.is_degraded("m"));
    assert!(events.lock().unwrap().is_empty());
}

// TC-INT-AIRT-008: this fault is for the canary (T-M02-06); a normal run cannot notice it.
#[test]
fn canary_mismatch_changes_only_the_gpu_values() {
    let backend = faulty(Fault::CanaryMismatch);
    let run = |provider| {
        load(&backend, provider)
            .run(&view(&INPUT), &CancellationToken::new())
            .unwrap()
            .remove(0)
            .data
    };
    let (gpu, cpu) = (run(&GPU), run(&CPU));
    assert_eq!(cpu, [0.5, -2.0, 6.0]);
    assert!(gpu.iter().zip(&cpu).all(|(g, c)| (g - c).abs() >= 0.5));
    assert!(gpu.iter().all(|v| v.is_finite()));
}

// TC-INT-AIRT-008
#[test]
fn fault_names_match_the_spec() {
    for (name, fault) in [
        ("canary_mismatch", Fault::CanaryMismatch),
        ("run_error", Fault::RunError),
        ("nan", Fault::Nan),
        ("device_lost", Fault::DeviceLost),
        ("panic", Fault::Panic),
    ] {
        assert_eq!(name.parse::<Fault>().unwrap(), fault);
    }
    assert!("NaN".parse::<Fault>().is_err(), "a typo must not pass");
}

// TC-INT-AIRT-008: DoD, only dev-dependencies may turn the feature on.
#[test]
fn shipped_builds_do_not_contain_fault_injection() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--workspace", "--locked", "-e", "features,no-dev"])
        .output()
        .unwrap();
    let tree = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(tree.contains("literaw-ai"));
    assert!(!tree.contains("fault-injection"));
}
