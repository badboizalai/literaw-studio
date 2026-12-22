//! ONNX Runtime 1.24.4 on the CPU, and with DirectML on Windows (ADR-013, REQ-M02-18).

use std::{
    borrow::Cow,
    ffi::{CStr, c_char},
    fs,
    path::{Path, PathBuf},
    ptr, slice,
    sync::{Mutex, PoisonError},
    time::Instant,
};

use ort::{
    AsPointer, LoadDynamicError,
    environment::Environment,
    session::{
        Session as OrtSession, SessionInputValue,
        builder::{GraphOptimizationLevel, SessionBuilder},
    },
    value::{Outlet, TensorElementType, TensorRef, ValueType},
};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::{
    provider::{cpu_threads, dxgi},
    runtime::{
        AiError, DType, InferenceBackend, Precision, Provider, ResolvedModel, Session,
        SessionStats, TensorOwned, TensorSpec, TensorView,
    },
};

/// Loads the ONNX Runtime library with the first session, not before (REQ-M02-15).
#[derive(Debug)]
pub struct OrtBackend {
    library: PathBuf,
}

impl OrtBackend {
    /// `library` is the bundled `onnxruntime.dll`, with `DirectML.dll` next to it. A process can
    /// load only one; once it is loaded, later backends share it.
    #[must_use]
    pub fn new(library: PathBuf) -> Self {
        Self { library }
    }
}

impl InferenceBackend for OrtBackend {
    fn name(&self) -> &'static str {
        "onnxruntime"
    }

    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        let gpus = dxgi::adapters().into_iter().filter(|a| !a.is_software);
        let mut providers: Vec<_> = gpus
            .map(|a| Provider::DirectMl {
                adapter_luid: a.luid,
            })
            .collect();
        providers.push(Provider::OrtCpu {
            threads: cpu_threads(),
        });
        Ok(providers)
    }

    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        let environment = environment(&self.library)?;
        let started = Instant::now();
        let bytes = read_verified(model)?;
        let threads = match provider {
            Provider::OrtCpu { threads } => *threads,
            // For the nodes DirectML leaves to the CPU.
            Provider::DirectMl { .. } => cpu_threads(),
        };
        let builder = OrtSession::builder(&environment)
            .map_err(failed)?
            .with_optimization_level(GraphOptimizationLevel::All)
            .map_err(failed)?
            .with_intra_threads(threads.into())
            .map_err(failed)?
            .with_config_entry("session.record_ep_graph_assignment_info", "1")
            .map_err(failed)?;
        let mut builder = match provider {
            Provider::OrtCpu { .. } => builder.with_deterministic_compute(true).map_err(failed)?,
            Provider::DirectMl { adapter_luid } => directml(builder, *adapter_luid)?,
        };
        let session = builder.commit_from_memory(&bytes).map_err(failed)?;
        let stats = SessionStats {
            create_ms: started.elapsed().as_secs_f32() * 1000.0,
            provider: Some(provider.clone()),
            precision: Some(precision),
            nodes_per_provider: nodes_per_provider(&session).map_err(failed)?,
            vram_delta_mb: None,
        };
        tracing::debug!(
            model_id = %model.entry.id, ?provider, ?precision, create_ms = stats.create_ms,
            nodes = ?stats.nodes_per_provider, "AI session created"
        );
        Ok(Box::new(Loaded {
            inputs: specs(session.inputs())?,
            outputs: specs(session.outputs())?,
            session,
            stats,
        }))
    }
}

/// `ort` allows one environment per process, so it is kept until the process ends. A failure is
/// not kept: the next call tries again.
fn environment(library: &Path) -> Result<Environment, AiError> {
    static LOADED: Mutex<Option<Environment>> = Mutex::new(None);
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(environment) = &*loaded {
        return Ok(environment.clone());
    }
    let environment = ort::init_from(library)
        .map_err(|error| {
            // The original text contains the path, which must not reach the log.
            AiError::ProviderUnavailable(match error {
                LoadDynamicError::BadVersion { version_str, .. } => {
                    format!("ONNX Runtime {version_str} is too old")
                }
                _ => "ONNX Runtime cannot be loaded".to_owned(),
            })
        })?
        .with_name("literaw")
        // Microsoft's builds report usage unless told not to.
        .with_telemetry(false)
        .build()
        .map_err(failed)?;
    Ok(loaded.insert(environment).clone())
}

/// Hashes the same bytes the session is made from, so nobody can swap the file after
/// `ModelRegistry::resolve` checked it.
fn read_verified(model: &ResolvedModel) -> Result<Vec<u8>, AiError> {
    let bytes = fs::read(&model.path)
        .map_err(|error| AiError::Runtime(format!("model file: {}", error.kind())))?;
    let sha256: [u8; 32] = Sha256::digest(&bytes).into();
    if sha256 != model.file.sha256 {
        return Err(AiError::Integrity {
            model_id: model.entry.id.clone(),
        });
    }
    Ok(bytes)
}

