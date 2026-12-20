//! Backend abstraction (draft of `InferenceBackend`, contracts/inference-backend.md) for the spike:
//! O3 = `ort` CPU EP, O1 = `ort` + DirectML EP (feature `directml`, Windows), O2 = WinML (feature `winml`, Windows), O4 = `tract`.
#[cfg(feature = "winml")]
pub mod winml;

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::Value;

use crate::AiError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    OrtCpu,
    OrtDirectMl,
    WinMl,
    Tract,
}

impl BackendKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ort-cpu" | "O3" => Some(Self::OrtCpu),
            "ort-dml" | "O1" => Some(Self::OrtDirectMl),
            "winml" | "O2" => Some(Self::WinMl),
            "tract" | "O4" => Some(Self::Tract),
            _ => None,
        }
    }
    pub fn schema_name(self) -> &'static str {
        match self {
            Self::OrtCpu => "O3-ort-cpu",
            Self::OrtDirectMl => "O1-ort-directml",
            Self::WinMl => "O2-winml",
            Self::Tract => "O4-tract",
        }
    }
}

/// One loaded model. Input is an NHWC f32 tensor; outputs are returned flattened, in graph output order.
pub trait Session: Send {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError>;
    fn provider(&self) -> String;
}

/// Factory creating a fallback (CPU) session on demand if GPU inference fails or returns NaN/Inf.
pub type FallbackFactory = Box<dyn FnOnce() -> Result<Box<dyn Session>, AiError> + Send>;

/// Wraps a primary session (e.g. DirectML) with a lazy CPU fallback factory so runtime GPU errors
/// or non-finite outputs (`AiError::NonFinite`) automatically fall back to CPU without panicking
/// (REQ-F03-06, TC-INT-SPKAI-004).
pub struct FallbackSession {
    sess: Box<dyn Session>,
    fallback_factory: Option<FallbackFactory>,
    fallback_reason: Option<String>,
}

impl FallbackSession {
    pub fn new(
        sess: Box<dyn Session>,
        fallback_reason: Option<String>,
        fallback_factory: Option<FallbackFactory>,
    ) -> Self {
        Self {
            sess,
            fallback_factory,
            fallback_reason,
        }
    }

    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback_reason.as_deref()
    }
}

impl Session for FallbackSession {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
        match self.sess.run(input, shape) {
            Ok(v) => Ok(v),
            Err(
                e @ (AiError::NonFinite | AiError::Runtime(_) | AiError::ProviderUnavailable(_)),
            ) if self.fallback_factory.is_some() => {
                let reason = e.to_string();
                let Some(factory) = self.fallback_factory.take() else {
                    return Err(e);
                };
                self.sess = factory()?;
                self.fallback_reason = Some(reason);
                self.sess.run(input, shape)
            }
            Err(e) => Err(e),
        }
    }

    fn provider(&self) -> String {
        self.sess.provider()
    }
}

pub(crate) fn check_finite(outs: &[Vec<f32>]) -> Result<(), AiError> {
    if outs.iter().any(|o| o.iter().any(|v| !v.is_finite())) {
        Err(AiError::NonFinite)
    } else {
        Ok(())
    }
}

fn rt<E: std::fmt::Display>(e: E) -> AiError {
    AiError::Runtime(e.to_string())
}

