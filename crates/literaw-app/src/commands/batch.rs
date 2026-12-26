//! SPEC-U08 batch clipboard and serial job dispatch.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::raw::{DecodeLimits, RawSource, fast_hash_file, read_raw_metadata};
use literaw_core::settings::{SettingsStore, StoreError};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, load, sidecar_path};
use serde_json::json;
use tauri::State;
use tauri::async_runtime::{Sender, channel, spawn, spawn_blocking};
use tokio_util::sync::CancellationToken;

use crate::batch::{
    BatchHistory, BatchStarted, BatchTarget, CopyGroup, CopyResult, FailItem, MAX_REPORT_ITEMS,
    MAX_TARGETS, PasteRequest, SettingsClipboard, SyncReport, SyncRequest, sidecar_code,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, MAX_COMMAND_PAYLOAD, ipc_guard, serialized_command_size};
use crate::ipc::jobs::{JobHandle, JobKind, JobRegistry};
use crate::ipc::version::SessionRegistry;
use crate::library::{BatchImage, Library};
use crate::session::open::PROCESS_VERSION;

type Run = Box<dyn FnOnce(&mut BatchHistory, &mut JobHandle) -> IpcResult<SyncReport> + Send>;

#[derive(Clone)]
struct Snapshot {
    clipboard: SettingsClipboard,
    landscape: Option<bool>,
}

/// The clipboard, undo IDs and job queue live for one application run.
#[derive(Clone)]
pub struct BatchState {
    clipboard: Arc<Mutex<Option<Snapshot>>>,
    completed: Arc<Mutex<HashSet<String>>>,
    queue: Sender<(JobHandle, Run)>,
}

