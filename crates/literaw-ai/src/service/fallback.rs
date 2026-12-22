//! Repeats a failed GPU run on the CPU and keeps the model there (REQ-M02-13).

use std::{
    collections::HashSet,
    ops::DerefMut,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Mutex, MutexGuard, PoisonError},
};

use tokio_util::sync::CancellationToken;

use crate::runtime::{AiError, Provider, ProviderClass, Session, TensorOwned, TensorView};

/// The `reason` of `ai://runtime-changed`, as far as a failed run can cause it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeReason {
    CpuFallback,
    DeviceLost,
}

/// Payload of `ai://runtime-changed` (`ipc-ai.md`); the app emits the event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeChanged {
    /// What the model runs on from now on.
    pub provider: ProviderClass,
    pub reason: ChangeReason,
    pub model_id: String,
}

#[derive(Debug)]
pub struct RunOutput {
    pub outputs: Vec<TensorOwned>,
    /// The outputs come from the CPU session, not from the one passed in.
    pub fell_back: bool,
}

/// Which models lost the GPU. Keep one for the whole app session.
pub struct Fallback {
    degraded: Mutex<HashSet<String>>,
    on_change: Box<dyn Fn(RuntimeChanged) + Send + Sync>,
}

impl Fallback {
    /// `on_change` is called once per degraded model, on the thread that runs the model.
    pub fn new(on_change: impl Fn(RuntimeChanged) + Send + Sync + 'static) -> Self {
        Self {
            degraded: Mutex::default(),
            on_change: Box::new(on_change),
        }
    }

    fn degraded(&self) -> MutexGuard<'_, HashSet<String>> {
        self.degraded.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `model_id` must stay on the CPU. Ask before creating a GPU session.
    #[must_use]
    pub fn is_degraded(&self, model_id: &str) -> bool {
        self.degraded().contains(model_id)
    }

    /// Runs `session`. If it is a GPU session and fails, or the model is already degraded, the
    /// request runs once on the session from `load_cpu`. Drop `session` after a fallback.
    ///
    /// # Errors
    /// `Cancelled`, or the failure of the CPU run. A panic becomes [`AiError::Panic`].
    pub fn run<S: DerefMut<Target = dyn Session>>(
        &self,
        model_id: &str,
        session: &mut dyn Session,
        load_cpu: impl FnOnce() -> Result<S, AiError>,
        inputs: &[TensorView<'_>],
        cancel: &CancellationToken,
    ) -> Result<RunOutput, AiError> {
        let on_cpu = matches!(session.stats().provider, Some(Provider::OrtCpu { .. }));
        if on_cpu || !self.is_degraded(model_id) {
            match attempt(|| session.run(inputs, cancel)) {
                Ok(outputs) => {
                    return Ok(RunOutput {
                        outputs,
                        fell_back: false,
                    });
                }
                // An aborted run may report any error; it is not the GPU's fault.
                Err(_) if cancel.is_cancelled() => return Err(AiError::Cancelled),
                Err(error) if on_cpu || matches!(error, AiError::Cancelled) => return Err(error),
                Err(error) => self.degrade(model_id, &error),
            }
        }
        let outputs = attempt(|| load_cpu()?.run(inputs, cancel))?;
        Ok(RunOutput {
            outputs,
            fell_back: true,
        })
    }

    fn degrade(&self, model_id: &str, error: &AiError) {
        tracing::warn!(model_id, %error, "GPU run failed, the model moves to the CPU");
        let is_new = self.degraded().insert(model_id.to_owned());
        if is_new {
            (self.on_change)(RuntimeChanged {
                provider: ProviderClass::Cpu,
                reason: if is_device_lost(error) {
                    ChangeReason::DeviceLost
                } else {
                    ChangeReason::CpuFallback
                },
                model_id: model_id.to_owned(),
            });
        }
    }
}

/// One run without panics and without NaN or Inf in the result.
fn attempt(
    run: impl FnOnce() -> Result<Vec<TensorOwned>, AiError>,
) -> Result<Vec<TensorOwned>, AiError> {
    // Unwind safe: a session that panicked is dropped, see `Fallback::run`.
    let outputs = catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(AiError::Panic))?;
    // No early exit inside a tensor, so the loop vectorises.
    let finite = |t: &TensorOwned| t.data.iter().fold(true, |ok, v| ok & v.is_finite());
    if outputs.iter().all(finite) {
        Ok(outputs)
    } else {
        Err(AiError::NonFinite)
    }
}

/// ONNX Runtime reports a lost device only as a DXGI code in the message text:
/// `DEVICE_REMOVED`, `DEVICE_HUNG`, `DEVICE_RESET`, `DRIVER_INTERNAL_ERROR`.
fn is_device_lost(error: &AiError) -> bool {
    let AiError::Runtime(message) = error else {
        return false;
    };
    let message = message.to_ascii_uppercase();
    ["887A0005", "887A0006", "887A0007", "887A0020"]
        .iter()
        .any(|code| message.contains(code))
}
