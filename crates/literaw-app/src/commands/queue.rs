//! Export queue commands (SPEC-U08 `contracts/ipc-batch.md` §3).

use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::export::job::ExportRunner;
use crate::ipc::commands::blocking;
use crate::ipc::error::IpcError;
use crate::ipc::guard::ipc_guard_with_request;
use crate::ipc::jobs::{JobId, JobQueueState, JobRegistry};
use crate::library::Library;

/// Response of [`exp_queue_retry_failed`]: the new job.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RetryStarted {
    pub job_id: JobId,
}

/// The jobs of the queue, the exports finished in this session and the errors of their images.
///
/// # Errors
/// `E_UNKNOWN` on a panic.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_queue_list(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
) -> Result<JobQueueState, IpcError> {
    let (jobs, runner) = (jobs.inner().clone(), runner.inner().clone());
    ipc_guard_with_request("exp_queue_list", &(), || {
        blocking(move || Ok(runner.queue().list(&jobs)))
    })
    .await
}

/// Pauses a running `export.batch`; `job://paused` follows once its images have stopped.
///
/// # Errors
/// `E_NOT_FOUND`; `E_INVALID_STATE` if it is not running.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_pause(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
    job_id: JobId,
) -> Result<(), IpcError> {
    let (jobs, runner, id) = (jobs.inner().clone(), runner.inner().clone(), job_id.clone());
    ipc_guard_with_request("exp_pause", &job_id, || {
        blocking(move || runner.queue().pause(&jobs, &id))
    })
    .await
}

/// Resumes a job paused by the user or left over from the last run of the app.
///
/// # Errors
/// `E_NOT_FOUND`; `E_INVALID_STATE` if it is not paused or waits for `exp_resume_after_error` or
/// `exp_resolve_conflict`.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_resume(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
    library: State<'_, Library>,
    job_id: JobId,
) -> Result<(), IpcError> {
    let (jobs, runner, id) = (jobs.inner().clone(), runner.inner().clone(), job_id.clone());
    let library = library.inner().clone();
    ipc_guard_with_request("exp_resume", &job_id, || {
        blocking(move || runner.queue().resume(&runner, &library, &jobs, &id))
    })
    .await
}

/// Moves a queued export to `position` (from 0) and returns the new queue.
///
/// # Errors
/// `E_NOT_FOUND`; `E_INVALID_STATE` if it is not queued.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_queue_reorder(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
    job_id: JobId,
    position: u32,
) -> Result<JobQueueState, IpcError> {
    let (jobs, runner, id) = (jobs.inner().clone(), runner.inner().clone(), job_id.clone());
    ipc_guard_with_request("exp_queue_reorder", &job_id, || {
        blocking(move || runner.queue().reorder(&jobs, &id, position))
    })
    .await
}

/// Exports the failed images of a finished job again as a new job.
///
/// # Errors
/// `E_NOT_FOUND`; `E_INVALID_STATE` if it is not finished or nothing failed.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_queue_retry_failed(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
    library: State<'_, Library>,
    job_id: JobId,
) -> Result<RetryStarted, IpcError> {
    let (jobs, runner, id) = (jobs.inner().clone(), runner.inner().clone(), job_id.clone());
    let library = library.inner().clone();
    ipc_guard_with_request("exp_queue_retry_failed", &job_id, || {
        blocking(move || {
            let job_id = runner.queue().retry_failed(&runner, &library, &jobs, &id)?;
            Ok(RetryStarted { job_id })
        })
    })
    .await
}

/// Removes a finished job, or an unfinished one that is not running.
///
/// # Errors
/// `E_NOT_FOUND`; `E_INVALID_STATE` if it is running.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes State/args by value.
pub async fn exp_queue_discard(
    jobs: State<'_, JobRegistry>,
    runner: State<'_, ExportRunner>,
    job_id: JobId,
) -> Result<(), IpcError> {
    let (jobs, runner, id) = (jobs.inner().clone(), runner.inner().clone(), job_id.clone());
    ipc_guard_with_request("exp_queue_discard", &job_id, || {
        blocking(move || runner.queue().discard(&jobs, &id))
    })
    .await
}
