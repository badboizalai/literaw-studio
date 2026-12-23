//! Running models (SPEC-M02): one `ai-pool` thread serves all requests by priority.
#![forbid(unsafe_code)]

pub mod fallback;
mod queue;

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    slice,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

use tokio_util::sync::CancellationToken;

pub use queue::{CoalesceKey, Priority};

use crate::{
    pool::{SessionPool, VideoMemory, dxgi_video_memory},
    provider::{ProviderPrefs, ProviderSelector, UserProviderPref},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, Precision, Provider, ResolvedModel, Session,
        TensorOwned, TensorView,
    },
};
use fallback::{ChangeReason, Fallback, RuntimeChanged};
use queue::{Next, Queue};

/// How often a waiting caller looks at its token.
const CANCEL_POLL: Duration = Duration::from_millis(20);
/// Plan §2.5: a frame slower than this while the AI runs holds background jobs back.
const SLOW_FRAME: Duration = Duration::from_millis(50);
const BACKGROUND_HOLD: Duration = Duration::from_millis(250);

/// What the service needs from the app. Everything is called on the `ai-pool` thread.
pub trait Host: Send + Sync + 'static {
    /// Called when the first session is needed, see [`SessionPool::new`].
    ///
    /// # Errors
    /// Fails if the runtime cannot be loaded; the next request tries again.
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError>;

    /// Called once, with the first model that is installed.
    fn selector(&self) -> ProviderSelector;

    /// `ModelRegistry::resolve`.
    ///
    /// # Errors
    /// Fails if the model may not run or is not installed.
    fn resolve(&self, model_id: &str, prefer: Precision) -> Result<ResolvedModel, AiError>;

    /// The current settings; a change applies to the next request (REQ-M02-22).
    fn prefs(&self) -> ProviderPrefs;

    /// The blocklist of the active model lock.
    fn blocklist(&self) -> Vec<BlocklistRule>;

    fn video_memory(&self, adapter_luid: u64) -> Option<VideoMemory> {
        dxgi_video_memory(adapter_luid)
    }

    /// Emits `ai://runtime-changed`.
    fn runtime_changed(&self, event: RuntimeChanged);
}

/// The render thread reports every frame here.
pub trait FrameListener: Send + Sync {
    fn frame_rendered(&self, took: Duration);
}

pub struct InferRequest<'a> {
    pub model_id: &'a str,
    pub inputs: Vec<TensorView<'a>>,
    pub priority: Priority,
    /// Latest-wins: cancels the request with the same key that waits or runs now. A job of many
    /// tiles may be between two of them, so cancel its token before starting a newer job.
    pub coalesce_key: Option<CoalesceKey>,
    pub cancel: CancellationToken,
}

#[derive(Debug)]
pub struct InferResult {
    pub outputs: Vec<TensorOwned>,
    /// What produced `outputs`.
    pub provider: Provider,
    pub precision: Precision,
    /// The GPU failed during this request.
    pub fell_back: bool,
    pub infer_ms: f32,
}

struct Job {
    model_id: String,
    inputs: Vec<TensorOwned>,
    cancel: CancellationToken,
    reply: SyncSender<Result<InferResult, AiError>>,
}

/// Create it with the first AI use, not at app start (REQ-M02-11).
pub struct InferenceService {
    queue: Arc<Queue<Job>>,
}

impl InferenceService {
    /// Starts the `ai-pool` thread. It ends after its current run when the service is dropped.
    ///
    /// # Errors
    /// Fails if the thread cannot be started.
    pub fn new(host: impl Host) -> Result<Self, AiError> {
        let queue = Arc::new(Queue::new());
        let jobs = Arc::clone(&queue);
        let worker = Worker::new(Arc::new(Models {
            host: Box::new(host),
            selector: OnceLock::new(),
            gpu_lost: AtomicBool::new(false),
        }));
        thread::Builder::new()
            .name("ai-pool".to_owned())
            .spawn(move || worker.work(&jobs))
            .map_err(|error| AiError::Runtime(format!("ai-pool: {}", error.kind())))?;
        Ok(Self { queue })
    }

