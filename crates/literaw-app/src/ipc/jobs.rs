//! Long-running IPC job framework: registry, handle, terminal guarantee, cancellation, and
//! typed `job://*` events (SPEC-F04: REQ-F04-10, REQ-F04-11, REQ-F04-21; CHG-008/009/010).

use super::error::{ErrorCode, IpcError};
use super::events::emit_checked;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Runtime};
use tauri_specta::Event;
use tokio_util::sync::CancellationToken;

/// Minimum interval between emitted `job://progress` events per job (10 events/s, REQ-F04-10/21).
pub const MAX_PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Default export concurrency in 1.0 (SPEC-U08 `batch_types.rs`).
pub const DEFAULT_MAX_CONCURRENT_EXPORTS: u8 = 1;

/// Wire names of all typed job events registered in [`super::events`].
pub const JOB_EVENT_NAMES: &[&str] = &[
    JobProgress::NAME,
    JobDone::NAME,
    JobFailed::NAME,
    JobCancelled::NAME,
    JobPaused::NAME,
    JobQueueChanged::NAME,
];

const BASE32_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
static JOB_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Opaque, ULID-like job identifier (`j_<16 base32 chars>`). Avoids 64-bit integers on the wire.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct JobId(pub String);

impl JobId {
    /// Generates a unique, time-ordered `j_<base32>` identifier without extra dependencies.
    #[must_use]
    pub fn next() -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0_u128, |d| d.as_millis())
            & 0xFFFF_FFFF_FFFF; // 48-bit epoch millis
        let seq = u128::from(JOB_COUNTER.fetch_add(1, Ordering::Relaxed) & 0xFFFF_FFFF); // 32-bit seq
        let packed = (millis << 32) | seq; // 80 bits -> 16 base32 chars

        let mut out = String::with_capacity(18);
        out.push_str("j_");
        for i in (0..16_u32).rev() {
            let idx = usize::try_from((packed >> (i * 5)) & 0x1F).unwrap_or(0);
            out.push(char::from(BASE32_ALPHABET[idx]));
        }
        Self(out)
    }
}

/// Closed set of long-running job kinds (REQ-F04-21, CHG-008/009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub enum JobKind {
    #[serde(rename = "export.single")]
    ExportSingle,
    #[serde(rename = "export.batch")]
    ExportBatch,
    #[serde(rename = "batch.sync")]
    BatchSync,
    #[serde(rename = "batch.match")]
    BatchMatch,
    #[serde(rename = "batch.autosync")]
    BatchAutosync,
    #[serde(rename = "batch.face_group")]
    BatchFaceGroup,
    #[serde(rename = "scan")]
    Scan,
    #[serde(rename = "ai")]
    Ai,
    #[serde(rename = "download")]
    Download,
    #[serde(rename = "thumbnail")]
    Thumbnail,
    #[serde(rename = "gpu.switch")]
    GpuSwitch,
    #[serde(rename = "cache.scan")]
    CacheScan,
    #[serde(rename = "cache.clear")]
    CacheClear,
    #[serde(rename = "paths.move")]
    PathsMove,
    #[serde(rename = "preset.import_xmp")]
    PresetImportXmp,
}

impl JobKind {
    /// Every variant defined in REQ-F04-21.
    pub const ALL: &'static [Self] = &[
        Self::ExportSingle,
        Self::ExportBatch,
        Self::BatchSync,
        Self::BatchMatch,
        Self::BatchAutosync,
        Self::BatchFaceGroup,
        Self::Scan,
        Self::Ai,
        Self::Download,
        Self::Thumbnail,
        Self::GpuSwitch,
        Self::CacheScan,
        Self::CacheClear,
        Self::PathsMove,
        Self::PresetImportXmp,
    ];

    /// Exports share one queue, in which one job runs at a time.
    #[must_use]
    pub const fn is_export(self) -> bool {
        matches!(self, Self::ExportSingle | Self::ExportBatch)
    }
}

/// Job lifecycle state (REQ-F04-21). Only `Done`, `Failed`, and `Cancelled` are terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    /// Returns `true` only for terminal states (`done`, `failed`, `cancelled`).
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// Reason a job transitioned to [`JobState::Paused`] (REQ-F04-21, DEC-049).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum JobPauseReason {
    User,
    Disk,
    Permission,
    Conflict,
}

/// Compact snapshot of an active job (used by `JobRegistry::list` and `AppState`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobBrief {
    pub job_id: JobId,
    pub kind: JobKind,
    pub state: JobState,
    pub done: u32,
    pub total: u32,
}