/// Parses an ONNX Runtime Chrome-trace profiling JSON array and counts `Node` events per EP.
pub fn parse_profile_nodes(json_bytes: &[u8]) -> Result<BTreeMap<String, u64>, AiError> {
    let events: Vec<Value> = serde_json::from_slice(json_bytes).map_err(rt)?;
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for ev in &events {
        if ev.get("cat").and_then(Value::as_str) != Some("Node") {
            continue;
        }
        let provider = ev
            .get("args")
            .and_then(|a| a.get("provider"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        *counts.entry(provider.to_owned()).or_insert(0) += 1;
    }
    Ok(counts)
}

// ---------------------------------------------------------------- ONNX Runtime (CPU / DirectML)

pub struct OrtRuntime {
    env: ort::environment::Environment,
    pub version: String,
}

static PROFILE_SEQ: AtomicU64 = AtomicU64::new(0);

impl OrtRuntime {
    /// Loads the ORT shared library from `lib` (or `ORT_DYLIB_PATH`) and creates the global environment.
    pub fn init(lib: Option<&Path>) -> Result<Self, AiError> {
        let path = match lib {
            Some(p) => p.to_path_buf(),
            None => std::env::var_os("ORT_DYLIB_PATH")
                .map(Into::into)
                .ok_or_else(|| AiError::ProviderUnavailable("ORT_DYLIB_PATH not set".into()))?,
        };
        let env = ort::init_from(&path)
            .map_err(rt)?
            .with_name("spike-ai-bench")
            .build()
            .map_err(rt)?;
        let version = ort::info().to_owned();
        Ok(Self { env, version })
    }

    fn build_session(
        &self,
        model: &Path,
        kind: BackendKind,
        threads: usize,
        device_id: Option<u32>,
        profile_prefix: Option<&Path>,
    ) -> Result<(ort::session::Session, String), AiError> {
        use ort::session::{Session as OrtSession, builder::GraphOptimizationLevel};
        let mut b = OrtSession::builder(&self.env).map_err(rt)?;
        b = b
            .with_optimization_level(GraphOptimizationLevel::All)
            .map_err(|e| rt(&e))?;
        b = b.with_intra_threads(threads).map_err(|e| rt(&e))?;
        if let Some(prefix) = profile_prefix {
            b = b.with_profiling(prefix).map_err(|e| rt(&e))?;
        }
        let provider = match kind {
            BackendKind::OrtCpu => "CPUExecutionProvider".to_owned(),
            BackendKind::OrtDirectMl => {
                if std::env::var_os("SPIKE_FORCE_GPU_FAIL").is_some_and(|v| v == "1") {
                    return Err(AiError::ProviderUnavailable(
                        "SPIKE_FORCE_GPU_FAIL=1".into(),
                    ));
                }
                // DirectML EP requires sequential execution and disabled memory pattern.
                b = b.with_memory_pattern(false).map_err(|e| rt(&e))?;
                b = b.with_parallel_execution(false).map_err(|e| rt(&e))?;
                b = register_directml(b, device_id)?;
                "DmlExecutionProvider".to_owned()
            }
            BackendKind::Tract | BackendKind::WinMl => {
                return Err(AiError::Runtime("not an ORT backend".into()));
            }
        };
        let s = b.commit_from_file(model).map_err(rt)?;
        Ok((s, provider))
    }

    pub fn load(
        &self,
        model: &Path,
        kind: BackendKind,
        threads: usize,
        device_id: Option<u32>,
    ) -> Result<Box<dyn Session>, AiError> {
        let (s, provider) = self.build_session(model, kind, threads, device_id, None)?;
        Ok(Box::new(OrtSess { s, provider }))
    }

    /// Runs a single profiled inference in a dedicated session to collect exact `nodes_per_provider`
    /// counts without adding profiling overhead to the timed benchmark session (REQ-F03-05).
    pub fn profile_nodes(
        &self,
        model: &Path,
        kind: BackendKind,
        threads: usize,
        device_id: Option<u32>,
        input: &[f32],
        shape: [usize; 4],
    ) -> Result<BTreeMap<String, u64>, AiError> {
        let seq = PROFILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let prefix = std::env::temp_dir().join(format!(
            "spike_ai_bench_prof_{}_{}",
            std::process::id(),
            seq
        ));
        let (mut s, _) = self.build_session(model, kind, threads, device_id, Some(&prefix))?;
        let dims: Vec<i64> = shape.iter().map(|&d| d as i64).collect();
        let t = ort::value::Tensor::from_array((dims, input.to_vec())).map_err(rt)?;
        let _ = s.run(ort::inputs![t]).map_err(rt)?;
        let profile_file = s.end_profiling().map_err(rt)?;
        let bytes = fs::read(&profile_file).map_err(rt)?;
        let _ = fs::remove_file(&profile_file);
        parse_profile_nodes(&bytes)
    }
}

#[cfg(feature = "directml")]
fn register_directml(
    b: ort::session::builder::SessionBuilder,
    device_id: Option<u32>,
) -> Result<ort::session::builder::SessionBuilder, AiError> {
    use ort::ep::{DirectML, ExecutionProvider};
    let mut ep = DirectML::default();
    let chosen = device_id.or_else(|| {
        std::env::var("SPIKE_DML_DEVICE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
    });
    if let Some(id) = chosen {
        ep = ep.with_device_id(id as i32);
    }
    if !DirectML::is_available().map_err(rt)? {
        return Err(AiError::ProviderUnavailable(
            "DirectML EP not in this ORT build".into(),
        ));
    }
    b.with_execution_providers([ep.build().error_on_failure()])
        .map_err(|e| rt(&e))
}

#[cfg(not(feature = "directml"))]
fn register_directml(
    _b: ort::session::builder::SessionBuilder,
    _device_id: Option<u32>,
) -> Result<ort::session::builder::SessionBuilder, AiError> {
    Err(AiError::ProviderUnavailable(
        "built without the `directml` feature (Windows only)".into(),
    ))
}

struct OrtSess {
    s: ort::session::Session,
    provider: String,
}

impl Session for OrtSess {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
        let dims: Vec<i64> = shape.iter().map(|&d| d as i64).collect();
        let t = ort::value::Tensor::from_array((dims, input.to_vec())).map_err(rt)?;
        let outs = self.s.run(ort::inputs![t]).map_err(rt)?;
        let mut v = Vec::with_capacity(outs.len());
        for i in 0..outs.len() {
            let (_, data) = outs[i].try_extract_tensor::<f32>().map_err(rt)?;
            v.push(data.to_vec());
        }
        check_finite(&v)?;
        Ok(v)
    }
    fn provider(&self) -> String {
        self.provider.clone()
    }
}

// ---------------------------------------------------------------- tract (pure Rust CPU)

pub fn load_tract(model: &Path, shape: [usize; 4]) -> Result<Box<dyn Session>, AiError> {
    use tract_onnx::prelude::*;
    let m = tract_onnx::onnx()
        .model_for_path(model)
        .map_err(rt)?
        .with_input_fact(0, f32::fact(shape).into())
        .map_err(rt)?
        .into_optimized()
        .map_err(|e| AiError::UnsupportedOp(e.to_string()))?
        .into_runnable()
        .map_err(rt)?;
    Ok(Box::new(TractSess { m }))
}

struct TractSess {
    m: std::sync::Arc<tract_onnx::prelude::TypedRunnableModel>,
}

impl Session for TractSess {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
        use tract_onnx::prelude::*;
        let t = Tensor::from_shape(&shape, input).map_err(rt)?;
        let outs = self.m.run(tvec!(t.into())).map_err(rt)?;
        let v: Vec<Vec<f32>> = outs
            .iter()
            .map(|o| {
                o.to_plain_array_view::<f32>()
                    .map(|a| a.iter().copied().collect())
                    .map_err(rt)
            })
            .collect::<Result<_, _>>()?;
        check_finite(&v)?;
        Ok(v)
    }
    fn provider(&self) -> String {
        "tract-cpu".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockGpuNan;
    impl Session for MockGpuNan {
        fn run(&mut self, _input: &[f32], _shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
            let outs = vec![vec![1.0, f32::NAN, 3.0]];
            check_finite(&outs)?;
            Ok(outs)
        }
        fn provider(&self) -> String {
            "DmlExecutionProvider".into()
        }
    }

    struct MockCpuOk;
    impl Session for MockCpuOk {
        fn run(&mut self, _input: &[f32], _shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError> {
            Ok(vec![vec![1.0, 2.0, 3.0]])
        }
        fn provider(&self) -> String {
            "CPUExecutionProvider".into()
        }
    }

    // TC-INT-SPKAI-004: NaN output from GPU session automatically falls back to CPU without crash
    #[test]
    fn nonfinite_gpu_output_triggers_cpu_fallback_without_panic() {
        let mut s = FallbackSession::new(
            Box::new(MockGpuNan),
            None,
            Some(Box::new(|| Ok(Box::new(MockCpuOk) as Box<dyn Session>))),
        );
        assert_eq!(s.provider(), "DmlExecutionProvider");
        assert_eq!(s.fallback_reason(), None);

        let out = s.run(&[0.0], [1, 1, 1, 1]).unwrap();
        assert_eq!(out, vec![vec![1.0, 2.0, 3.0]]);
        assert_eq!(s.provider(), "CPUExecutionProvider");
        assert_eq!(s.fallback_reason(), Some("non-finite output"));
    }

    // TC-INT-SPKAI-004: non-finite guard rejects NaN and Inf
    #[test]
    fn check_finite_rejects_nan_and_inf() {
        assert!(check_finite(&[vec![0.0, 1.0, -2.5]]).is_ok());
        assert!(matches!(
            check_finite(&[vec![0.0, f32::NAN]]),
            Err(AiError::NonFinite)
        ));
        assert!(matches!(
            check_finite(&[vec![f32::INFINITY]]),
            Err(AiError::NonFinite)
        ));
    }

    // TC-INT-SPKAI-005: BackendKind parses O2 / winml to O2-winml schema name
    #[test]
    fn backend_kind_parses_winml() {
        assert_eq!(BackendKind::parse("winml"), Some(BackendKind::WinMl));
        assert_eq!(BackendKind::parse("O2"), Some(BackendKind::WinMl));
        assert_eq!(BackendKind::WinMl.schema_name(), "O2-winml");
    }

    #[test]
    fn parse_profile_nodes_counts_providers() {
        let raw = br#"[
            {"cat":"Session","name":"model_loading_uri","args":{}},
            {"cat":"Node","name":"Conv_0","args":{"provider":"DmlExecutionProvider"}},
            {"cat":"Node","name":"Conv_1","args":{"provider":"DmlExecutionProvider"}},
            {"cat":"Node","name":"Cast_0","args":{"provider":"CPUExecutionProvider"}}
        ]"#;
        let counts = parse_profile_nodes(raw).unwrap();
        assert_eq!(counts.get("DmlExecutionProvider"), Some(&2));
        assert_eq!(counts.get("CPUExecutionProvider"), Some(&1));
        assert_eq!(counts.len(), 2);
    }
}
