//! Durable export queue (SPEC-U08 REQ-U08-19…23): one export runs at a time, the others wait.
//! Unfinished `export.batch` jobs are kept in `queue.json` with the params captured when they were
//! queued, and wait for `exp_resume` after a crash.
//!
//! Lock order: the queue, then the [`JobRegistry`].

mod persist;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_core::params::{DevelopParams, SourceKind, params_hash_all};
use literaw_io::export::ExportSettings;
use literaw_io::sidecar::now_rfc3339_utc;
use serde_json::Value;
use tokio_util::sync::{CancellationToken, DropGuard};

use self::persist::{ItemStatus, SavedItem, SavedJob, SavedState};
use crate::export::job::{
    ExportImage, ExportJobSummary, ExportPause, ExportRunner, ExportStarted, FailedItem, spawn,
};
use crate::export::pause::{ExportWatch, Gate, ImageEnd};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::jobs::{
    JobHandle, JobId, JobKind, JobQueueState, JobRegistry, JobState, QueuedJob,
};
use crate::library::Library;

/// Unfinished jobs, and finished jobs still listed (`queue.schema.json`).
const MAX_JOBS: usize = 64;
/// Errors in one `exp_queue_list` response, which must stay below 64 KB.
const MAX_ERRORS: usize = 500;

/// The defaults that saved params leave out, whatever the image is, so equal params are equal JSON.
const SNAPSHOT_KIND: SourceKind = SourceKind::Raw;

type IpcResult<T> = Result<T, IpcError>;

#[derive(Clone, Default)]
pub struct JobQueue(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// `None` keeps the queue in memory only.
    file: Option<PathBuf>,
    /// In queue order.
    jobs: Vec<Job>,
    /// The job that has the export thread; a job paused by the user or by an error keeps it.
    active: Option<JobId>,
}

struct Job {
    saved: SavedJob,
    /// By item; `None` until a job from `queue.json` is resumed.
    images: Vec<Option<ExportImage>>,
    phase: Phase,
}

enum Phase {
    /// Queued, or from `queue.json` and not resumed yet. The guard ends the cancel listener.
    Waiting(JobHandle, #[allow(dead_code)] DropGuard),
    Running(Arc<ExportPause>),
    Finished(JobState),
}

impl State {
    fn save(&self) {
        if let Some(file) = &self.file {
            let unfinished = self.jobs.iter().filter(|job| {
                job.saved.kind == JobKind::ExportBatch && !matches!(job.phase, Phase::Finished(_))
            });
            persist::save(file, unfinished.map(|job| &job.saved));
        }
    }

    /// `E_NOT_FOUND` for an unknown job, `E_INVALID_STATE` for one that is not an export.
    fn job(&mut self, jobs: &JobRegistry, id: &JobId) -> IpcResult<&mut Job> {
        self.jobs
            .iter_mut()
            .find(|job| job.saved.job_id == *id)
            .ok_or_else(|| {
                IpcError::new(if registry_state(jobs, id).is_some() {
                    ErrorCode::InvalidState
                } else {
                    ErrorCode::NotFound
                })
            })
    }
}

impl Job {
    fn done(&self) -> usize {
        let items = self.saved.items.iter();
        items.filter(|i| i.status != ItemStatus::Pending).count()
    }

    fn errors(&self) -> impl Iterator<Item = (String, String)> {
        let failed = self.saved.items.iter();
        failed
            .filter(|item| item.status == ItemStatus::Failed)
            .map(|item| {
                let code = item.error.unwrap_or(ErrorCode::Unknown);
                (item.image_id.clone(), code.as_str().to_owned())
            })
    }

