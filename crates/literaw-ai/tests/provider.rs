//! SPEC-M02 T-M02-06: provider order, GPU health check and the ONNX Runtime backend.
//! The `#[ignore]`d tests need `ORT_DYLIB_PATH` (ONNX Runtime 1.24.4, ADR-013).

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use literaw_ai::{
    backend::OrtBackend,
    fault::{Fault, FaultBackend},
    provider::{AdapterInfo, HealthFile, ProviderPrefs, ProviderSelector, UserProviderPref},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, LockEntry, ModelLock, Precision, Provider,
        ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

use Precision::{Fp16, Fp32};

const DGPU: u64 = 1;
const IGPU: u64 = 2;
const CPU: u64 = 0;

fn adapter(luid: u64, dedicated_vram_mb: u32, is_integrated: bool) -> AdapterInfo {
    AdapterInfo {
        luid,
        vendor_id: if is_integrated { 0x8086 } else { 0x10de },
        device_id: 0x1f82,
        driver_version: "31.0.15.5222".to_owned(),
        name: "test".to_owned(),
        dedicated_vram_mb,
        is_integrated,
        is_software: false,
    }
}

fn laptop() -> Vec<AdapterInfo> {
    let warp = AdapterInfo {
        is_software: true,
        ..adapter(9, 0, false)
    };
    vec![adapter(IGPU, 512, true), warp, adapter(DGPU, 4096, false)]
}

fn lock(providers: &[&str], sha256: &str, blocklist: &Value) -> ModelLock {
    let file = |name: &str, precision: &str| {
        json!({"name": name, "sha256": sha256, "size": 1, "format": "onnx",
               "precision": precision})
    };
    let tensor = |name: &str| json!({"name": name, "shape": [1, 4], "dtype": "f32"});
    let lock = json!({
        "schema_version": 2, "lock_seq": 1, "generated_by": "test", "blocklist": blocklist,
        "models": [{
            "id": "m", "version": "1.0.0", "task": "other",
            "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-16"},
            "licenses": {}, "verdict": "GREEN", "commercial": "yes",
            "files": [file("m.fp16.onnx", "fp16"), file("m.onnx", "fp32")],
            "io": {"inputs": [tensor("x")], "outputs": [tensor("y")],
                   "canary": {"seed": 42, "tol_max_abs": 0.001}},
            "requirements": {"providers": providers},
            "notice_files": [], "ship": true, "dev_only": false,
        }],
    });
    ModelLock::parse(lock.to_string().as_bytes()).unwrap()
}

fn gpu_entry() -> LockEntry {
    lock(&["directml", "cpu"], &"0".repeat(64), &json!([]))
        .models
        .remove(0)
}

fn resolver(
    entry: LockEntry,
    path: PathBuf,
) -> impl Fn(Precision) -> Result<ResolvedModel, AiError> {
    let entry = Arc::new(entry);
    move |precision| {
        let file = entry.files.iter().find(|f| f.precision == Some(precision));
        Ok(ResolvedModel {
            file: file.unwrap().clone(),
            entry: Arc::clone(&entry),
            path: path.clone(),
        })
    }
}

fn fp16_allowed() -> ProviderPrefs {
    ProviderPrefs {
        force_fp32: false,
        ..ProviderPrefs::default()
    }
}

/// `(adapter LUID, or CPU, precision)`.
fn short((provider, precision): (Provider, Precision)) -> (u64, Precision) {
    match provider {
        Provider::DirectMl { adapter_luid } => (adapter_luid, precision),
        Provider::OrtCpu { .. } => (CPU, precision),
    }
}

struct Machine {
    dir: TempDir,
    adapters: Vec<AdapterInfo>,
}