impl Default for BatchState {
    fn default() -> Self {
        let (queue, mut receiver) = channel::<(JobHandle, Run)>(16);
        spawn(async move {
            let history = Arc::new(Mutex::new(BatchHistory::default()));
            while let Some((mut job, run)) = receiver.recv().await {
                let history = history.clone();
                // Await each worker before starting the next. JobHandle covers worker panics.
                let _ = spawn_blocking(move || {
                    if job.token().is_cancelled() {
                        job.cancelled();
                        return;
                    }
                    let result = job
                        .begin()
                        .and_then(|()| run(&mut lock(&history), &mut job));
                    match result {
                        Ok(report) => match serde_json::to_value(report) {
                            Ok(summary) => job.done(summary),
                            Err(_) => job.fail(IpcError::new(ErrorCode::Unknown)),
                        },
                        Err(error) if error.code == ErrorCode::Cancelled => job.cancelled(),
                        Err(error) => job.fail(error),
                    }
                })
                .await;
            }
        });
        Self {
            clipboard: Arc::default(),
            completed: Arc::default(),
            queue,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn invalid(path: &'static str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
}

fn validate_groups(groups: &[CopyGroup]) -> IpcResult<()> {
    if groups.is_empty()
        || groups.contains(&CopyGroup::Retouch)
        || groups.contains(&CopyGroup::Liquify)
    {
        return Err(invalid("groups"));
    }
    Ok(())
}

fn validate_targets(targets: &[String], request: &impl serde::Serialize) -> IpcResult<()> {
    if targets.is_empty()
        || targets.len() > MAX_TARGETS
        || targets.iter().any(|id| {
            id.len() != 33
                || !id.starts_with('i')
                || !id.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        })
        || !serialized_command_size(request).is_ok_and(|size| size <= MAX_COMMAND_PAYLOAD)
    {
        return Err(invalid("targets"));
    }
    Ok(())
}

fn io_error(error: &std::io::Error) -> IpcError {
    IpcError::new(match error.kind() {
        ErrorKind::NotFound => ErrorCode::NotFound,
        ErrorKind::PermissionDenied => ErrorCode::Permission,
        _ => ErrorCode::Unknown,
    })
}

fn resolve(
    id: String,
    image: BatchImage,
    crop: bool,
    token: &CancellationToken,
) -> IpcResult<(BatchTarget, Option<bool>)> {
    let size = std::fs::metadata(&image.path)
        .map_err(|e| io_error(&e))?
        .len();
    let hash = fast_hash_file(&image.path).map_err(|e| io_error(&e))?;
    let mut orientation = image.orientation;
    let mut dimensions = image.dimensions;
    if crop && dimensions.is_none() && image.raw {
        let limits = DecodeLimits::default();
        if let Ok(metadata) = RawSource::open(&image.path, &limits, token)
            .and_then(|source| read_raw_metadata(&source, &limits, false))
        {
            dimensions = Some((metadata.dims.width, metadata.dims.height));
            orientation = Some(metadata.orientation);
        }
    }
    let landscape = dimensions.map(|(w, h)| {
        if matches!(orientation, Some(5..=8)) {
            h >= w
        } else {
            w >= h
        }
    });
    Ok((
        BatchTarget {
            image_id: id,
            image: image.path,
            source: SourceInfo {
                filename: image.filename,
                size,
                fast_hash: hash.0,
                kind: if image.raw {
                    SourceKind::Raw
                } else {
                    SourceKind::Rgb
                },
                camera: None,
                orientation,
                extra: serde_json::Map::default(),
            },
            same_orientation: false,
        },
        landscape,
    ))
}

fn snapshot(
    sessions: &SessionRegistry,
    writer: &SidecarWriter,
    id: String,
    image: BatchImage,
    groups: &[CopyGroup],
    token: &CancellationToken,
) -> IpcResult<(Snapshot, CopyResult)> {
    let (target, landscape) = resolve(id, image, groups.contains(&CopyGroup::Crop), token)?;
    let open = sessions
        .briefs()
        .into_iter()
        .find(|brief| brief.image_id == target.image_id);
    let params = if let Some(session) = open {
        sessions.get(&session.session_id)?.batch_params()?.0
    } else {
        writer
            .flush(&target.image, Duration::from_millis(200))
            .map_err(|error| IpcError::new(sidecar_code(&error)))?;
        match load(
            &sidecar_path(&target.image),
            &target.source.fast_hash,
            target.source.size,
        )
        .map_err(|error| IpcError::new(sidecar_code(&error)))?
        {
            Some(loaded) if loaded.doc.process_version > PROCESS_VERSION => {
                return Err(IpcError::new(ErrorCode::SidecarNewer));
            }
            Some(loaded) => loaded.doc.params,
            None => DevelopParams::defaults_for(target.source.kind),
        }
    };
    let (clipboard, result) = SettingsClipboard::copy(target.image_id, &params, groups)
        .map_err(|_| IpcError::new(ErrorCode::SidecarCorrupt))?;
    Ok((
        Snapshot {
            clipboard,
            landscape,
        },
        result,
    ))
}

async fn enqueue(
    batch: &BatchState,
    jobs: &JobRegistry,
    run: impl FnOnce(&mut BatchHistory, &mut JobHandle) -> IpcResult<SyncReport> + Send + 'static,
) -> IpcResult<BatchStarted> {
    let slot = batch
        .queue
        .reserve()
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    let job = jobs.enqueue(JobKind::BatchSync);
    let job_id = job.id().0.clone();
    slot.send((job, Box::new(run)));
    Ok(BatchStarted {
        batch_id: job_id.clone(),
        job_id,
    })
}

#[derive(Clone)]
struct ApplyCtx {
    batch: BatchState,
    library: Library,
    sessions: SessionRegistry,
    writer: Arc<SidecarWriter>,
}

fn apply(
    ctx: &ApplyCtx,
    history: &mut BatchHistory,
    job: &mut JobHandle,
    snapshot: &Snapshot,
    groups: &[CopyGroup],
    targets: &[String],
) -> IpcResult<SyncReport> {
    let total = u32::try_from(targets.len()).unwrap_or(u32::MAX);
    tracing::info!(job_id = %job.id().0, total, "batch apply");
    job.progress(0, total);
    let mut seen = HashSet::new();
    let mut resolved = Vec::new();
    let mut failed_count = 0;
    let mut failed = Vec::new();
    for id in targets.iter().filter(|id| seen.insert(id.as_str())) {
        if job.token().is_cancelled() {
            return Err(IpcError::new(ErrorCode::Cancelled));
        }
        match ctx.library.batch_image(id).and_then(|image| {
            resolve(
                id.clone(),
                image,
                groups.contains(&CopyGroup::Crop),
                job.token(),
            )
        }) {
            Ok((mut target, landscape)) => {
                target.same_orientation = landscape.is_some() && landscape == snapshot.landscape;
                resolved.push(target);
            }
            Err(error) => {
                failed_count += 1;
                if failed.len() < MAX_REPORT_ITEMS {
                    failed.push(FailItem {
                        image_id: id.clone(),
                        code: error.code.as_str().into(),
                    });
                }
            }
        }
    }
    if job.token().is_cancelled() {
        return Err(IpcError::new(ErrorCode::Cancelled));
    }
    let mut report = history.apply_sync(
        &ctx.writer,
        &ctx.sessions,
        &job.id().0,
        &snapshot.clipboard,
        groups,
        &resolved,
    );
    report.failed_count += failed_count;
    let room = MAX_REPORT_ITEMS.saturating_sub(report.failed.len() + report.skipped.len());
    report.failed.extend(failed.into_iter().take(room));
    lock(&ctx.batch.completed).insert(report.batch_id.clone());
    job.progress(total, total);
    Ok(report)
}

/// Captures selected settings and persists the group selection.
/// # Errors
/// Returns an error for invalid groups, missing images or failed reads or settings writes.
#[tauri::command]
pub async fn batch_copy(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    settings: State<'_, Arc<SettingsStore>>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    image_id: String,
    groups: Vec<CopyGroup>,
) -> IpcResult<CopyResult> {
    let batch = batch.inner().clone();
    let library = library.inner().clone();
    let settings = settings.inner().clone();
    let sessions = sessions.inner().clone();
    let writer = writer.inner().clone();
    ipc_guard("batch_copy", || async move {
        validate_groups(&groups)?;
        if !serialized_command_size(&(&image_id, &groups))
            .is_ok_and(|size| size <= MAX_COMMAND_PAYLOAD)
        {
            return Err(invalid("groups"));
        }
        spawn_blocking(move || {
            let image = library.batch_image(&image_id)?;
            let (snapshot, result) = snapshot(
                &sessions,
                &writer,
                image_id,
                image,
                &groups,
                &CancellationToken::new(),
            )?;
            let mut clipboard = lock(&batch.clipboard);
            settings
                .apply_patch(&json!({"batch": {"copy_groups_last": result.groups}}))
                .map_err(|error| match error {
                    StoreError::Io(error) => io_error(&error),
                    _ => IpcError::new(ErrorCode::Unknown),
                })?;
            *clipboard = Some(snapshot);
            tracing::info!(
                paths = result.paths,
                skipped_masks = result.skipped_masks,
                "batch copy"
            );
            Ok(result)
        })
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?
    })
    .await
}

/// Queues a paste of the current clipboard.
/// # Errors
/// Rejects invalid groups or targets and an empty clipboard.
#[tauri::command]
pub async fn batch_paste(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    request: PasteRequest,
) -> IpcResult<BatchStarted> {
    let ctx = ApplyCtx {
        batch: batch.inner().clone(),
        library: library.inner().clone(),
        sessions: sessions.inner().clone(),
        writer: writer.inner().clone(),
    };
    let jobs = jobs.inner().clone();
    ipc_guard("batch_paste", || async move {
        validate_targets(&request.targets, &request)?;
        let snapshot = lock(&ctx.batch.clipboard)
            .clone()
            .ok_or_else(|| invalid("clipboard"))?;
        let mut groups = request
            .groups
            .unwrap_or_else(|| snapshot.clipboard.groups.clone());
        validate_groups(&groups)?;
        groups.retain(|group| snapshot.clipboard.groups.contains(group));
        validate_groups(&groups)?;
        let worker_ctx = ctx.clone();
        enqueue(&ctx.batch, &jobs, move |history, job| {
            apply(
                &worker_ctx,
                history,
                job,
                &snapshot,
                &groups,
                &request.targets,
            )
        })
        .await
    })
    .await
}

/// Queues a snapshot of the source followed by a sync to the other images.
/// # Errors
/// Rejects invalid groups or targets and an unknown source.
#[tauri::command]
pub async fn batch_sync(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    mut request: SyncRequest,
) -> IpcResult<BatchStarted> {
    let ctx = ApplyCtx {
        batch: batch.inner().clone(),
        library: library.inner().clone(),
        sessions: sessions.inner().clone(),
        writer: writer.inner().clone(),
    };
    let jobs = jobs.inner().clone();
    ipc_guard("batch_sync", || async move {
        validate_targets(&request.targets, &request)?;
        validate_groups(&request.groups)?;
        request.targets.retain(|id| id != &request.source);
        if request.targets.is_empty() {
            return Err(invalid("targets"));
        }
        let lookup_library = ctx.library.clone();
        let source_id = request.source.clone();
        let source = spawn_blocking(move || lookup_library.batch_image(&source_id))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))??;
        let worker_ctx = ctx.clone();
        enqueue(&ctx.batch, &jobs, move |history, job| {
            let (snapshot, _) = snapshot(
                &worker_ctx.sessions,
                &worker_ctx.writer,
                request.source,
                source,
                &request.groups,
                job.token(),
            )?;
            apply(
                &worker_ctx,
                history,
                job,
                &snapshot,
                &request.groups,
                &request.targets,
            )
        })
        .await
    })
    .await
}

/// Queues undo of a completed batch from this run.
/// # Errors
/// Returns `E_NOT_FOUND` for an unknown batch.
#[tauri::command]
pub async fn batch_undo(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    batch_id: String,
) -> IpcResult<BatchStarted> {
    let batch = batch.inner().clone();
    let library = library.inner().clone();
    let jobs = jobs.inner().clone();
    let sessions = sessions.inner().clone();
    let writer = writer.inner().clone();
    ipc_guard("batch_undo", || async move {
        if !lock(&batch.completed).contains(&batch_id) {
            return Err(IpcError::new(ErrorCode::NotFound));
        }
        enqueue(&batch, &jobs, move |history, job| {
            tracing::info!(job_id = %job.id().0, "batch undo");
            let report = history.undo(&writer, &sessions, &batch_id, |id| {
                let image = library.batch_image(id).ok()?;
                resolve(id.to_owned(), image, false, job.token())
                    .ok()
                    .map(|(target, _)| target)
            })?;
            let total = report.ok + report.skipped_count + report.failed_count;
            job.progress(total, total);
            Ok(report)
        })
        .await
    })
    .await
}