/// Queue entry snapshot matching `SPEC-U08` `batch_types.rs` (camelCase on the IPC wire).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueuedJob {
    pub job_id: JobId,
    pub kind: JobKind,
    pub state: JobState,
    /// Zero-based index when `state == JobState::Queued`. Exports are counted apart from the other
    /// jobs, which do not wait for them (REQ-U08-19).
    pub position: Option<u32>,
    pub done: u32,
    pub total: u32,
    pub eta_s: Option<u32>,
    pub errors: Vec<(String, String)>,
}

/// Snapshot of the job queue carried by `job://queue-changed` (REQ-F04-21, SPEC-U08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobQueueState {
    pub jobs: Vec<QueuedJob>,
    pub max_concurrent_exports: u8,
}

/// Emitted whenever a job is added, reordered, transitions state, or finishes (REQ-F04-21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job://queue-changed")]
#[serde(transparent)]
#[specta(transparent)]
pub struct JobQueueChanged(pub JobQueueState);

/// Throttled (≤ 10/s) progress event for a running job (REQ-F04-10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job://progress")]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub job_id: JobId,
    pub kind: JobKind,
    pub done: u32,
    pub total: u32,
    pub eta_s: Option<f32>,
    /// Opaque `imageId`, never a filesystem path.
    pub current: Option<String>,
}

/// Terminal event for a job that completed successfully (REQ-F04-10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job://done")]
#[serde(rename_all = "camelCase")]
pub struct JobDone {
    pub job_id: JobId,
    /// Summary JSON payload (must fit within the 16 KB event limit).
    // Typed as `Any` because `specta`'s `serde_json1` `Number` exposes i64/u64 (CHG-010).
    #[specta(type = specta_typescript::Any)]
    pub summary: serde_json::Value,
}

/// Terminal event for a job that failed or was dropped/panicked before finishing (REQ-F04-10).
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
#[tauri_specta(event_name = "job://failed")]
#[serde(rename_all = "camelCase")]
pub struct JobFailed {
    pub job_id: JobId,
    pub error: IpcError,
    pub image_id: Option<String>,
}

/// Terminal event for a job stopped after cancellation (REQ-F04-11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job://cancelled")]
#[serde(rename_all = "camelCase")]
pub struct JobCancelled {
    pub job_id: JobId,
}

/// Emitted when a running job pauses; not a terminal event (REQ-F04-21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "job://paused")]
#[serde(rename_all = "camelCase")]
pub struct JobPaused {
    pub job_id: JobId,
    pub reason: JobPauseReason,
}

/// Union of all job events forwarded to a [`JobEventSink`].
#[derive(Debug, Clone, PartialEq)]
pub enum JobEvent {
    Progress(JobProgress),
    Done(JobDone),
    Failed(JobFailed),
    Cancelled(JobCancelled),
    Paused(JobPaused),
    QueueChanged(JobQueueChanged),
}

/// Sink that delivers typed job events (implemented for `tauri::AppHandle` and test recorders).
pub trait JobEventSink: Send + Sync + 'static {
    fn emit(&self, event: JobEvent);
}

impl<R: Runtime> JobEventSink for AppHandle<R> {
    fn emit(&self, event: JobEvent) {
        let _ = match event {
            JobEvent::Progress(e) => emit_checked(self, &e),
            JobEvent::Done(e) => emit_checked(self, &e),
            JobEvent::Failed(e) => emit_checked(self, &e),
            JobEvent::Cancelled(e) => emit_checked(self, &e),
            JobEvent::Paused(e) => emit_checked(self, &e),
            JobEvent::QueueChanged(e) => emit_checked(self, &e),
        };
    }
}

struct JobEntry {
    seq: u64,
    kind: JobKind,
    state: JobState,
    token: CancellationToken,
    done: u32,
    total: u32,
    eta_s: Option<u32>,
    errors: Vec<(String, String)>,
}

#[derive(Default)]
struct JobMap {
    entries: HashMap<JobId, JobEntry>,
    next_seq: u64,
}

