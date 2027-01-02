//! SPEC-U08 batch clipboard and serial job dispatch.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixCandidates, illuminant_cct};
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::raw::{DecodeLimits, RawSource, fast_hash_file, read_raw_metadata};
use literaw_core::settings::{SettingsStore, StoreError};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, load, sidecar_path};
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder, RawImage};
use serde_json::json;
use tauri::State;
use tauri::async_runtime::{Sender, block_on, channel, spawn, spawn_blocking};
use tokio_util::sync::CancellationToken;

use crate::batch::autosync::{AutoSync, Scope, Selection};
use crate::batch::{
    AutoSyncState, BatchHistory, BatchStarted, BatchTarget, CopyGroup, CopyResult,
    DEFAULT_RETOUCH_SCALE, FailItem, LiquifyPreview, MAX_REPORT_ITEMS, MAX_TARGETS, MatchProxy,
    MatchRequest, PasteRequest, ReferenceStats, SettingsClipboard, SkipItem, SkipReason,
    SyncReport, SyncRequest, faces_from_set, match_plan, preview_liquify, sidecar_code,
    validate_retouch_scale,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::guard::{IpcResult, MAX_COMMAND_PAYLOAD, ipc_guard, serialized_command_size};
use crate::ipc::jobs::{JobHandle, JobKind, JobRegistry};
use crate::ipc::retouch_faces::RetouchAnalysisStore;
use crate::ipc::version::SessionRegistry;
use crate::library::{BatchImage, Library};
use crate::session::open::PROCESS_VERSION;

/// RAW files decoded at once while matching; each holds one mosaic in memory.
const MATCH_WORKERS: usize = 4;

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
    auto_sync: Arc<AutoSync>,
    analysis: RetouchAnalysisStore,
}

impl Default for BatchState {
    fn default() -> Self {
        Self::with_retouch_analysis(RetouchAnalysisStore::default())
    }
}