    /// What an earlier run of the app already did.
    fn summary(&self) -> ExportJobSummary {
        let mut summary = ExportJobSummary::default();
        for item in &self.saved.items {
            match item.status {
                ItemStatus::Pending => {}
                ItemStatus::Done => summary.ok += 1,
                ItemStatus::Skipped => summary.skipped.push(item.image_id.clone()),
                ItemStatus::Failed => summary.failed.push(FailedItem {
                    image_id: item.image_id.clone(),
                    code: item.error.unwrap_or(ErrorCode::Unknown),
                }),
            }
        }
        summary
    }
}

impl JobQueue {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps the queue in `file` from now on and lists its unfinished jobs as `paused`. None of
    /// them runs before [`Self::resume`] (REQ-U08-23).
    pub fn restore(&self, jobs: &JobRegistry, file: PathBuf) {
        let Some(saved) = persist::load(&file) else {
            return;
        };
        let mut state = self.lock();
        state.file = Some(file);
        for mut saved in saved {
            saved.state = SavedState::Paused;
            let job = Job {
                images: vec![None; saved.items.len()],
                // Replaced below; a job without pending images has nothing left to resume.
                phase: Phase::Finished(JobState::Done),
                saved,
            };
            let done = job.done();
            if done < job.saved.items.len() {
                let phase = self.waiting(jobs, &job.saved, JobState::Paused, done);
                state.jobs.push(Job { phase, ..job });
            }
        }
        tracing::info!(jobs = state.jobs.len(), "unfinished exports restored");
        state.save();
    }

    fn waiting(&self, jobs: &JobRegistry, job: &SavedJob, state: JobState, done: usize) -> Phase {
        let id = job.job_id.clone();
        let handle = jobs.insert_as(
            id.clone(),
            job.kind,
            state,
            count(done),
            count(job.items.len()),
        );
        // No thread owns the job yet, so a cancel must be noticed here.
        let token = handle.token().clone();
        let left = CancellationToken::new();
        let guard = left.clone().drop_guard();
        let queue = self.clone();
        tauri::async_runtime::spawn(async move {
            let cancelled = left.run_until_cancelled(token.cancelled()).await;
            if cancelled.is_some() {
                queue.end_waiting(&id);
            }
        });
        Phase::Waiting(handle, guard)
    }

    fn end_waiting(&self, id: &JobId) {
        let mut state = self.lock();
        let Some(job) = state.jobs.iter_mut().find(|job| job.saved.job_id == *id) else {
            return;
        };
        if !matches!(job.phase, Phase::Waiting(..)) {
            return;
        }
        let ended = Phase::Finished(JobState::Cancelled);
        let phase = std::mem::replace(&mut job.phase, ended);
        state.save();
        if let Phase::Waiting(handle, _) = phase {
            handle.cancelled();
        }
    }

