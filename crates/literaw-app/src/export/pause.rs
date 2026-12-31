//! Questions an export job stops for: a full disk, a folder it may not write to, or an existing
//! file under `overwrite: ask` (REQ-P12-16, REQ-P12-18).
//!
//! `job://paused` carries only the reason. The file name goes out through `exp_pending_prompt`
//! alone, never in an event or a log (REQ-P12-28).

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use specta::Type;

use super::job::{ExportImage, ExportJobSummary};
use crate::ipc::{
    error::{ErrorCode, IpcError},
    jobs::{JobHandle, JobId, JobPauseReason, JobRegistry, JobState},
};

/// How often a paused job looks at its cancellation token.
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Response of `exp_pending_prompt`. Has no `Debug`, so the file name cannot slip into a log.
#[derive(Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PendingPrompt {
    pub image_id: String,
    /// File name without a folder; only for `conflict`.
    pub candidate_name: Option<String>,
    pub reason: JobPauseReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoice {
    Rename,
    Skip,
    Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ResumeAction {
    Retry,
    ChangeFolder,
    Cancel,
}

enum Answer {
    Conflict {
        choice: ConflictChoice,
        all: bool,
    },
    /// The new destination, or `None` to retry in the same one.
    Resume(Option<PathBuf>),
}

struct Waiting {
    prompt: PendingPrompt,
    reply: Sender<Answer>,
}

/// Open questions by job, shared by the job threads and the IPC commands.
#[derive(Clone, Default)]
pub struct ExportPrompts(Arc<Mutex<HashMap<JobId, Waiting>>>);

impl ExportPrompts {
    fn lock(&self) -> MutexGuard<'_, HashMap<JobId, Waiting>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What `job` is waiting for.
    ///
    /// # Errors
    /// `E_NOT_FOUND` if the job is unknown or over, `E_INVALID_STATE` if it is not waiting.
    pub fn pending(&self, jobs: &JobRegistry, job: &JobId) -> Result<PendingPrompt, IpcError> {
        self.lock()
            .get(job)
            .map(|w| w.prompt.clone())
            .ok_or_else(|| not_waiting(jobs, job))
    }

    /// Answers a `conflict` prompt.
    ///
    /// # Errors
    /// Same as [`Self::pending`]; `E_INVALID_STATE` if the job waits for something else.
    pub fn resolve_conflict(
        &self,
        jobs: &JobRegistry,
        job: &JobId,
        choice: ConflictChoice,
        all: bool,
    ) -> Result<(), IpcError> {
        self.answer(jobs, job, Answer::Conflict { choice, all })
    }

    /// Answers a `disk` or `permission` prompt.
    ///
    /// # Errors
    /// Same as [`Self::resolve_conflict`]; `E_INVALID_ARG{path, reason}` if `changeFolder` comes
    /// without an absolute `folder`.
    pub fn resume_after_error(
        &self,
        jobs: &JobRegistry,
        job: &JobId,
        action: ResumeAction,
        folder: Option<PathBuf>,
    ) -> Result<(), IpcError> {
        let folder = match action {
            ResumeAction::Retry => None,
            ResumeAction::ChangeFolder => match folder {
                Some(dir) if dir.is_absolute() => Some(dir),
                other => {
                    let reason = other.map_or("empty", |_| "not_absolute");
                    return Err(IpcError::new(ErrorCode::InvalidArg)
                        .with_param("path", "/folder")
                        .with_param("reason", reason));
                }
            },
            ResumeAction::Cancel => {
                if self.pending(jobs, job)?.reason == JobPauseReason::Conflict {
                    return Err(IpcError::new(ErrorCode::InvalidState));
                }
                return jobs.cancel(job);
            }
        };
        self.answer(jobs, job, Answer::Resume(folder))
    }

    fn answer(&self, jobs: &JobRegistry, job: &JobId, answer: Answer) -> Result<(), IpcError> {
        let mut open = self.lock();
        let Some(waiting) = open.get(job) else {
            return Err(not_waiting(jobs, job));
        };
        let conflict = waiting.prompt.reason == JobPauseReason::Conflict;
        if conflict != matches!(answer, Answer::Conflict { .. }) {
            return Err(IpcError::new(ErrorCode::InvalidState));
        }
        if let Some(waiting) = open.remove(job) {
            // Fails only if the job was cancelled in the meantime.
            let _ = waiting.reply.send(answer);
        }
        Ok(())
    }
}

fn not_waiting(jobs: &JobRegistry, job: &JobId) -> IpcError {
    let running = jobs.list().iter().any(|brief| brief.job_id == *job);
    IpcError::new(if running {
        ErrorCode::InvalidState
    } else {
        ErrorCode::NotFound
    })
}

/// A write error that would hit every remaining image too.
pub(super) fn pause_reason(code: ErrorCode) -> Option<JobPauseReason> {
    match code {
        ErrorCode::ExportDisk => Some(JobPauseReason::Disk),
        ErrorCode::Permission => Some(JobPauseReason::Permission),
        _ => None,
    }
}

/// How one image of a job ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageEnd {
    Done,
    Skipped,
    Failed(ErrorCode),
}