impl JobMap {
    /// Exports waiting for their turn, first one first.
    fn queued_exports(&self) -> Vec<(u64, JobId)> {
        let mut queued: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.state == JobState::Queued && entry.kind.is_export())
            .map(|(id, entry)| (entry.seq, id.clone()))
            .collect();
        queued.sort_unstable();
        queued
    }

    fn snapshot_queue(&self, max_concurrent_exports: u8) -> JobQueueState {
        let mut ordered: Vec<(&JobId, &JobEntry)> = self.entries.iter().collect();
        ordered.sort_by_key(|(_, entry)| entry.seq);

        let (mut queued_exports, mut queued_others) = (0_u32, 0_u32);
        let jobs = ordered
            .into_iter()
            .filter(|(_, entry)| entry.kind != JobKind::BatchAutosync)
            .map(|(id, entry)| {
                let position = if entry.state == JobState::Queued {
                    let next = if entry.kind.is_export() {
                        &mut queued_exports
                    } else {
                        &mut queued_others
                    };
                    let pos = *next;
                    *next = next.saturating_add(1);
                    Some(pos)
                } else {
                    None
                };
                QueuedJob {
                    job_id: id.clone(),
                    kind: entry.kind,
                    state: entry.state,
                    position,
                    done: entry.done,
                    total: entry.total,
                    eta_s: entry.eta_s,
                    errors: entry.errors.clone(),
                }
            })
            .collect();

        JobQueueState {
            jobs,
            max_concurrent_exports,
        }
    }
}

struct RegistryInner {
    jobs: Mutex<JobMap>,
    sink: Arc<dyn JobEventSink>,
    max_concurrent_exports: u8,
}

impl RegistryInner {
    fn lock_jobs(&self) -> std::sync::MutexGuard<'_, JobMap> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emit(&self, event: JobEvent) {
        self.sink.emit(event);
    }
}

/// Thread-safe registry of active/queued jobs backed by `Mutex<HashMap>` (plan.md §2.4).
#[derive(Clone)]
pub struct JobRegistry {
    inner: Arc<RegistryInner>,
}

impl std::fmt::Debug for JobRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self.inner.lock_jobs().entries.len();
        f.debug_struct("JobRegistry")
            .field("active_jobs", &count)
            .finish_non_exhaustive()
    }
}

impl JobRegistry {
    /// Creates a registry that emits events through a Tauri `AppHandle` via `emit_checked`.
    #[must_use]
    pub fn new<R: Runtime>(app: AppHandle<R>) -> Self {
        Self::with_sink(Arc::new(app))
    }

    /// Creates a registry backed by a custom [`JobEventSink`] (useful for unit/integration tests).
    #[must_use]
    pub fn with_sink(sink: Arc<dyn JobEventSink>) -> Self {
        Self {
            inner: Arc::new(RegistryInner {
                jobs: Mutex::new(JobMap::default()),
                sink,
                max_concurrent_exports: DEFAULT_MAX_CONCURRENT_EXPORTS,
            }),
        }
    }

    /// Registers a new job immediately in [`JobState::Running`] and emits `job://queue-changed`.
    #[must_use]
    pub fn start(&self, kind: JobKind) -> JobHandle {
        self.insert(kind, JobState::Running)
    }

    /// Registers a new job in [`JobState::Queued`] and emits `job://queue-changed`.
    #[must_use]
    pub fn enqueue(&self, kind: JobKind) -> JobHandle {
        self.insert(kind, JobState::Queued)
    }

    fn insert(&self, kind: JobKind, state: JobState) -> JobHandle {
        self.insert_as(JobId::next(), kind, state, 0, 0)
    }