impl Machine {
    fn new(adapters: Vec<AdapterInfo>) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            adapters,
        }
    }
    fn health_path(&self) -> PathBuf {
        self.dir.path().join("models/ai-health.json")
    }
    /// A new app launch: reads the health file again.
    fn launch(&self) -> ProviderSelector {
        ProviderSelector::new(self.adapters.clone(), HealthFile::open(self.health_path()))
    }
    fn order(
        &self,
        entry: &LockEntry,
        blocklist: &[BlocklistRule],
        prefs: &ProviderPrefs,
    ) -> Vec<(u64, Precision)> {
        let found = self.launch().candidates(entry, blocklist, prefs);
        found.into_iter().map(short).collect()
    }
    /// `(precision, status, reason)` of every entry in the health file.
    fn health(&self) -> Vec<(String, String, String)> {
        let file: Value = serde_json::from_slice(&fs::read(self.health_path()).unwrap()).unwrap();
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let entries = file["entries"].as_array().unwrap().iter();
        entries
            .map(|e| {
                (
                    text(&e["precision"]),
                    text(&e["status"]),
                    text(&e["reason"]),
                )
            })
            .collect()
    }
}

// TC-UNIT-AIRT-005
#[test]
fn provider_order() {
    let auto = ProviderPrefs::default();
    let pref = |pref| ProviderPrefs { pref, ..auto };
    let only = |luid| ProviderPrefs {
        adapter_luid: Some(luid),
        ..auto
    };
    let cpu_only = lock(&["cpu"], &"0".repeat(64), &json!([])).models.remove(0);
    let mut dynamic = gpu_entry();
    dynamic.io.as_mut().unwrap().inputs[0].shape[0] = -1;
    let mut no_io = gpu_entry();
    no_io.io = None;
    let both = Machine::new(laptop());
    let igpu = Machine::new(vec![adapter(IGPU, 512, true)]);
    let none = Machine::new(vec![]);
    let entry = gpu_entry();

    for (name, machine, entry, prefs, expected) in [
        (
            "dGPU + iGPU",
            &both,
            &entry,
            auto,
            vec![(DGPU, Fp32), (IGPU, Fp32), (CPU, Fp32)],
        ),
        (
            "gpu",
            &both,
            &entry,
            pref(UserProviderPref::Gpu),
            vec![(DGPU, Fp32), (IGPU, Fp32), (CPU, Fp32)],
        ),
        (
            "iGPU only",
            &igpu,
            &entry,
            auto,
            vec![(IGPU, Fp32), (CPU, Fp32)],
        ),
        ("no GPU", &none, &entry, auto, vec![(CPU, Fp32)]),
        (
            "pref cpu",
            &both,
            &entry,
            pref(UserProviderPref::Cpu),
            vec![(CPU, Fp32)],
        ),
        ("entry cpu, auto", &both, &cpu_only, auto, vec![(CPU, Fp32)]),
        (
            "entry cpu, gpu",
            &both,
            &cpu_only,
            pref(UserProviderPref::Gpu),
            vec![(CPU, Fp32)],
        ),
        (
            "fp16 allowed",
            &igpu,
            &entry,
            fp16_allowed(),
            vec![(IGPU, Fp16), (IGPU, Fp32), (CPU, Fp32)],
        ),
        // REQ-M02-25: the pipeline's or the chosen adapter, then the CPU.
        (
            "known adapter",
            &both,
            &entry,
            only(IGPU),
            vec![(IGPU, Fp32), (CPU, Fp32)],
        ),
        (
            "unplugged adapter",
            &both,
            &entry,
            only(77),
            vec![(CPU, Fp32)],
        ),
        (
            "software adapter",
            &both,
            &entry,
            only(9),
            vec![(CPU, Fp32)],
        ),
        // Nothing to compare with the CPU, so the GPU cannot be trusted.
        ("dynamic input", &both, &dynamic, auto, vec![(CPU, Fp32)]),
        ("no io", &both, &no_io, auto, vec![(CPU, Fp32)]),
    ] {
        assert_eq!(machine.order(entry, &[], &prefs), expected, "{name}");
    }
}

