//! Keeps at most two model sessions ready and frees them when idle (REQ-M02-14, REQ-M02-15).

mod budget;

use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};

pub use budget::{VideoMemory, VramBudgeter, dxgi_video_memory};

use crate::runtime::{AiError, InferenceBackend, Precision, Provider, ResolvedModel, Session};

const MAX_RESIDENT: usize = 2;
const IDLE_LIMIT: Duration = Duration::from_mins(1);

type Init = Box<dyn Fn() -> Result<Box<dyn InferenceBackend>, AiError> + Send + Sync>;

/// Use it from the `ai-pool` thread: [`acquire`](Self::acquire) loads DLLs and models.
pub struct SessionPool {
    init: Init,
    backend: OnceLock<Box<dyn InferenceBackend>>,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    vram: VramBudgeter,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Least recently used first.
    entries: Vec<Entry>,
    next_id: u64,
    /// MB by file hash, for files that took more than their lock entry says.
    measured: HashMap<[u8; 32], u32>,
}

struct Entry {
    id: u64,
    model_id: String,
    sha256: [u8; 32],
    provider: Provider,
    /// `None` while a [`PooledSession`] has it.
    session: Option<Box<dyn Session>>,
    last_used: Instant,
    /// Free it when it comes back.
    doomed: bool,
}

impl Entry {
    fn adapter(&self) -> Option<u64> {
        adapter(&self.provider)
    }
}

/// `None` for the CPU.
fn adapter(provider: &Provider) -> Option<u64> {
    match provider {
        Provider::DirectMl { adapter_luid } => Some(*adapter_luid),
        Provider::OrtCpu { .. } => None,
    }
}

fn busy() -> AiError {
    AiError::Runtime("all pooled sessions are in use".into())
}

impl SessionPool {
    /// `init` loads the runtime DLLs; it first runs when a session is needed. The app passes
    /// [`dxgi_video_memory`] and [`Instant::now`] for the other two.
    pub fn new(
        init: impl Fn() -> Result<Box<dyn InferenceBackend>, AiError> + Send + Sync + 'static,
        video_memory: impl Fn(u64) -> Option<VideoMemory> + Send + Sync + 'static,
        clock: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        Self {
            init: Box::new(init),
            backend: OnceLock::new(),
            clock: Box::new(clock),
            vram: VramBudgeter::new(Box::new(video_memory)),
            state: Mutex::default(),
        }
    }

    #[must_use]
    pub fn vram(&self) -> &VramBudgeter {
        &self.vram
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A session on the first of `candidates` that loads. A GPU without room for the model is
    /// passed over, so end the list with the CPU (DEC-035). `resolve` finds the file for a
    /// precision, see `ModelRegistry::resolve`.
    ///
    /// # Errors
    /// The error of `resolve`, or else of the last candidate.
    pub fn acquire(
        &self,
        candidates: &[(Provider, Precision)],
        resolve: impl Fn(Precision) -> Result<ResolvedModel, AiError>,
    ) -> Result<PooledSession<'_>, AiError> {
        let mut last = AiError::ProviderUnavailable("no candidates".into());
        for (provider, precision) in candidates {
            let model = resolve(*precision)?;
            // `resolve` may fall back to the fp32 file.
            let precision = model.file.precision.unwrap_or(*precision);
            match self.checkout(&model, provider, precision) {
                Ok(session) => return Ok(session),
                Err(error) => {
                    tracing::info!(model_id = model.entry.id, ?provider, %error, "provider skipped");
                    last = error;
                }
            }
        }
        Err(last)
    }

    fn checkout(
        &self,
        model: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<PooledSession<'_>, AiError> {
        let model_id = &model.entry.id;
        let on_gpu = adapter(provider).is_some();
        // Held while loading, so sessions are created one at a time (DEC-035).
        let mut guard = self.state();
        let state = &mut *guard;

        let same = |e: &Entry| e.model_id == *model_id && e.adapter().is_some() == on_gpu;
        if let Some(i) = state.entries.iter().position(same) {
            let entry = &mut state.entries[i];
            if entry.session.is_none() {
                return Err(busy());
            }
            if entry.sha256 == model.file.sha256 && entry.provider == *provider {
                return Ok(PooledSession {
                    pool: self,
                    id: entry.id,
                    session: entry.session.take(),
                });
            }
            // Another version, precision or adapter.
            self.free(state, i);
        }

        let backend = if let Some(backend) = self.backend.get() {
            backend
        } else {
            let backend = (self.init)()?;
            self.backend.get_or_init(|| backend)
        };
        let mut reserved = 0;
        if let Some(luid) = adapter(provider) {
            self.vram.refresh(luid, (self.clock)());
            reserved = self.estimate(state, model)?;
        }
        while state.entries.len() >= MAX_RESIDENT {
            self.free_oldest(state, |_| true).ok_or_else(busy)?;
        }
        while on_gpu && !self.vram.try_reserve(model_id, reserved) {
            self.free_oldest(state, |e| e.adapter().is_some())
                .ok_or(AiError::Vram)?;
        }

        let load = || backend.load(model, provider, precision);
        let session = catch_unwind(AssertUnwindSafe(load))
            .unwrap_or(Err(AiError::Panic))
            .and_then(|session| {
                if on_gpu {
                    self.correct(state, model, reserved, &*session)?;
                }
                Ok(session)
            })
            .inspect_err(|_| {
                if on_gpu {
                    self.vram.release(model_id);
                }
            })?;
        let id = state.next_id;
        state.next_id += 1;
        state.entries.push(Entry {
            id,
            model_id: model_id.clone(),
            sha256: model.file.sha256,
            provider: provider.clone(),
            session: None,
            last_used: (self.clock)(),
            doomed: false,
        });
        Ok(PooledSession {
            pool: self,
            id,
            session: Some(session),
        })
    }