    /// Registers a job under a known id and progress (export queue).
    pub(crate) fn insert_as(
        &self,
        id: JobId,
        kind: JobKind,
        state: JobState,
        done: u32,
        total: u32,
    ) -> JobHandle {
        let token = CancellationToken::new();
        let queue_state = {
            let mut map = self.inner.lock_jobs();
            let seq = map.next_seq;
            map.next_seq = map.next_seq.saturating_add(1);
            map.entries.insert(
                id.clone(),
                JobEntry {
                    seq,
                    kind,
                    state,
                    token: token.clone(),
                    done,
                    total,
                    eta_s: None,
                    errors: Vec::new(),
                },
            );
            map.snapshot_queue(self.inner.max_concurrent_exports)
        };
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));

        JobHandle {
            id,
            kind,
            token,
            inner: Arc::clone(&self.inner),
            terminal_sent: false,
            last_progress: None,
        }
    }

    /// The queued export whose turn is next.
    pub(crate) fn next_export(&self) -> Option<JobId> {
        let queued = self.inner.lock_jobs().queued_exports();
        queued.into_iter().next().map(|(_, id)| id)
    }

    /// Moves a queued export to the zero-based `position` among the queued exports (the last one
    /// if there are fewer) and emits `job://queue-changed` (REQ-U08-25).
    ///
    /// # Errors
    /// `E_NOT_FOUND` if `id` is unknown, `E_INVALID_STATE` if it is not a queued export.
    pub fn reorder_export(&self, id: &JobId, position: u32) -> Result<JobQueueState, IpcError> {
        let queue_state = {
            let mut map = self.inner.lock_jobs();
            if !map.entries.contains_key(id) {
                return Err(IpcError::new(ErrorCode::NotFound));
            }
            let (seqs, mut ids): (Vec<u64>, Vec<JobId>) = map.queued_exports().into_iter().unzip();
            let from = ids
                .iter()
                .position(|queued| queued == id)
                .ok_or_else(|| IpcError::new(ErrorCode::InvalidState))?;
            let moved = ids.remove(from);
            let to = usize::try_from(position).map_or(ids.len(), |to| to.min(ids.len()));
            ids.insert(to, moved);
            for (seq, id) in seqs.into_iter().zip(ids) {
                if let Some(entry) = map.entries.get_mut(&id) {
                    entry.seq = seq;
                }
            }
            map.snapshot_queue(self.inner.max_concurrent_exports)
        };
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state.clone())));
        Ok(queue_state)
    }

    /// Triggers the job's [`CancellationToken`] (REQ-F04-11).
    ///
    /// # Errors
    /// Returns `E_NOT_FOUND` if `id` is unknown or already finished, or `E_INVALID_STATE` if it
    /// is already in a terminal state.
    pub fn cancel(&self, id: &JobId) -> Result<(), IpcError> {
        let token = {
            let map = self.inner.lock_jobs();
            let Some(entry) = map.entries.get(id) else {
                return Err(IpcError::new(ErrorCode::NotFound));
            };
            if entry.state.is_terminal() {
                return Err(IpcError::new(ErrorCode::InvalidState));
            }
            entry.token.clone()
        };
        token.cancel();
        Ok(())
    }

    /// Returns snapshots of all non-terminal jobs in insertion order.
    #[must_use]
    pub fn list(&self) -> Vec<JobBrief> {
        let map = self.inner.lock_jobs();
        let mut ordered: Vec<(&JobId, &JobEntry)> = map.entries.iter().collect();
        ordered.sort_by_key(|(_, entry)| entry.seq);
        ordered
            .into_iter()
            .map(|(id, entry)| JobBrief {
                job_id: id.clone(),
                kind: entry.kind,
                state: entry.state,
                done: entry.done,
                total: entry.total,
            })
            .collect()
    }

    /// Returns the full queue snapshot (`JobQueueState`) with zero-based queued positions.
    #[must_use]
    pub fn queue_state(&self) -> JobQueueState {
        self.inner
            .lock_jobs()
            .snapshot_queue(self.inner.max_concurrent_exports)
    }
}

/// Exclusive handle for a registered job.
///
/// Guarantees **exactly one** terminal event (`job://done`, `job://failed`, or `job://cancelled`):
/// if dropped without calling a terminal method (including on an async task panic, CHG-010),
/// [`Drop`] emits `job://failed` with `E_UNKNOWN` and removes the job from the registry.
pub struct JobHandle {
    id: JobId,
    kind: JobKind,
    token: CancellationToken,
    inner: Arc<RegistryInner>,
    terminal_sent: bool,
    last_progress: Option<Instant>,
}

impl std::fmt::Debug for JobHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobHandle")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("terminal_sent", &self.terminal_sent)
            .finish_non_exhaustive()
    }
}

impl JobHandle {
    /// Returns this job's identifier.
    #[must_use]
    pub fn id(&self) -> &JobId {
        &self.id
    }

    /// Returns this job's kind.
    #[must_use]
    pub fn kind(&self) -> JobKind {
        self.kind
    }