// TC-UNIT-AIRT-005: blocklist (REQ-M02-11)
#[test]
fn blocklist_rules() {
    let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
    let all = vec![(DGPU, Fp16), (DGPU, Fp32), (CPU, Fp32)];
    let no_fp16 = vec![(DGPU, Fp32), (CPU, Fp32)];
    let blocked = vec![(CPU, Fp32)];
    // The adapter is 0x10de:0x1f82 with driver 31.0.15.5222.
    for (rule, expected) in [
        (json!({}), &blocked),
        (json!({"vendor_id": "0x8086"}), &all),
        (json!({"vendor_id": "0x10DE"}), &blocked),
        (json!({"device_ids": ["0x0001"]}), &all),
        (json!({"device_ids": ["0x0001", "0x1F82"]}), &blocked),
        (json!({"precision": "fp16"}), &no_fp16),
        (json!({"precision": "all"}), &blocked),
        (json!({"models": ["other"]}), &all),
        (json!({"models": ["other", "m"]}), &blocked),
        (json!({"models": ["m@1.0.0"]}), &blocked),
        (json!({"driver_max": "31.0.15.5221"}), &all),
        (json!({"driver_max": "31.0.15.5222"}), &blocked),
        // Numbers, not text: 101 is newer than 15.
        (json!({"driver_max": "31.0.101.1"}), &blocked),
        (json!({"driver_min": "31.0.15.5223"}), &all),
        (
            json!({"driver_min": "31.0.15.5222", "driver_max": "32.0.0.0"}),
            &blocked,
        ),
    ] {
        let mut full = json!({"vendor_id": "0x10de", "reason": "test"});
        full.as_object_mut()
            .unwrap()
            .extend(rule.as_object().unwrap().clone());
        let lock = lock(&["directml"], &"0".repeat(64), &json!([full]));
        let order = machine.order(&lock.models[0], &lock.blocklist, &fp16_allowed());
        assert_eq!(&order, expected, "{rule}");
    }

    // An unknown driver cannot be shown to be outside a blocked range.
    let unknown = Machine::new(vec![AdapterInfo {
        driver_version: "unknown".to_owned(),
        ..adapter(DGPU, 4096, false)
    }]);
    let rule = json!([{"vendor_id": "0x10de", "driver_max": "1.0.0.0", "reason": "test"}]);
    let lock = lock(&["directml"], &"0".repeat(64), &rule);
    let order = unknown.order(&lock.models[0], &lock.blocklist, &ProviderPrefs::default());
    assert_eq!(order, blocked);
}

// TC-UNIT-AIRT-005: `ai-health.json` in the contract's format (`cdn-layout.md` §5)
#[test]
fn bad_and_leftover_pending_configurations_are_skipped() {
    let mut machine = Machine::new(laptop());
    let entry = gpu_entry();
    let record = |status: &str| {
        json!({"version": 1, "entries": [{
            "adapter": "ffff", "vendor": "0x10DE", "device": "0x1F82", "driver": "31.0.15.5222",
            "model": "m@1.0.0", "precision": "fp32", "status": status,
            "at": "2027-01-10T08:00:00Z",
        }]})
        .to_string()
    };
    fs::create_dir(machine.health_path().parent().unwrap()).unwrap();
    let with_dgpu = vec![(DGPU, Fp32), (IGPU, Fp32), (CPU, Fp32)];
    let without_dgpu = vec![(IGPU, Fp32), (CPU, Fp32)];
    let auto = ProviderPrefs::default();
    for (status, expected) in [
        ("ok", &with_dgpu),
        ("bad", &without_dgpu),
        // The process died while it tried this configuration.
        ("pending", &without_dgpu),
    ] {
        fs::write(machine.health_path(), record(status)).unwrap();
        assert_eq!(&machine.order(&entry, &[], &auto), expected, "{status}");
    }
    assert_eq!(
        machine.health(),
        [("fp32".into(), "bad".into(), "crash".into())]
    );

    // Matched without the LUID, which changes on every boot (CHG-0037).
    machine.adapters[2].luid = 5;
    assert_eq!(machine.order(&entry, &[], &auto), without_dgpu);
    // A new driver gets a new chance.
    machine.adapters[2].driver_version = "32.0.0.1".to_owned();
    assert_eq!(machine.order(&entry, &[], &auto)[0], (5, Fp32));

    fs::write(machine.health_path(), "{ broken").unwrap();
    assert_eq!(machine.order(&entry, &[], &auto)[0], (5, Fp32));
}