    /// MB to reserve for `model`; `Vram` if that is unknown or more than the whole budget.
    fn estimate(&self, state: &State, model: &ResolvedModel) -> Result<u32, AiError> {
        let requirements = model.entry.requirements.as_ref();
        let stated = requirements.and_then(|r| r.min_vram_mb);
        let measured = state.measured.get(&model.file.sha256).copied();
        let mb = stated.ok_or(AiError::Vram)?.max(measured.unwrap_or(0));
        match self.vram.ai_budget_mb() {
            Some(budget) if mb <= budget => Ok(mb),
            _ => Err(AiError::Vram),
        }
    }

    /// Reserves what the new `session` really took, if that was measured and is more.
    fn correct(
        &self,
        state: &mut State,
        model: &ResolvedModel,
        reserved: u32,
        session: &dyn Session,
    ) -> Result<(), AiError> {
        let measured = session.stats().vram_delta_mb.unwrap_or(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // saturates
        let measured = measured.ceil() as u32;
        if measured > reserved {
            // Remembered, so a model that is too big is not loaded on the GPU again.
            state.measured.insert(model.file.sha256, measured);
            if !self.vram.try_reserve(&model.entry.id, measured) {
                return Err(AiError::Vram);
            }
        }
        Ok(())
    }

    /// Frees the least recently used session that is not in use; `None` if there is none.
    fn free_oldest(&self, state: &mut State, which: impl Fn(&Entry) -> bool) -> Option<()> {
        let mut entries = state.entries.iter();
        let i = entries.position(|e| e.session.is_some() && which(e))?;
        self.free(state, i);
        Some(())
    }

    fn free(&self, state: &mut State, i: usize) {
        let entry = state.entries.remove(i);
        drop(entry.session);
        if adapter(&entry.provider).is_some() {
            self.vram.release(&entry.model_id);
        }
    }

    fn give_back(&self, id: u64, session: Option<Box<dyn Session>>) {
        let mut state = self.state();
        let Some(i) = state.entries.iter().position(|e| e.id == id) else {
            return;
        };
        if session.is_none() || state.entries[i].doomed {
            drop(session);
            self.free(&mut state, i);
        } else {
            let mut entry = state.entries.remove(i);
            entry.session = session;
            entry.last_used = (self.clock)();
            state.entries.push(entry);
        }
    }

    /// Frees sessions idle for 60 s, and all GPU sessions if the budget no longer covers them.
    /// Call it after each run and again at the returned time; `None` means nothing is waiting.
    pub fn maintain(&self) -> Option<Instant> {
        let now = (self.clock)();
        let mut state = self.state();
        let expired = |e: &Entry| now >= e.last_used + IDLE_LIMIT;
        while self.free_oldest(&mut state, expired).is_some() {}

        if let Some(luid) = state.entries.iter().rev().find_map(Entry::adapter) {
            self.vram.refresh(luid, now);
            let budget = self.vram.ai_budget_mb();
            if budget.is_none_or(|budget| self.vram.resident_mb() > budget) {
                tracing::info!(?budget, "VRAM budget shrank, freeing GPU sessions");
                self.free_gpu(&mut state);
            }
        }

        let idle = state.entries.iter().filter(|e| e.session.is_some());
        let expiry = idle.map(|e| e.last_used + IDLE_LIMIT).min();
        let on_gpu = state.entries.iter().any(|e| e.adapter().is_some());
        let poll = on_gpu.then(|| now + budget::POLL_EVERY);
        expiry.into_iter().chain(poll).min()
    }

    /// For a lost GPU device. A GPU session in use is freed when it comes back.
    pub fn drop_gpu_sessions(&self) {
        self.free_gpu(&mut self.state());
    }

    fn free_gpu(&self, state: &mut State) {
        let on_gpu = |e: &Entry| e.adapter().is_some();
        while self.free_oldest(state, on_gpu).is_some() {}
        for entry in state.entries.iter_mut().filter(|e| on_gpu(e)) {
            entry.doomed = true;
        }
    }
}

/// A session checked out of the pool; dropping it gives it back.
pub struct PooledSession<'a> {
    pool: &'a SessionPool,
    id: u64,
    /// `None` only while dropping.
    session: Option<Box<dyn Session>>,
}

impl PooledSession<'_> {
    /// Frees the session instead of giving it back. Use it after a failed run.
    pub fn discard(mut self) {
        self.session = None;
    }
}

impl Deref for PooledSession<'_> {
    type Target = dyn Session;

    fn deref(&self) -> &Self::Target {
        match &self.session {
            Some(session) => &**session,
            None => unreachable!("only `discard` and `drop` take the session"),
        }
    }
}

impl DerefMut for PooledSession<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.session {
            Some(session) => &mut **session,
            None => unreachable!("only `discard` and `drop` take the session"),
        }
    }
}

impl Drop for PooledSession<'_> {
    fn drop(&mut self) {
        // A run that panicked may have left the session half changed.
        let session = self.session.take().filter(|_| !thread::panicking());
        self.pool.give_back(self.id, session);
    }
}