impl BatchState {
    /// Creates a batch state backed by the app's shared per-image retouch analysis.
    #[must_use]
    pub fn with_retouch_analysis(analysis: RetouchAnalysisStore) -> Self {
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
            auto_sync: Arc::default(),
            analysis,
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn invalid(path: &'static str) -> IpcError {
    IpcError::new(ErrorCode::InvalidArg).with_param("path", path)
}

fn validate_groups(groups: &[CopyGroup], allow_liquify: bool) -> IpcResult<()> {
    if groups.is_empty() || (!allow_liquify && groups.contains(&CopyGroup::Liquify)) {
        return Err(invalid("groups"));
    }
    Ok(())
}

fn liquify_confirm_error(preview: LiquifyPreview) -> IpcError {
    invalid("groups")
        .with_param("images", f64::from(preview.images))
        .with_param("faces", f64::from(preview.faces))
        .with_param("level", f64::from(preview.level))
}

fn validate_scale(scale: Option<f32>) -> IpcResult<f32> {
    validate_retouch_scale(scale).map_err(|_| invalid("retouchScale"))
}

fn valid_image_id(id: &str) -> bool {
    id.len() == 33 && id.starts_with('i') && id.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

fn validate_targets(targets: &[String], request: &impl serde::Serialize) -> IpcResult<()> {
    if targets.is_empty()
        || targets.len() > MAX_TARGETS
        || !targets.iter().all(|id| valid_image_id(id))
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

/// Parameters of an open session, else of the sidecar, else the defaults.
fn current_params(
    sessions: &SessionRegistry,
    writer: &SidecarWriter,
    target: &BatchTarget,
) -> IpcResult<DevelopParams> {
    let open = sessions
        .briefs()
        .into_iter()
        .find(|brief| brief.image_id == target.image_id);
    if let Some(session) = open {
        return Ok(sessions.get(&session.session_id)?.batch_params()?.0);
    }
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
            Err(IpcError::new(ErrorCode::SidecarNewer))
        }
        Some(loaded) => Ok(loaded.doc.params),
        None => Ok(DevelopParams::defaults_for(target.source.kind)),
    }
}

fn snapshot(
    sessions: &SessionRegistry,
    writer: &SidecarWriter,
    analysis: &RetouchAnalysisStore,
    id: String,
    image: BatchImage,
    groups: &[CopyGroup],
    token: &CancellationToken,
) -> IpcResult<(Snapshot, CopyResult)> {
    let (target, landscape) = resolve(id, image, groups.contains(&CopyGroup::Crop), token)?;
    let params = current_params(sessions, writer, &target)?;
    let resolved_faces = if groups.contains(&CopyGroup::Retouch) {
        analysis
            .get(&target.image_id)
            .map(|result| faces_from_set(&result.faces))
    } else {
        None
    };
    let (clipboard, result) = SettingsClipboard::copy_with_faces(
        target.image_id,
        &params,
        groups,
        resolved_faces.as_deref(),
    )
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
    queue: &Sender<(JobHandle, Run)>,
    jobs: &JobRegistry,
    kind: JobKind,
    run: impl FnOnce(&mut BatchHistory, &mut JobHandle) -> IpcResult<SyncReport> + Send + 'static,
) -> IpcResult<BatchStarted> {
    let slot = queue
        .reserve()
        .await
        .map_err(|_| IpcError::new(ErrorCode::Unknown))?;
    let job = jobs.enqueue(kind);
    let job_id = job.id().0.clone();
    slot.send((job, Box::new(run)));
    Ok(BatchStarted {
        batch_id: job_id.clone(),
        job_id,
    })
}

#[derive(Clone)]
struct ApplyCtx {
    completed: Arc<Mutex<HashSet<String>>>,
    library: Library,
    sessions: SessionRegistry,
    writer: Arc<SidecarWriter>,
    analysis: RetouchAnalysisStore,
}

#[allow(clippy::too_many_arguments)]
fn apply(
    ctx: &ApplyCtx,
    history: &mut BatchHistory,
    job: &mut JobHandle,
    snapshot: &Snapshot,
    groups: &[CopyGroup],
    targets: &[String],
    retouch_scale: f32,
    liquify_confirmed: bool,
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
    let mut report = history.apply_sync_retouch(
        &ctx.writer,
        &ctx.sessions,
        &job.id().0,
        &snapshot.clipboard,
        groups,
        &resolved,
        Some(&ctx.analysis),
        retouch_scale,
        liquify_confirmed,
    );
    report.failed_count += failed_count;
    let room = MAX_REPORT_ITEMS
        .saturating_sub(report.failed.len() + report.skipped.len() + report.limited.len());
    report.failed.extend(failed.into_iter().take(room));
    lock(&ctx.completed).insert(report.batch_id.clone());
    job.progress(total, total);
    Ok(report)
}

/// Colour data of a decoded RAW for N05/N06.
///
/// # Errors
/// `E_DECODE_UNSUPPORTED_CAMERA` without a usable camera matrix.
pub(crate) fn color_source(raw: &RawImage) -> IpcResult<ColorBaseSource> {
    let matrix = |m: [[f32; 3]; 3]| m.map(|row| row.map(f64::from));
    let model = CameraColorModel::resolve(&MatrixCandidates {
        dcp: None,
        dng: raw.color.dng.as_ref().map(|dng| DngMatrices {
            cm: dng.color_matrix.map(|m| m.map(matrix)),
            fm: dng.forward_matrix.map(|m| m.map(matrix)),
            illum_cct: dng.illuminants.map(illuminant_cct),
        }),
        libraw_cam_xyz: Some(matrix(raw.color.cam_xyz)),
    })
    .map_err(|_| IpcError::new(ErrorCode::DecodeUnsupportedCamera))?;
    Ok(ColorBaseSource {
        model,
        wb_as_shot: Some(raw.color.wb_as_shot),
        base_ev: BaseEv::from_sources(raw.color.baseline_exposure_ev, None, None),
    })
}

/// CPU proxy of one RAW, identical on every machine (REQ-U08-28).
fn proxy(target: &BatchTarget, token: &CancellationToken) -> IpcResult<MatchProxy> {
    let corrupt = || IpcError::new(ErrorCode::DecodeCorrupt);
    if target.source.kind != SourceKind::Raw {
        return Err(IpcError::new(ErrorCode::DecodeUnsupportedCamera));
    }
    let options = DecodeOptions {
        with_meta: false,
        ..DecodeOptions::default()
    };
    let raw = RawSource::open(&target.image, &options.limits, token)
        .and_then(|source| LibRawDecoder.decode(&source, &options, token))
        .map_err(|_| corrupt())?;
    let source = color_source(&raw)?;
    MatchProxy::from_raw(&raw, source).map_err(|_| corrupt())
}

/// The target and the values to write, or why it is left unchanged.
type Solved = Result<(BatchTarget, SettingsClipboard), SkipReason>;

fn solve(
    ctx: &ApplyCtx,
    request: &MatchRequest,
    reference: &ReferenceStats,
    id: &str,
    token: &CancellationToken,
) -> IpcResult<Solved> {
    let image = ctx.library.batch_image(id)?;
    let (target, _) = resolve(id.to_owned(), image, false, token)?;
    let params = current_params(&ctx.sessions, &ctx.writer, &target)?;
    let proxy = proxy(&target, token)?;
    Ok(
        match_plan(reference, &proxy, &params, request.exposure, request.wb)
            .map(|values| (target, values.clipboard(request.reference.clone()))),
    )
}

/// Measures the reference before anything is written, then solves a few targets at a time and
/// writes them one by one through the sync path, so one batch ID undoes them all.
fn match_batch(
    ctx: &ApplyCtx,
    history: &mut BatchHistory,
    job: &mut JobHandle,
    request: &MatchRequest,
) -> IpcResult<SyncReport> {
    let started = Instant::now();
    let token = job.token().clone();
    let batch_id = job.id().0.clone();
    let total = u32::try_from(request.targets.len()).unwrap_or(u32::MAX);
    tracing::info!(job_id = %batch_id, total, "batch match");
    job.progress(0, total);
    let reference = {
        let image = ctx.library.batch_image(&request.reference)?;
        let (target, _) = resolve(request.reference.clone(), image, false, &token)?;
        let params = current_params(&ctx.sessions, &ctx.writer, &target)?;
        proxy(&target, &token)
            .map_err(|_| invalid("reference"))?
            .reference(&params)
            .map_err(|_| invalid("reference"))?
    };
    // Recorded before the first write, so a cancelled match can still be undone.
    lock(&ctx.completed).insert(batch_id.clone());
    let mut report = SyncReport {
        batch_id: batch_id.clone(),
        ok: 0,
        skipped_count: 0,
        failed_count: 0,
        limited_count: 0,
        skipped: Vec::new(),
        failed: Vec::new(),
        limited: Vec::new(),
        ms: 0,
    };
    let mut done = 0;
    for chunk in request.targets.chunks(MATCH_WORKERS) {
        if token.is_cancelled() {
            return Err(IpcError::new(ErrorCode::Cancelled));
        }
        let solved: Vec<_> = thread::scope(|scope| {
            let workers: Vec<_> = chunk
                .iter()
                .map(|id| {
                    let (reference, token) = (&reference, &token);
                    scope.spawn(move || solve(ctx, request, reference, id, token))
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|_| Err(IpcError::new(ErrorCode::Unknown)))
                })
                .collect()
        });
        for (id, solved) in chunk.iter().zip(solved) {
            if token.is_cancelled() {
                return Err(IpcError::new(ErrorCode::Cancelled));
            }
            let room = MAX_REPORT_ITEMS.saturating_sub(report.skipped.len() + report.failed.len());
            match solved {
                Ok(Ok((target, clipboard))) => {
                    let one = history.apply_sync(
                        &ctx.writer,
                        &ctx.sessions,
                        &batch_id,
                        &clipboard,
                        &clipboard.groups,
                        &[target],
                    );
                    report.ok += one.ok;
                    report.skipped_count += one.skipped_count;
                    report.failed_count += one.failed_count;
                    report.skipped.extend(one.skipped.into_iter().take(room));
                    report.failed.extend(one.failed.into_iter().take(room));
                }
                Ok(Err(reason)) => {
                    report.skipped_count += 1;
                    if room > 0 {
                        report.skipped.push(SkipItem {
                            image_id: id.clone(),
                            reason,
                            group: None,
                        });
                    }
                }
                Err(error) => {
                    report.failed_count += 1;
                    if room > 0 {
                        report.failed.push(FailItem {
                            image_id: id.clone(),
                            code: error.code.as_str().into(),
                        });
                    }
                }
            }
            done += 1;
            job.progress(done, total);
        }
    }
    report.ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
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
        validate_groups(&groups, true)?;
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
                &batch.analysis,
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
        completed: batch.completed.clone(),
        library: library.inner().clone(),
        sessions: sessions.inner().clone(),
        writer: writer.inner().clone(),
        analysis: batch.analysis.clone(),
    };
    let jobs = jobs.inner().clone();
    ipc_guard("batch_paste", || async move {
        validate_targets(&request.targets, &request)?;
        let retouch_scale = validate_scale(request.retouch_scale)?;
        let snapshot = lock(&batch.clipboard)
            .clone()
            .ok_or_else(|| invalid("clipboard"))?;
        let mut groups = request
            .groups
            .unwrap_or_else(|| snapshot.clipboard.groups.clone());
        validate_groups(&groups, true)?;
        groups.retain(|group| snapshot.clipboard.groups.contains(group));
        validate_groups(&groups, true)?;
        if groups.contains(&CopyGroup::Liquify) && !request.liquify_confirmed {
            let source_layers = snapshot
                .clipboard
                .values
                .get("/retouch/layers")
                .and_then(serde_json::Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            let preview = preview_liquify(source_layers, &request.targets, &ctx.analysis);
            return Err(liquify_confirm_error(preview));
        }
        let worker_ctx = ctx.clone();
        enqueue(
            &batch.queue,
            &jobs,
            JobKind::BatchSync,
            move |history, job| {
                apply(
                    &worker_ctx,
                    history,
                    job,
                    &snapshot,
                    &groups,
                    &request.targets,
                    retouch_scale,
                    request.liquify_confirmed,
                )
            },
        )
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
        completed: batch.completed.clone(),
        library: library.inner().clone(),
        sessions: sessions.inner().clone(),
        writer: writer.inner().clone(),
        analysis: batch.analysis.clone(),
    };
    let jobs = jobs.inner().clone();
    ipc_guard("batch_sync", || async move {
        validate_targets(&request.targets, &request)?;
        validate_groups(&request.groups, true)?;
        let retouch_scale = validate_scale(request.retouch_scale)?;
        request.targets.retain(|id| id != &request.source);
        if request.targets.is_empty() {
            return Err(invalid("targets"));
        }
        let lookup_library = ctx.library.clone();
        let source_id = request.source.clone();
        let source = spawn_blocking(move || lookup_library.batch_image(&source_id))
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))??;
        if request.groups.contains(&CopyGroup::Liquify) && !request.liquify_confirmed {
            let preview_ctx = ctx.clone();
            let source_id = request.source.clone();
            let targets = request.targets.clone();
            let preview = spawn_blocking(move || -> IpcResult<LiquifyPreview> {
                let (target, _) = resolve(source_id, source, false, &CancellationToken::new())?;
                let params = current_params(&preview_ctx.sessions, &preview_ctx.writer, &target)?;
                Ok(preview_liquify(
                    &params.retouch.layers,
                    &targets,
                    &preview_ctx.analysis,
                ))
            })
            .await
            .map_err(|_| IpcError::new(ErrorCode::Unknown))??;
            return Err(liquify_confirm_error(preview));
        }
        let worker_ctx = ctx.clone();
        enqueue(
            &batch.queue,
            &jobs,
            JobKind::BatchSync,
            move |history, job| {
                let (snapshot, _) = snapshot(
                    &worker_ctx.sessions,
                    &worker_ctx.writer,
                    &worker_ctx.analysis,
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
                    retouch_scale,
                    request.liquify_confirmed,
                )
            },
        )
        .await
    })
    .await
}