type Check = Box<dyn Fn(&Provider, Precision) -> Result<(), AiError> + Send + Sync>;

/// Doubles its input; `on_load` can observe or refuse a session.
struct Doubler {
    loads: Mutex<Vec<(u64, Precision)>>,
    on_load: Check,
}

impl Doubler {
    fn new(
        on_load: impl Fn(&Provider, Precision) -> Result<(), AiError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            loads: Mutex::default(),
            on_load: Box::new(on_load),
        }
    }
    fn healthy() -> Self {
        Self::new(|_, _| Ok(()))
    }
    fn take_loads(&self) -> Vec<(u64, Precision)> {
        std::mem::take(&mut *self.loads.lock().unwrap())
    }
}

struct DoublerSession(SessionStats);

impl InferenceBackend for Doubler {
    fn name(&self) -> &'static str {
        "doubler"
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
        assert_eq!(model.file.precision, Some(precision));
        let load = short((provider.clone(), precision));
        self.loads.lock().unwrap().push(load);
        (self.on_load)(provider, precision)?;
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
        _: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        let double = |t: &TensorView<'_>| {
            assert_eq!((t.name, t.shape, t.data.len()), ("x", &[1, 4][..], 4));
            TensorOwned {
                name: "y".to_owned(),
                shape: t.shape.to_vec(),
                data: t.data.iter().map(|v| v * 2.0).collect(),
            }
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

fn open(
    selector: &ProviderSelector,
    backend: &dyn InferenceBackend,
    prefs: &ProviderPrefs,
) -> (u64, Precision) {
    let resolve = resolver(gpu_entry(), PathBuf::new());
    let session = selector.open(backend, resolve, &[], prefs).unwrap();
    let stats = session.stats();
    short((stats.provider.clone().unwrap(), stats.precision.unwrap()))
}

fn is_gpu(provider: &Provider) -> bool {
    matches!(provider, Provider::DirectMl { .. })
}

// TC-UNIT-AIRT-005: the first GPU session is compared with the CPU, later ones are not.
#[test]
fn canary_runs_once_per_configuration() {
    let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
    let path = machine.health_path();
    let backend = Doubler::new(move |provider, _| {
        if is_gpu(provider) {
            // REQ-M02-12: on disk before the driver gets a chance to crash.
            let text = fs::read_to_string(&path).unwrap();
            assert!(
                text.contains("pending") || text.contains("\"ok\""),
                "{text}"
            );
        }
        Ok(())
    });
    let auto = ProviderPrefs::default();
    assert_eq!(open(&machine.launch(), &backend, &auto), (DGPU, Fp32));
    assert_eq!(backend.take_loads(), [(CPU, Fp32), (DGPU, Fp32)]);
    assert_eq!(
        machine.health(),
        [("fp32".into(), "ok".into(), String::new())]
    );

    assert_eq!(open(&machine.launch(), &backend, &auto), (DGPU, Fp32));
    assert_eq!(backend.take_loads(), [(DGPU, Fp32)]);
}

// TC-INT-AI-007: AC-M02-08 for the first session: right result, no crash, not tried again.
#[test]
fn a_faulty_gpu_ends_on_the_cpu_and_is_remembered() {
    for (fault, reason) in [
        (Fault::CanaryMismatch, "canary_mismatch"),
        (Fault::Nan, "canary_mismatch"),
        (Fault::RunError, "runtime"),
        (Fault::DeviceLost, "runtime"),
        (Fault::Panic, "panic"),
    ] {
        let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
        let backend = FaultBackend {
            inner: Doubler::healthy(),
            fault,
        };
        let prefs = fp16_allowed();
        assert_eq!(
            open(&machine.launch(), &backend, &prefs),
            (CPU, Fp32),
            "{fault:?}"
        );
        assert_eq!(
            backend.inner.take_loads(),
            [(CPU, Fp32), (DGPU, Fp16), (DGPU, Fp32)],
            "{fault:?}"
        );
        let bad = |precision: &str| (precision.to_owned(), "bad".to_owned(), reason.to_owned());
        assert_eq!(machine.health(), [bad("fp16"), bad("fp32")], "{fault:?}");

        // The next launch goes straight to the CPU, even if the GPU would work now.
        let healthy = Doubler::healthy();
        assert_eq!(open(&machine.launch(), &healthy, &prefs), (CPU, Fp32));
        assert_eq!(healthy.take_loads(), [(CPU, Fp32)]);
    }
}

// TC-UNIT-AIRT-005: REQ-M02-12, fp32 on the same adapter comes before the CPU.
#[test]
fn a_bad_fp16_falls_back_to_fp32_on_the_same_adapter() {
    let machine = Machine::new(laptop());
    let backend = Doubler::new(|_, precision| match precision {
        Fp16 => Err(AiError::ProviderUnavailable("no fp16".to_owned())),
        _ => Ok(()),
    });
    assert_eq!(
        open(&machine.launch(), &backend, &fp16_allowed()),
        (DGPU, Fp32)
    );
    assert_eq!(
        machine.health(),
        [
            ("fp16".into(), "bad".into(), "provider".into()),
            ("fp32".into(), "ok".into(), String::new())
        ]
    );
}

// TC-UNIT-AIRT-005: `ModelRegistry::resolve` answers fp32 when the fp16 file is not installed.
#[test]
fn a_missing_fp16_file_is_not_a_gpu_fault() {
    let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
    let backend = Doubler::healthy();
    let resolve = resolver(gpu_entry(), PathBuf::new());
    let session = machine
        .launch()
        .open(&backend, |_| resolve(Fp32), &[], &fp16_allowed())
        .unwrap();
    assert_eq!(session.stats().precision, Some(Fp32));
    assert_eq!(
        machine.health(),
        [("fp32".into(), "ok".into(), String::new())]
    );
}

// TC-UNIT-AIRT-005: without a `pending` record a driver crash would repeat on every launch.
#[test]
fn an_unwritable_health_file_keeps_the_gpu_off() {
    let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
    fs::write(machine.dir.path().join("models"), "a file, not a folder").unwrap();
    let backend = Doubler::healthy();
    let auto = ProviderPrefs::default();
    assert_eq!(open(&machine.launch(), &backend, &auto), (CPU, Fp32));
    assert_eq!(backend.take_loads(), [(CPU, Fp32)]);
}

// TC-INT-AI-007: a fault in a later run is remembered too (called with `Fallback`).
#[test]
fn mark_bad_survives_a_restart() {
    let machine = Machine::new(vec![adapter(DGPU, 4096, false)]);
    let entry = gpu_entry();
    let auto = ProviderPrefs::default();
    let selector = machine.launch();
    selector.mark_bad(&entry, &Provider::OrtCpu { threads: 1 }, Fp32, "ignored");
    assert_eq!(machine.order(&entry, &[], &auto)[0], (DGPU, Fp32));
    selector.mark_bad(
        &entry,
        &Provider::DirectMl { adapter_luid: DGPU },
        Fp32,
        "device_lost",
    );
    assert_eq!(selector.candidates(&entry, &[], &auto).len(), 1);
    assert_eq!(machine.order(&entry, &[], &auto), [(CPU, Fp32)]);
    assert_eq!(
        machine.health(),
        [("fp32".into(), "bad".into(), "device_lost".into())]
    );
}

// ---- ONNX Runtime ----

/// Protobuf field with a length-delimited payload.
fn bytes(field: u8, payload: &[u8]) -> Vec<u8> {
    let len = u8::try_from(payload.len()).unwrap();
    let mut out = vec![field << 3 | 2];
    if len >= 0x80 {
        out.push(len);
        out.push(1);
    } else {
        out.push(len);
    }
    out.extend(payload);
    out
}

/// `y = sqrt(x) + x` for `x: f32[1, 4]`, opset 17: NaN for a negative input.
fn onnx() -> Vec<u8> {
    let int = |field: u8, value: u8| vec![field << 3, value];
    let node = |inputs: &[&str], output: &str, op: &str| {
        let mut n: Vec<u8> = inputs.iter().flat_map(|i| bytes(1, i.as_bytes())).collect();
        n.extend(bytes(2, output.as_bytes()));
        n.extend(bytes(4, op.as_bytes()));
        bytes(1, &n)
    };
    let shape = [bytes(1, &int(1, 1)), bytes(1, &int(1, 4))].concat();
    let tensor = [int(1, 1), bytes(2, &shape)].concat();
    let value = |field: u8, name: &str| {
        let ty = bytes(2, &bytes(1, &tensor));
        bytes(field, &[bytes(1, name.as_bytes()), ty].concat())
    };
    let graph = [
        node(&["x"], "t", "Sqrt"),
        node(&["t", "x"], "y", "Add"),
        bytes(2, b"g"),
        value(11, "x"),
        value(12, "y"),
    ]
    .concat();
    [int(1, 8), bytes(7, &graph), bytes(8, &int(2, 17))].concat()
}

struct Installed {
    dir: TempDir,
    entry: LockEntry,
}

fn install(model: &[u8]) -> Installed {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("m.onnx"), model).unwrap();
    let digits: Vec<String> = Sha256::digest(model)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let entry = lock(&["directml", "cpu"], &digits.concat(), &json!([]))
        .models
        .remove(0);
    Installed { dir, entry }
}