#[cfg(windows)]
fn directml(builder: SessionBuilder, adapter_luid: u64) -> Result<SessionBuilder, AiError> {
    let unavailable = |what: &str| AiError::ProviderUnavailable(what.to_owned());
    let device = dxgi::index_of(adapter_luid).ok_or_else(|| unavailable("adapter is gone"))?;
    let directml = ort::ep::DirectML::default().with_device_id(device).build();
    // DirectML supports neither memory patterns nor parallel execution.
    builder
        .with_memory_pattern(false)
        .map_err(failed)?
        .with_parallel_execution(false)
        .map_err(failed)?
        .with_execution_providers([directml.error_on_failure()])
        .map_err(failed)
}

#[cfg(not(windows))]
fn directml(_: SessionBuilder, _: u64) -> Result<SessionBuilder, AiError> {
    Err(AiError::ProviderUnavailable(
        "DirectML needs Windows".into(),
    ))
}

/// Keeps ONNX Runtime's text: `service::fallback` finds the code of a lost device in it.
#[allow(clippy::needless_pass_by_value)] // for `map_err`
fn failed<R>(error: ort::Error<R>) -> AiError {
    if error.code() == ort::ErrorCode::NotImplemented {
        AiError::UnsupportedOp(error.message().to_owned())
    } else {
        AiError::Runtime(error.message().to_owned())
    }
}

/// How many graph nodes each execution provider got.
fn nodes_per_provider(session: &OrtSession) -> ort::Result<Vec<(String, u32)>> {
    let api = ort::api();
    let check = |status| {
        // SAFETY: every status below comes straight from an ONNX Runtime call and is used once.
        unsafe { ort::Error::result_from_status(status) }
    };
    let (mut parts, mut len) = (ptr::null(), 0);
    // SAFETY: the session is alive and both out-parameters are live and writable.
    check(unsafe {
        (api.Session_GetEpGraphAssignmentInfo)(session.ptr(), &raw mut parts, &raw mut len)
    })?;
    let parts = if len == 0 {
        &[]
    } else {
        // SAFETY: on success `parts` points to `len` entries owned by the session.
        unsafe { slice::from_raw_parts(parts, len) }
    };
    let mut nodes: Vec<(String, u32)> = Vec::new();
    for &part in parts {
        let (mut name, mut list, mut count): (*const c_char, _, _) = (ptr::null(), ptr::null(), 0);
        // SAFETY: `part` belongs to the live session; the out-parameter is live and writable.
        check(unsafe { (api.EpAssignedSubgraph_GetEpName)(part, &raw mut name) })?;
        // SAFETY: as above.
        check(unsafe { (api.EpAssignedSubgraph_GetNodes)(part, &raw mut list, &raw mut count) })?;
        // SAFETY: on success `name` is a NUL-terminated string owned by the session.
        let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        match nodes.iter_mut().find(|(n, _)| *n == name) {
            Some((_, total)) => *total += count,
            None => nodes.push((name.into_owned(), count)),
        }
    }
    Ok(nodes)
}

fn specs(outlets: &[Outlet]) -> Result<Vec<TensorSpec>, AiError> {
    let spec = |outlet: &Outlet| {
        let ValueType::Tensor { ty, shape, .. } = outlet.dtype() else {
            return Err(AiError::UnsupportedOp(outlet.dtype().to_string()));
        };
        Ok(TensorSpec {
            name: outlet.name().to_owned(),
            shape: shape.to_vec(),
            dtype: match ty {
                TensorElementType::Float32 => DType::F32,
                TensorElementType::Float16 => DType::F16,
                TensorElementType::Uint8 => DType::U8,
                TensorElementType::Int64 => DType::I64,
                other => return Err(AiError::UnsupportedOp(other.to_string())),
            },
            layout: None,
        })
    };
    outlets.iter().map(spec).collect()
}

struct Loaded {
    session: OrtSession,
    stats: SessionStats,
    inputs: Vec<TensorSpec>,
    outputs: Vec<TensorSpec>,
}

impl Session for Loaded {
    // shortcut: f32 tensors only, ONNX Runtime rejects the rest. fp16 models are converted with
    // `keep_io_types` (plan §2.8); add conversions when a model needs f16, u8 or i64 inputs.
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        let inputs = inputs
            .iter()
            .map(|t| {
                let tensor = TensorRef::from_array_view((t.shape.to_vec(), t.data))?;
                Ok((Cow::from(t.name), SessionInputValue::from(tensor)))
            })
            .collect::<ort::Result<Vec<_>>>()
            .map_err(failed)?;
        let outputs = self.session.run(inputs).map_err(failed)?;
        let mut owned = Vec::with_capacity(outputs.len());
        for (name, value) in &outputs {
            let (shape, data) = value.try_extract_tensor::<f32>().map_err(failed)?;
            if !data.iter().fold(true, |ok, v| ok & v.is_finite()) {
                return Err(AiError::NonFinite);
            }
            owned.push(TensorOwned {
                name: name.to_owned(),
                shape: shape.to_vec(),
                data: data.to_vec(),
            });
        }
        Ok(owned)
    }

    fn stats(&self) -> &SessionStats {
        &self.stats
    }

    fn input_specs(&self) -> &[TensorSpec] {
        &self.inputs
    }

    fn output_specs(&self) -> &[TensorSpec] {
        &self.outputs
    }
}
