//! Inference backend traits (REQ-M02-18). No panics; failures are [`AiError`].

use std::{path::PathBuf, sync::Arc};

use tokio_util::sync::CancellationToken;

use super::{AiError, LockEntry, LockFile, Precision, TensorOwned, TensorSpec, TensorView};

/// ADR-013: no WinML or tract in 1.0.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Provider {
    /// Only for entries whose `requirements.providers` lists `directml` (DEC-052).
    DirectMl { adapter_luid: u64 },
    /// Default; always fp32.
    OrtCpu { threads: u16 },
}

/// For the memory cache and logs only, never part of a disk cache key (DEC-069).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderClass {
    Gpu,
    Cpu,
}

#[derive(Debug, Clone, Default)]
pub struct SessionStats {
    pub create_ms: f32,
    pub provider: Option<Provider>,
    pub precision: Option<Precision>,
    pub nodes_per_provider: Vec<(String, u32)>,
    pub vram_delta_mb: Option<f32>,
}

/// A lock file that passed gate and integrity checks and exists on disk.
#[derive(Debug, Clone)]
pub struct ResolvedModel {
    pub entry: Arc<LockEntry>,
    pub file: LockFile,
    pub path: PathBuf,
}

pub trait InferenceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    /// # Errors
    /// Fails if the runtime cannot be queried.
    fn probe(&self) -> Result<Vec<Provider>, AiError>;
    /// # Errors
    /// Fails if the session cannot be created on `provider`.
    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError>;
}

pub trait Session: Send {
    /// Returns [`AiError::NonFinite`] if any output has NaN or Inf (REQ-M02-13).
    ///
    /// # Errors
    /// Also fails on cancellation and on any runtime fault.
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError>;
    fn stats(&self) -> &SessionStats;
    fn input_specs(&self) -> &[TensorSpec];
    fn output_specs(&self) -> &[TensorSpec];
}