impl Installed {
    fn resolve(&self) -> impl Fn(Precision) -> Result<ResolvedModel, AiError> + use<> {
        resolver(self.entry.clone(), self.dir.path().join("m.onnx"))
    }
}

fn ort() -> OrtBackend {
    OrtBackend::new(std::env::var_os("ORT_DYLIB_PATH").unwrap().into())
}

fn run(session: &mut dyn Session, data: &[f32]) -> Result<Vec<TensorOwned>, AiError> {
    let input = TensorView {
        name: "x",
        shape: &[1, 4],
        data,
    };
    session.run(&[input], &CancellationToken::new())
}

// TC-INT-AIRT-007 (CPU part): REQ-M02-18
#[test]
#[ignore = "needs ORT_DYLIB_PATH"]
fn ort_runs_a_model_on_the_cpu() {
    let installed = install(&onnx());
    let resolved = installed.resolve()(Fp32).unwrap();
    let provider = Provider::OrtCpu { threads: 2 };
    let mut session = ort().load(&resolved, &provider, Fp32).unwrap();

    let stats = session.stats();
    assert_eq!(stats.provider, Some(provider.clone()));
    assert_eq!(
        stats.nodes_per_provider,
        [("CPUExecutionProvider".to_owned(), 2)]
    );
    assert_eq!(session.input_specs()[0].name, "x");
    assert_eq!(session.output_specs()[0].shape, [1, 4]);

    let out = run(&mut *session, &[0.0, 1.0, 4.0, 9.0]).unwrap();
    assert_eq!(out[0].name, "y");
    assert_eq!(out[0].shape, [1, 4]);
    assert_eq!(out[0].data, [0.0, 2.0, 6.0, 12.0]);

    let nan = run(&mut *session, &[-1.0, 1.0, 1.0, 1.0]);
    assert!(matches!(nan, Err(AiError::NonFinite)));
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(session.run(&[], &cancel), Err(AiError::Cancelled)));
    let wrong_input = session.run(&[], &CancellationToken::new());
    assert!(matches!(wrong_input, Err(AiError::Runtime(_))));
}