/// Hears about an export while it runs (the queue of SPEC-U08).
pub(crate) trait ExportWatch: Send + Sync {
    /// `image` is finished. For `Done`, called as soon as its file has its final name.
    fn image(&self, image: &ExportImage, end: ImageEnd);
    /// Called right before the terminal event of the job.
    fn ending(&self, state: JobState);
}

/// The running job plus what it needs to stop and ask.
pub(crate) struct Gate {
    pub job: JobHandle,
    prompts: ExportPrompts,
    /// Replaces the destination of the settings after "change folder".
    pub folder: Option<PathBuf>,
    /// Time spent waiting for answers.
    pub waited: Duration,
    /// Images finished in an earlier run of the app: progress, but not exported again.
    pub before: ExportJobSummary,
    pub watch: Option<Arc<dyn ExportWatch>>,
}

impl Gate {
    pub fn new(job: JobHandle, prompts: ExportPrompts) -> Self {
        Self {
            job,
            prompts,
            folder: None,
            waited: Duration::ZERO,
            before: ExportJobSummary::default(),
            watch: None,
        }
    }

    /// Asks what to do about the existing file `candidate`; `true` = for all later ones too.
    pub fn ask_conflict(
        &mut self,
        image_id: &str,
        candidate: String,
    ) -> Result<(ConflictChoice, bool), ErrorCode> {
        match self.ask(PendingPrompt {
            image_id: image_id.to_owned(),
            candidate_name: Some(candidate),
            reason: JobPauseReason::Conflict,
        })? {
            Answer::Conflict { choice, all } => Ok((choice, all)),
            Answer::Resume(_) => Err(ErrorCode::InvalidState),
        }
    }

    /// Returns once the images stopped by `reason` should be exported again.
    pub fn ask_error(&mut self, image_id: String, reason: JobPauseReason) -> Result<(), ErrorCode> {
        let answer = self.ask(PendingPrompt {
            image_id,
            candidate_name: None,
            reason,
        })?;
        if let Answer::Resume(Some(folder)) = answer {
            self.folder = Some(folder);
        }
        Ok(())
    }

    fn ask(&mut self, prompt: PendingPrompt) -> Result<Answer, ErrorCode> {
        let since = Instant::now();
        let id = self.job.id().clone();
        let reason = prompt.reason;
        let (reply, answer) = channel();
        // Before the event: the UI asks for the prompt as soon as it hears of the pause.
        self.prompts
            .lock()
            .insert(id.clone(), Waiting { prompt, reply });
        let result = if self.job.pause(reason).is_err() {
            Err(ErrorCode::InvalidState)
        } else {
            loop {
                if self.job.token().is_cancelled() {
                    break Err(ErrorCode::Cancelled);
                }
                match answer.recv_timeout(CANCEL_POLL) {
                    Ok(answer) => break Ok(answer),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break Err(ErrorCode::InvalidState),
                }
            }
        };
        self.prompts.lock().remove(&id);
        self.waited += since.elapsed();
        if result.is_ok() {
            self.job.resume().map_err(|_| ErrorCode::InvalidState)?;
        }
        result
    }
}

/// Free space below the estimate x 1.2 (REQ-P12-18), in `exp_estimate`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LowSpace {
    pub need_bytes: f64,
    pub free_bytes: f64,
}

/// The warning for writing `estimated` bytes to `dest`, which may not exist yet. `None` if there
/// is enough room or the free space is unknown.
pub fn low_space(
    dest: &Path,
    estimated: f64,
    free_space: impl Fn(&Path) -> io::Result<u64>,
) -> Option<LowSpace> {
    let dir = dest.ancestors().find(|dir| dir.is_dir())?;
    #[allow(clippy::cast_precision_loss)] // exact up to 9 PB
    let free_bytes = free_space(dir).ok()? as f64;
    let need_bytes = estimated * 1.2;
    (free_bytes < need_bytes).then_some(LowSpace {
        need_bytes,
        free_bytes,
    })
}