    /// Adds a job with the images and params captured by the caller, and starts it if no other
    /// export is active.
    ///
    /// # Errors
    /// `E_INVALID_STATE` without a renderer or with [`MAX_JOBS`] unfinished jobs.
    pub(crate) fn submit(
        &self,
        runner: &ExportRunner,
        jobs: &JobRegistry,
        kind: JobKind,
        mut images: Vec<ExportImage>,
        settings: ExportSettings,
    ) -> IpcResult<ExportStarted> {
        if runner.renderer().is_none() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let mut params_snapshots = BTreeMap::new();
        let mut items = Vec::with_capacity(images.len());
        for (image, next) in images.iter_mut().zip(1..) {
            let hash = blake3::Hash::from_bytes(params_hash_all(image.params())).to_string();
            if !params_snapshots.contains_key(&hash) {
                params_snapshots.insert(hash.clone(), image.params().to_sparse_json(SNAPSHOT_KIND));
            }
            items.push(SavedItem {
                image_id: image.image_id().to_owned(),
                seq: *image.seq.get_or_insert(next),
                status: ItemStatus::Pending,
                params_hash: hash,
                error: image.snapshot_error(),
            });
        }
        let saved = SavedJob {
            job_id: JobId::next(),
            kind,
            state: SavedState::Queued,
            created_at: now_rfc3339_utc(),
            export_settings: settings,
            items,
            params_snapshots,
        };
        let started = ExportStarted {
            job_id: saved.job_id.clone(),
            total: count(saved.items.len()),
        };

        let mut state = self.lock();
        let is_finished = |job: &Job| matches!(job.phase, Phase::Finished(_));
        let finished = state.jobs.iter().filter(|job| is_finished(job)).count();
        if state.jobs.len() - finished >= MAX_JOBS {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        if finished >= MAX_JOBS
            && let Some(oldest) = state.jobs.iter().position(is_finished)
        {
            state.jobs.remove(oldest);
        }
        let phase = self.waiting(jobs, &saved, JobState::Queued, 0);
        state.jobs.push(Job {
            saved,
            images: images.into_iter().map(Some).collect(),
            phase,
        });
        state.save();
        drop(state);
        self.advance(runner, jobs);
        Ok(started)
    }

    /// Starts the next queued export unless one is active.
    fn advance(&self, runner: &ExportRunner, jobs: &JobRegistry) {
        let Some(renderer) = runner.renderer() else {
            return;
        };
        loop {
            let mut state = self.lock();
            if state.active.is_some() {
                return;
            }
            let Some(id) = jobs.next_export() else {
                return;
            };
            let Ok(job) = state.job(jobs, &id) else {
                return;
            };
            let pause = Arc::<ExportPause>::default();
            let running = Phase::Running(Arc::clone(&pause));
            let Phase::Waiting(mut handle, _) = std::mem::replace(&mut job.phase, running) else {
                return;
            };
            job.saved.state = SavedState::Running;
            let images = job.saved.items.iter().zip(&job.images);
            let images: Vec<_> = images
                .filter(|(item, _)| item.status == ItemStatus::Pending)
                .filter_map(|(_, image)| image.clone())
                .collect();
            let total = count(job.saved.items.len());
            let settings = job.saved.export_settings.clone();
            let before = job.summary();
            state.active = Some(id.clone());
            state.save();
            // Fails only for a job that is not queued, and `next_export` just said it is.
            let _ = handle.begin();
            drop(state);

            let mut gate = Gate::new(handle, runner.prompts().clone());
            gate.before = before;
            gate.watch = Some(Arc::new(Watch {
                queue: self.clone(),
                id: id.clone(),
            }));
            let after = {
                let (queue, runner, jobs, id) =
                    (self.clone(), runner.clone(), jobs.clone(), id.clone());
                move || {
                    queue.release(&id);
                    queue.advance(&runner, &jobs);
                }
            };
            let ram = runner.ram_available();
            let renderer = Arc::clone(&renderer);
            if spawn(gate, images, total, settings, ram, renderer, pause, after).is_ok() {
                return;
            }
            self.release(&id);
        }
    }

    /// Frees the export slot. A job that did not say how it ended has failed.
    fn release(&self, id: &JobId) {
        let mut state = self.lock();
        state.active = None;
        if let Some(job) = state.jobs.iter_mut().find(|job| job.saved.job_id == *id)
            && !matches!(job.phase, Phase::Finished(_))
        {
            job.phase = Phase::Finished(JobState::Failed);
            state.save();
        }
    }

    /// Every job of the queue bar, then the exports that finished in this session, with the errors
    /// of single images.
    #[must_use]
    pub fn list(&self, jobs: &JobRegistry) -> JobQueueState {
        let state = self.lock();
        let mut out = jobs.queue_state();
        let mut errors_left = MAX_ERRORS;
        let mut finished = Vec::new();
        for job in &state.jobs {
            let (done, total) = (count(job.done()), count(job.saved.items.len()));
            let errors: Vec<_> = job.errors().take(errors_left).collect();
            errors_left -= errors.len();
            let id = &job.saved.job_id;
            if let Phase::Finished(ended) = job.phase {
                // The registry may still have it for a moment.
                out.jobs.retain(|listed| listed.job_id != *id);
                finished.push(QueuedJob {
                    job_id: id.clone(),
                    kind: job.saved.kind,
                    state: ended,
                    position: None,
                    done,
                    total,
                    eta_s: None,
                    errors,
                });
            } else if let Some(listed) = out.jobs.iter_mut().find(|listed| listed.job_id == *id) {
                (listed.done, listed.total, listed.errors) = (done, total, errors);
            }
        }
        out.jobs.append(&mut finished);
        out
    }

    /// Stops a running batch export; its unfinished images start over on [`Self::resume`].
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_STATE` unless it is a running `export.batch`.
    pub fn pause(&self, jobs: &JobRegistry, id: &JobId) -> IpcResult<()> {
        let mut state = self.lock();
        let job = state.job(jobs, id)?;
        match &job.phase {
            Phase::Running(pause)
                if job.saved.kind == JobKind::ExportBatch
                    && registry_state(jobs, id) == Some(JobState::Running) =>
            {
                pause.pause();
            }
            _ => return Err(IpcError::new(ErrorCode::InvalidState)),
        }
        job.saved.state = SavedState::Paused;
        state.save();
        Ok(())
    }

    /// Continues a job paused by the user, or puts one from `queue.json` back in the queue with
    /// its saved params.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_STATE` if it is not paused, or waits for an answer to a prompt.
    pub fn resume(
        &self,
        runner: &ExportRunner,
        library: &Library,
        jobs: &JobRegistry,
        id: &JobId,
    ) -> IpcResult<()> {
        let invalid = || IpcError::new(ErrorCode::InvalidState);
        let mut state = self.lock();
        let job = state.job(jobs, id)?;
        if registry_state(jobs, id) != Some(JobState::Paused) || runner.renderer().is_none() {
            return Err(invalid());
        }
        if let Phase::Running(pause) = &job.phase {
            if runner.prompts().pending(jobs, id).is_ok() {
                return Err(invalid());
            }
            pause.resume();
            job.saved.state = SavedState::Running;
            state.save();
            return Ok(());
        }
        let items = job.saved.items.clone();
        let params = job.saved.params_snapshots.clone();
        drop(state);

        // Reads one sidecar per image, so not under the lock.
        let images = items.iter().map(|item| {
            (item.status == ItemStatus::Pending).then(|| match item.error {
                Some(code) => broken_image(item, code),
                None => saved_image(library, item, params.get(&item.params_hash)),
            })
        });
        let images: Vec<_> = images.collect();

        let mut state = self.lock();
        let job = state.job(jobs, id)?;
        let Phase::Waiting(handle, _) = &mut job.phase else {
            return Err(invalid());
        };
        handle.requeue()?;
        job.images = images;
        job.saved.state = SavedState::Queued;
        state.save();
        drop(state);
        self.advance(runner, jobs);
        Ok(())
    }

    /// Moves a queued export to `position`, counted from 0.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_STATE` if the job is not queued.
    pub fn reorder(
        &self,
        jobs: &JobRegistry,
        id: &JobId,
        position: u32,
    ) -> IpcResult<JobQueueState> {
        let mut state = self.lock();
        let order = jobs.reorder_export(id, position)?.jobs;
        state.jobs.sort_by_key(|job| {
            let id = &job.saved.job_id;
            order.iter().position(|listed| listed.job_id == *id)
        });
        state.save();
        drop(state);
        Ok(self.list(jobs))
    }

    /// Queues the failed images of a finished job again, with the same settings, params and `seq`.
    /// Params that could not be read the first time are read again.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_STATE` if the job is not finished or nothing failed.
    pub fn retry_failed(
        &self,
        runner: &ExportRunner,
        library: &Library,
        jobs: &JobRegistry,
        id: &JobId,
    ) -> IpcResult<JobId> {
        let mut state = self.lock();
        let job = state.job(jobs, id)?;
        if !matches!(job.phase, Phase::Finished(_)) {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let failed: Vec<_> = job
            .saved
            .items
            .iter()
            .zip(&job.images)
            .filter(|(item, _)| item.status == ItemStatus::Failed)
            .map(|(item, image)| {
                let params = job.saved.params_snapshots.get(&item.params_hash).cloned();
                (item.clone(), image.clone(), params)
            })
            .collect();
        let (kind, settings) = (job.saved.kind, job.saved.export_settings.clone());
        drop(state);
        if failed.is_empty() {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let images = failed.into_iter().map(|(item, image, params)| {
            let unread = matches!(
                item.error,
                Some(ErrorCode::SidecarCorrupt | ErrorCode::SidecarNewer)
            );
            match image.filter(|image| image.snapshot_error().is_none()) {
                Some(image) => image,
                None => saved_image(library, &item, params.as_ref().filter(|_| !unread)),
            }
        });
        let started = self.submit(runner, jobs, kind, images.collect(), settings)?;
        Ok(started.job_id)
    }

    /// Forgets a finished job, or one that is not running.
    ///
    /// # Errors
    /// `E_NOT_FOUND`; `E_INVALID_STATE` if it is running.
    pub fn discard(&self, jobs: &JobRegistry, id: &JobId) -> IpcResult<()> {
        let mut state = self.lock();
        if matches!(state.job(jobs, id)?.phase, Phase::Running(_)) {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        let at = state.jobs.iter().position(|job| job.saved.job_id == *id);
        let removed = at.map(|at| state.jobs.remove(at));
        state.save();
        if let Some(Job {
            phase: Phase::Waiting(handle, _),
            ..
        }) = removed
        {
            handle.cancelled();
        }
        Ok(())
    }
}

/// Writes down every finished image before the export goes on.
struct Watch {
    queue: JobQueue,
    id: JobId,
}

impl Watch {
    fn update(&self, change: impl FnOnce(&mut Job)) {
        let mut state = self.queue.lock();
        let mut jobs = state.jobs.iter_mut();
        if let Some(job) = jobs.find(|job| job.saved.job_id == self.id) {
            change(job);
            state.save();
        }
    }
}

impl ExportWatch for Watch {
    fn image(&self, image: &ExportImage, end: ImageEnd) {
        self.update(|job| {
            let mut items = job.saved.items.iter_mut();
            if let Some(item) = items.find(|item| Some(item.seq) == image.seq) {
                (item.status, item.error) = match end {
                    ImageEnd::Done => (ItemStatus::Done, None),
                    ImageEnd::Skipped => (ItemStatus::Skipped, None),
                    ImageEnd::Failed(code) => (ItemStatus::Failed, Some(code)),
                };
            }
        });
    }

    fn ending(&self, state: JobState) {
        self.update(|job| job.phase = Phase::Finished(state));
    }
}

/// The library image of `item` with `params`, or with those of its sidecar if there are none. An
/// image that cannot be found fails alone when its turn comes.
fn saved_image(library: &Library, item: &SavedItem, params: Option<&Value>) -> ExportImage {
    let found = library
        .batch_image(&item.image_id)
        .and_then(|found| {
            let kind = if found.raw {
                SourceKind::Raw
            } else {
                SourceKind::Rgb
            };
            let image = ExportImage::from_library(item.image_id.clone(), found.path, kind);
            Ok(match params {
                Some(params) => {
                    image.with_params(DevelopParams::from_sparse_json(params, SNAPSHOT_KIND)?)
                }
                None => image,
            })
        })
        .map(|image| image.with_seq(item.seq));
    found.unwrap_or_else(|e| broken_image(item, e.code))
}

fn broken_image(item: &SavedItem, code: ErrorCode) -> ExportImage {
    ExportImage::new(item.image_id.clone(), DevelopParams::default())
        .with_seq(item.seq)
        .with_snapshot_error(code)
}

fn registry_state(jobs: &JobRegistry, id: &JobId) -> Option<JobState> {
    let listed = jobs.list().into_iter().find(|brief| brief.job_id == *id);
    listed.map(|brief| brief.state)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