// TC-INT-AIRT-007: review #247, the session is made from the bytes that were hashed.
#[test]
#[ignore = "needs ORT_DYLIB_PATH"]
fn ort_refuses_a_file_that_changed_after_resolve() {
    let installed = install(&onnx());
    let resolved = installed.resolve()(Fp32).unwrap();
    let mut other = onnx();
    other.push(0);
    fs::write(&resolved.path, other).unwrap();
    let got = ort().load(&resolved, &Provider::OrtCpu { threads: 1 }, Fp32);
    assert!(matches!(got.err(), Some(AiError::Integrity { model_id }) if model_id == "m"));
}

// TC-INT-AIRT-007: on a machine without a usable GPU everything ends on the CPU.
#[test]
#[ignore = "needs ORT_DYLIB_PATH"]
fn an_unknown_adapter_ends_on_the_cpu() {
    let machine = Machine::new(vec![adapter(u64::MAX, 4096, false)]);
    let installed = install(&onnx());
    let session = machine
        .launch()
        .open(&ort(), installed.resolve(), &[], &ProviderPrefs::default())
        .unwrap();
    assert!(!is_gpu(session.stats().provider.as_ref().unwrap()));
    assert_eq!(machine.health()[0].1, "bad");
}

#[cfg(windows)]
mod windows {
    use super::*;
    use literaw_ai::provider::dxgi;