/// Queues an exposure/WB match of the targets against the reference image.
/// # Errors
/// Rejects a request with nothing to solve and invalid or too many IDs.
#[tauri::command]
pub async fn batch_match(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    mut request: MatchRequest,
) -> IpcResult<BatchStarted> {
    let ctx = ApplyCtx {
        completed: batch.completed.clone(),
        library: library.inner().clone(),
        sessions: sessions.inner().clone(),
        writer: writer.inner().clone(),
        analysis: batch.analysis.clone(),
    };
    let jobs = jobs.inner().clone();
    ipc_guard("batch_match", || async move {
        if !request.exposure && !request.wb {
            return Err(invalid("exposure"));
        }
        validate_targets(&request.targets, &request)?;
        if !valid_image_id(&request.reference) {
            return Err(invalid("reference"));
        }
        let mut seen = HashSet::from([request.reference.clone()]);
        request.targets.retain(|id| seen.insert(id.clone()));
        if request.targets.is_empty() {
            return Err(invalid("targets"));
        }
        enqueue(
            &batch.queue,
            &jobs,
            JobKind::BatchMatch,
            move |history, job| match_batch(&ctx, history, job, &request),
        )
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
        enqueue(
            &batch.queue,
            &jobs,
            JobKind::BatchSync,
            move |history, job| {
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
            },
        )
        .await
    })
    .await
}