    /// Returns the cooperative cancellation token triggered by `job_cancel`.
    #[must_use]
    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    /// Transitions a queued job to [`JobState::Running`] and emits `job://queue-changed`.
    ///
    /// # Errors
    /// Returns `E_INVALID_STATE` if the job is not currently `Queued`.
    pub fn begin(&mut self) -> Result<(), IpcError> {
        let queue_state = self.transition(JobState::Queued, JobState::Running)?;
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));
        Ok(())
    }

    /// Transitions a running job to [`JobState::Paused`], emitting `job://paused` then
    /// `job://queue-changed`.
    ///
    /// # Errors
    /// Returns `E_INVALID_STATE` if the job is not currently `Running`.
    pub fn pause(&mut self, reason: JobPauseReason) -> Result<(), IpcError> {
        let queue_state = self.transition(JobState::Running, JobState::Paused)?;
        self.inner.emit(JobEvent::Paused(JobPaused {
            job_id: self.id.clone(),
            reason,
        }));
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));
        Ok(())
    }

    /// Transitions a paused job back to [`JobState::Running`] and emits `job://queue-changed`.
    ///
    /// # Errors
    /// Returns `E_INVALID_STATE` if the job is not currently `Paused`.
    pub fn resume(&mut self) -> Result<(), IpcError> {
        let queue_state = self.transition(JobState::Paused, JobState::Running)?;
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));
        Ok(())
    }

    /// Puts a paused job back in the queue and emits `job://queue-changed`.
    ///
    /// # Errors
    /// Returns `E_INVALID_STATE` if the job is not currently `Paused`.
    pub(crate) fn requeue(&mut self) -> Result<(), IpcError> {
        let queue_state = self.transition(JobState::Paused, JobState::Queued)?;
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));
        Ok(())
    }

    fn transition(&self, expected: JobState, next: JobState) -> Result<JobQueueState, IpcError> {
        let mut map = self.inner.lock_jobs();
        let Some(entry) = map.entries.get_mut(&self.id) else {
            return Err(IpcError::new(ErrorCode::InvalidState));
        };
        if entry.state != expected {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        entry.state = next;
        Ok(map.snapshot_queue(self.inner.max_concurrent_exports))
    }

    /// Updates progress counters and emits `job://progress` at most once per 100 ms (10/s).
    pub fn progress(&mut self, done: u32, total: u32) {
        self.progress_detail(done, total, None, None);
    }

    /// Updates progress counters (with optional ETA and `imageId`) and emits `job://progress` at
    /// most once per 100 ms (10/s). The registry always stores the latest counters.
    pub fn progress_detail(
        &mut self,
        done: u32,
        total: u32,
        eta_s: Option<f32>,
        current: Option<String>,
    ) {
        if self.terminal_sent {
            return;
        }
        {
            let mut map = self.inner.lock_jobs();
            if let Some(entry) = map.entries.get_mut(&self.id) {
                entry.done = done;
                entry.total = total;
                entry.eta_s = eta_s.and_then(|v| {
                    v.is_finite().then(|| {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let clamped = f64::from(v).round().clamp(0.0, f64::from(u32::MAX)) as u32;
                        clamped
                    })
                });
            }
        }

        let now = Instant::now();
        let should_emit = self
            .last_progress
            .is_none_or(|last| now.saturating_duration_since(last) >= MAX_PROGRESS_INTERVAL);
        if should_emit {
            self.last_progress = Some(now);
            self.inner.emit(JobEvent::Progress(JobProgress {
                job_id: self.id.clone(),
                kind: self.kind,
                done,
                total,
                eta_s,
                current,
            }));
        }
    }

    /// Completes the job and emits `job://done` (terminal).
    pub fn done(mut self, summary: serde_json::Value) {
        let id = self.id.clone();
        self.finish(JobEvent::Done(JobDone {
            job_id: id,
            summary,
        }));
    }

    /// Fails the job and emits `job://failed` (terminal).
    pub fn fail(mut self, error: IpcError) {
        let id = self.id.clone();
        self.finish(JobEvent::Failed(JobFailed {
            job_id: id,
            error,
            image_id: None,
        }));
    }

    /// Fails the job with an associated `imageId` and emits `job://failed` (terminal).
    pub fn fail_with_image(mut self, error: IpcError, image_id: String) {
        let id = self.id.clone();
        self.finish(JobEvent::Failed(JobFailed {
            job_id: id,
            error,
            image_id: Some(image_id),
        }));
    }

    /// Marks the job cancelled and emits `job://cancelled` (terminal).
    pub fn cancelled(mut self) {
        let id = self.id.clone();
        self.finish(JobEvent::Cancelled(JobCancelled { job_id: id }));
    }

    fn finish(&mut self, terminal: JobEvent) {
        if self.terminal_sent {
            return;
        }
        // Mark before emitting so a panic in the sink can never trigger a second terminal event.
        self.terminal_sent = true;
        let queue_state = {
            let mut map = self.inner.lock_jobs();
            map.entries.remove(&self.id);
            map.snapshot_queue(self.inner.max_concurrent_exports)
        };
        self.inner.emit(terminal);
        self.inner
            .emit(JobEvent::QueueChanged(JobQueueChanged(queue_state)));
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        if !self.terminal_sent {
            let id = self.id.clone();
            // Never allow Drop to double-panic while unwinding a worker task (CHG-010).
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.finish(JobEvent::Failed(JobFailed {
                    job_id: id,
                    error: IpcError::new(ErrorCode::Unknown),
                    image_id: None,
                }));
            }));
        }
    }
}