    /// Runs one stage or tile and blocks until it is done. After a cancellation it returns within
    /// 200 ms, but a model run that has begun still finishes on the `ai-pool` thread.
    ///
    /// # Errors
    /// `Cancelled`, also if a newer request took over. A panic becomes [`AiError::Panic`]. A GPU
    /// failure is only returned if the CPU fails too (REQ-M02-13).
    #[allow(clippy::needless_pass_by_value)] // as in `contracts/ai_runtime.rs`
    pub fn infer(&self, request: InferRequest<'_>) -> Result<InferResult, AiError> {
        // A child, so that a newer request does not cancel the caller's whole job.
        let cancel = request.cancel.child_token();
        let (reply, result) = mpsc::sync_channel(1);
        let copy = |t: &TensorView<'_>| TensorOwned {
            name: t.name.to_owned(),
            shape: t.shape.to_vec(),
            data: t.data.to_vec(),
        };
        let job = Job {
            model_id: request.model_id.to_owned(),
            inputs: request.inputs.iter().map(copy).collect(),
            cancel: cancel.clone(),
            reply,
        };
        self.queue
            .push(request.priority, request.coalesce_key, cancel.clone(), job);
        loop {
            match result.recv_timeout(CANCEL_POLL) {
                Ok(result) => return result,
                // The queue drops only cancelled jobs.
                Err(RecvTimeoutError::Disconnected) => return Err(AiError::Cancelled),
                Err(RecvTimeoutError::Timeout) if cancel.is_cancelled() => {
                    return Err(AiError::Cancelled);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl FrameListener for InferenceService {
    fn frame_rendered(&self, took: Duration) {
        if took > SLOW_FRAME {
            self.queue.hold_background(BACKGROUND_HOLD);
        }
    }
}

impl Drop for InferenceService {
    fn drop(&mut self) {
        self.queue.close();
    }
}

struct Models {
    host: Box<dyn Host>,
    selector: OnceLock<ProviderSelector>,
    gpu_lost: AtomicBool,
}

impl Models {
    fn selector(&self) -> &ProviderSelector {
        self.selector.get_or_init(|| self.host.selector())
    }
}

/// Gives the pool a GPU session only if the canary passed (REQ-M02-12).
struct Checked {
    backend: Box<dyn InferenceBackend>,
    models: Arc<Models>,
}

impl InferenceBackend for Checked {
    fn name(&self) -> &'static str {
        self.backend.name()
    }

    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        self.backend.probe()
    }

    fn load(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        let Provider::DirectMl { adapter_luid } = provider else {
            return self.backend.load(model, provider, precision);
        };
        let host = &self.models.host;
        let session = self.models.selector().open(
            &*self.backend,
            |precision| host.resolve(&model.entry.id, precision),
            &host.blocklist(),
            &ProviderPrefs {
                pref: UserProviderPref::Gpu,
                adapter_luid: Some(*adapter_luid),
                force_fp32: precision == Precision::Fp32,
            },
        )?;
        let stats = session.stats();
        if stats.provider.as_ref() == Some(provider) && stats.precision == Some(precision) {
            Ok(session)
        } else {
            // `open` settled for less; the pool goes on with its own next candidate.
            Err(AiError::ProviderUnavailable("GPU check failed".into()))
        }
    }
}

/// Lives on the `ai-pool` thread.
struct Worker {
    models: Arc<Models>,
    pool: SessionPool,
    fallback: Fallback,
}

impl Worker {
    fn new(models: Arc<Models>) -> Self {
        let (init, memory, events) = (models.clone(), models.clone(), models.clone());
        let pool = SessionPool::new(
            move || {
                Ok(Box::new(Checked {
                    backend: init.host.backend()?,
                    models: Arc::clone(&init),
                }))
            },
            move |adapter_luid| memory.host.video_memory(adapter_luid),
            Instant::now,
        );
        let fallback = Fallback::new(move |event| {
            if event.reason == ChangeReason::DeviceLost {
                events.gpu_lost.store(true, Ordering::Relaxed);
            }
            events.host.runtime_changed(event);
        });
        Self {
            models,
            pool,
            fallback,
        }
    }

    fn work(&self, queue: &Queue<Job>) {
        let mut wake = None;
        loop {
            match queue.next(wake) {
                Next::Run(job) => {
                    // Unwind safe: the pool frees a session whose user panicked.
                    let result = catch_unwind(AssertUnwindSafe(|| self.serve(&job)));
                    // The caller is gone if it cancelled.
                    let _ = job.reply.send(result.unwrap_or(Err(AiError::Panic)));
                }
                Next::Wake => {}
                Next::Closed => return,
            }
            if self.models.gpu_lost.swap(false, Ordering::Relaxed) {
                self.pool.drop_gpu_sessions();
            }
            wake = self.pool.maintain();
        }
    }

    fn serve(&self, job: &Job) -> Result<InferResult, AiError> {
        let host = &self.models.host;
        let model_id = &*job.model_id;
        let resolve = |precision| host.resolve(model_id, precision);
        let entry = resolve(Precision::Fp32)?.entry;
        let selector = self.models.selector();
        let mut candidates = selector.candidates(&entry, &host.blocklist(), &host.prefs());
        let Some(cpu) = candidates.last().cloned() else {
            return Err(AiError::ProviderUnavailable("no candidates".into()));
        };
        if self.fallback.is_degraded(model_id) {
            candidates = vec![cpu.clone()];
        }

        let mut session = self.pool.acquire(&candidates, resolve)?;
        let stats = session.stats();
        let (Some(provider), Some(precision)) = (stats.provider.clone(), stats.precision) else {
            return Err(AiError::Runtime("session without a provider".into()));
        };
        let inputs: Vec<_> = job
            .inputs
            .iter()
            .map(|TensorOwned { name, shape, data }| TensorView { name, shape, data })
            .collect();
        let started = Instant::now();
        let result = self.fallback.run(
            model_id,
            &mut *session,
            || self.pool.acquire(slice::from_ref(&cpu), resolve),
            &inputs,
            &job.cancel,
        );
        let infer_ms = started.elapsed().as_secs_f32() * 1000.0;
        let run = match result {
            Ok(run) => run,
            Err(error) => {
                if !matches!(error, AiError::Cancelled) {
                    session.discard();
                }
                return Err(error);
            }
        };
        let (provider, precision) = if run.fell_back {
            session.discard();
            selector.mark_bad(&entry, &provider, precision, "runtime");
            cpu
        } else {
            (provider, precision)
        };
        Ok(InferResult {
            outputs: run.outputs,
            provider,
            precision,
            fell_back: run.fell_back,
            infer_ms,
        })
    }
}