/// Enables Auto Sync for the selected primary and other images, or clears its pending burst.
/// # Errors
/// Returns `E_INVALID_ARG` for invalid IDs, unavailable groups or an oversized request.
#[allow(clippy::too_many_arguments)] // Tauri injects the app state separately from the wire values.
#[tauri::command]
pub async fn batch_auto_sync_set(
    batch: State<'_, BatchState>,
    library: State<'_, Library>,
    jobs: State<'_, JobRegistry>,
    sessions: State<'_, SessionRegistry>,
    writer: State<'_, Arc<SidecarWriter>>,
    settings: State<'_, Arc<SettingsStore>>,
    enabled: bool,
    primary: Option<String>,
    targets: Option<Vec<String>>,
    groups: Option<Vec<CopyGroup>>,
) -> IpcResult<AutoSyncState> {
    ipc_guard("batch_auto_sync_set", || async {
        if !serialized_command_size(&(&enabled, &primary, &targets, &groups))
            .is_ok_and(|size| size <= MAX_COMMAND_PAYLOAD)
        {
            return Err(invalid("targets"));
        }
        if !enabled {
            return Ok(batch.auto_sync.set(None));
        }
        let primary = primary
            .filter(|id| valid_image_id(id))
            .ok_or_else(|| invalid("primary"))?;
        let mut targets = targets.unwrap_or_default();
        if targets.len() > MAX_TARGETS || !targets.iter().all(|id| valid_image_id(id)) {
            return Err(invalid("targets"));
        }
        let mut seen = HashSet::new();
        targets.retain(|id| id != &primary && seen.insert(id.clone()));
        if targets.is_empty() {
            return Ok(batch.auto_sync.set(None));
        }
        if let Some(groups) = &groups {
            validate_groups(groups, false)?;
        }
        let mut groups = groups.unwrap_or_else(|| {
            serde_json::from_value::<Vec<CopyGroup>>(
                settings.get().batch["copy_groups_last"].clone(),
            )
            .ok()
            .filter(|groups| !groups.is_empty())
            .unwrap_or_else(|| {
                vec![
                    CopyGroup::Tone,
                    CopyGroup::Color,
                    CopyGroup::Look,
                    CopyGroup::Detail,
                    CopyGroup::Effects,
                    CopyGroup::Wb,
                    CopyGroup::Optics,
                ]
            })
        });
        groups.retain(|group| group.selected_by_default());
        let mut seen = HashSet::new();
        groups.retain(|group| seen.insert(*group));

        let ctx = ApplyCtx {
            completed: batch.completed.clone(),
            library: library.inner().clone(),
            sessions: sessions.inner().clone(),
            writer: writer.inner().clone(),
            analysis: batch.analysis.clone(),
        };
        let queue = batch.queue.clone();
        let jobs = jobs.inner().clone();
        sessions.bind_auto_sync(&batch.auto_sync);
        let scope = Scope::new(
            Selection {
                primary,
                targets,
                groups,
            },
            move |clip, targets, cancel| {
                if ctx.sessions.gate().wait_idle(&cancel).is_err() {
                    return;
                }
                let ctx = ctx.clone();
                let _ = block_on(enqueue(
                    &queue,
                    &jobs,
                    JobKind::BatchAutosync,
                    move |history, job| {
                        if cancel.is_cancelled() {
                            return Err(IpcError::new(ErrorCode::Cancelled));
                        }
                        let groups = clip.groups.clone();
                        let snapshot = Snapshot {
                            clipboard: clip,
                            landscape: None,
                        };
                        apply(
                            &ctx,
                            history,
                            job,
                            &snapshot,
                            &groups,
                            &targets,
                            DEFAULT_RETOUCH_SCALE,
                            false,
                        )
                    },
                ));
            },
        );
        Ok(batch.auto_sync.set(Some(scope)))
    })
    .await
}

/// Reads the current Auto Sync selection.
/// # Errors
/// Returns an IPC error if the response cannot be sent.
#[tauri::command]
pub async fn batch_auto_sync_get(batch: State<'_, BatchState>) -> IpcResult<AutoSyncState> {
    ipc_guard("batch_auto_sync_get", || async {
        Ok::<_, IpcError>(batch.auto_sync.get())
    })
    .await
}
