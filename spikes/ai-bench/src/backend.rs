//! Backend abstraction (draft of `InferenceBackend`, contracts/inference-backend.md) for the spike:
//! O3 = `ort` CPU EP, O1 = `ort` + DirectML EP (feature `directml`, Windows, untested here), O4 = `tract`.
use std::path::Path;

use crate::AiError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    OrtCpu,
    OrtDirectMl,
    Tract,
}

impl BackendKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ort-cpu" | "O3" => Some(Self::OrtCpu),
            "ort-dml" | "O1" => Some(Self::OrtDirectMl),
            "tract" | "O4" => Some(Self::Tract),
            _ => None,
        }
    }
    pub fn schema_name(self) -> &'static str {
        match self {
            Self::OrtCpu => "O3-ort-cpu",
            Self::OrtDirectMl => "O1-ort-directml",
            Self::Tract => "O4-tract",
        }
    }
}

/// One loaded model. Input is an NHWC f32 tensor; outputs are returned flattened, in graph output order.
pub trait Session {
    fn run(&mut self, input: &[f32], shape: [usize; 4]) -> Result<Vec<Vec<f32>>, AiError>;
    fn provider(&self) -> String;
}

fn check_finite(outs: &[Vec<f32>]) -> Result<(), AiError> {
    if outs.iter().any(|o| o.iter().any(|v| !v.is_finite())) {
        Err(AiError::NonFinite)
    } else {
        Ok(())
    }
}

fn rt<E: std::fmt::Display>(e: E) -> AiError {
    AiError::Runtime(e.to_string())
}

// ---------------------------------------------------------------- ONNX Runtime (CPU / DirectML)

pub struct OrtRuntime {
    env: ort::environment::Environment,
    pub version: String,
}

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

    pub fn load(
        &self,
        model: &Path,
        kind: BackendKind,
        threads: usize,
    ) -> Result<Box<dyn Session>, AiError> {
        use ort::session::{Session as OrtSession, builder::GraphOptimizationLevel};
        let mut b = OrtSession::builder(&self.env).map_err(rt)?;
        b = b
            .with_optimization_level(GraphOptimizationLevel::All)
            .map_err(|e| rt(&e))?;
        b = b.with_intra_threads(threads).map_err(|e| rt(&e))?;
        let provider = match kind {
            BackendKind::OrtCpu => "CPUExecutionProvider".to_owned(),
            BackendKind::OrtDirectMl => {
                if std::env::var_os("SPIKE_FORCE_GPU_FAIL").is_some_and(|v| v == "1") {
                    return Err(AiError::ProviderUnavailable(
                        "SPIKE_FORCE_GPU_FAIL=1".into(),
                    ));
                }
                b = register_directml(b)?;
                "DmlExecutionProvider".to_owned()
            }
            BackendKind::Tract => return Err(AiError::Runtime("not an ORT backend".into())),
        };
        let s = b.commit_from_file(model).map_err(rt)?;
        Ok(Box::new(OrtSess { s, provider }))
    }
}

#[cfg(feature = "directml")]
fn register_directml(
    b: ort::session::builder::SessionBuilder,
) -> Result<ort::session::builder::SessionBuilder, AiError> {
    use ort::ep::{DirectML, ExecutionProvider};
    // UNTESTED (no Windows/GPU in the Linux spike session): DXGI adapter selection by largest VRAM is not implemented;
    // SPIKE_DML_DEVICE selects an adapter index, default = DirectML's own default (device 0).
    let mut ep = DirectML::default();
    if let Some(id) = std::env::var("SPIKE_DML_DEVICE")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
    {
        ep = ep.with_device_id(id);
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
