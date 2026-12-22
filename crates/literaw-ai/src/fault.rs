//! Simulated GPU faults for tests (AC-M02-08). Never compiled into a shipped build.
#![forbid(unsafe_code)]

use std::{
    env::{self, VarError},
    str::FromStr,
};

use tokio_util::sync::CancellationToken;

use crate::runtime::{
    AiError, InferenceBackend, Precision, Provider, ResolvedModel, Session, SessionStats,
    TensorOwned, TensorSpec, TensorView,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Finite but wrong values, which only the canary can notice.
    CanaryMismatch,
    RunError,
    Nan,
    DeviceLost,
    Panic,
}

impl FromStr for Fault {
    type Err = AiError;

    fn from_str(s: &str) -> Result<Self, AiError> {
        Ok(match s {
            "canary_mismatch" => Self::CanaryMismatch,
            "run_error" => Self::RunError,
            "nan" => Self::Nan,
            "device_lost" => Self::DeviceLost,
            "panic" => Self::Panic,
            _ => return Err(AiError::Runtime(format!("unknown LITERAW_AI_FAULT {s:?}"))),
        })
    }
}

impl Fault {
    /// Reads `LITERAW_AI_FAULT`; `None` if it is not set.
    ///
    /// # Errors
    /// Fails on an unknown name, so a typo cannot pass for a successful test.
    pub fn from_env() -> Result<Option<Self>, AiError> {
        match env::var("LITERAW_AI_FAULT") {
            Ok(name) => name.parse().map(Some),
            Err(VarError::NotPresent) => Ok(None),
            Err(error) => Err(AiError::Runtime(format!("LITERAW_AI_FAULT: {error}"))),
        }
    }
}

/// Breaks every GPU run of `inner`; CPU sessions pass through unchanged.
pub struct FaultBackend<B> {
    pub inner: B,
    pub fault: Fault,
}

impl<B: InferenceBackend> InferenceBackend for FaultBackend<B> {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        self.inner.probe()
    }

    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        let inner = self.inner.load(model, provider, precision)?;
        Ok(match provider {
            Provider::OrtCpu { .. } => inner,
            Provider::DirectMl { .. } => Box::new(FaultSession {
                inner,
                fault: self.fault,
            }),
        })
    }
}

struct FaultSession {
    inner: Box<dyn Session>,
    fault: Fault,
}

impl Session for FaultSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        let broken: fn(&mut f32) = match self.fault {
            Fault::RunError => return Err(AiError::Runtime("injected run error".into())),
            Fault::DeviceLost => {
                return Err(AiError::Runtime("injected HRESULT 0x887a0005".into()));
            }
            Fault::Panic => panic!("injected panic"),
            Fault::Nan => |v| *v = f32::NAN,
            Fault::CanaryMismatch => |v| *v += 1.0,
        };
        let mut outputs = self.inner.run(inputs, cancel)?;
        outputs
            .iter_mut()
            .flat_map(|t| &mut t.data)
            .for_each(broken);
        Ok(outputs)
    }

    fn stats(&self) -> &SessionStats {
        self.inner.stats()
    }

    fn input_specs(&self) -> &[TensorSpec] {
        self.inner.input_specs()
    }

    fn output_specs(&self) -> &[TensorSpec] {
        self.inner.output_specs()
    }
}