    // TC-INT-AIRT-007: every real adapter passes the canary, the best one is used.
    #[test]
    #[ignore = "needs ORT_DYLIB_PATH and a GPU"]
    fn directml_runs_on_each_adapter() {
        let adapters = dxgi::adapters();
        println!("{adapters:#?}");
        let installed = install(&onnx());
        let gpus: Vec<_> = adapters.iter().filter(|a| !a.is_software).collect();
        assert!(!gpus.is_empty(), "no GPU on this machine");
        for gpu in gpus {
            let machine = Machine::new(adapters.clone());
            let prefs = ProviderPrefs {
                adapter_luid: Some(gpu.luid),
                ..ProviderPrefs::default()
            };
            let mut session = machine
                .launch()
                .open(&ort(), installed.resolve(), &[], &prefs)
                .unwrap();
            println!("{}: {:?}", gpu.name, session.stats());
            let provider = session.stats().provider.clone();
            assert_eq!(
                provider,
                Some(Provider::DirectMl {
                    adapter_luid: gpu.luid
                }),
                "{}: {:?}",
                gpu.name,
                machine.health()
            );
            assert_eq!(
                session.stats().nodes_per_provider[0].0,
                "DmlExecutionProvider"
            );
            let out = run(&mut *session, &[0.0, 1.0, 4.0, 9.0]).unwrap();
            for (got, want) in out[0].data.iter().zip([0.0, 2.0, 6.0, 12.0]) {
                assert!((got - want).abs() < 1e-3, "{}: {got} vs {want}", gpu.name);
            }
        }
    }

    // TC-INT-AIRT-007: DirectML refuses WARP (ADR-013 §6), and the selector never offers it.
    #[test]
    #[ignore = "needs ORT_DYLIB_PATH"]
    fn warp_ends_on_the_cpu() {
        let mut adapters = dxgi::adapters();
        adapters.retain(|a| a.is_software);
        let warp = adapters[0].luid;
        let installed = install(&onnx());
        let direct = ort().load(
            &installed.resolve()(Fp32).unwrap(),
            &Provider::DirectMl { adapter_luid: warp },
            Fp32,
        );
        println!("{:?}", direct.as_ref().err());
        assert!(direct.is_err());

        let session = Machine::new(adapters)
            .launch()
            .open(&ort(), installed.resolve(), &[], &ProviderPrefs::default())
            .unwrap();
        assert!(!is_gpu(session.stats().provider.as_ref().unwrap()));
    }
}

// TC-INT-AIRT-007: a missing runtime is an error, not a panic (`ort` panics by default).
#[test]
fn a_missing_runtime_is_an_error() {
    let installed = install(b"");
    let backend = OrtBackend::new(Path::new("/nonexistent/onnxruntime").into());
    let got = backend.load(
        &installed.resolve()(Fp32).unwrap(),
        &Provider::OrtCpu { threads: 1 },
        Fp32,
    );
    let error = got.err().unwrap();
    assert!(matches!(error, AiError::ProviderUnavailable(_)));
    assert!(
        !error.to_string().contains("nonexistent"),
        "no paths in logs"
    );
}
