//! Apply a sync to resolved library images (SPEC-U08 §2.2).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use literaw_core::params::DevelopParams;
use literaw_io::sidecar::{
    FileSoftLock, Loaded, LockError, LockGuard, PatchOp, SidecarError, SidecarWriter, SoftLock,
    SourceInfo, UndoBatchOutcome, WRITER_IO_THREADS, apply_batch_patch, load, sidecar_path,
    undo_batch,
};

use super::{
    BatchId, CopyGroup, DEFAULT_RETOUCH_SCALE, FailItem, ImageId, MAX_REPORT_ITEMS, PlanError,
    RetouchTarget, SettingsClipboard, SkipItem, SkipReason, SyncReport, SyncTarget, faces_from_set,
    plan_sync_with_retouch, resolve_context,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::DevGuardBatch;
use crate::ipc::retouch_faces::RetouchAnalysisStore;
use crate::ipc::retouch_guardrails::GuardEvent;
use crate::ipc::version::SessionRegistry;
use crate::session::edit_session::EditSession;
use crate::session::open::PROCESS_VERSION;
use literaw_retouch::guard::{BatchEvent, GuardInputs, Rule, image_rules};
use literaw_retouch::skin::LEVEL_CAP;

#[derive(Clone)]
pub struct BatchTarget {
    pub image_id: ImageId,
    pub image: PathBuf,
    pub source: SourceInfo,
    pub same_orientation: bool,
}

/// In-memory batch membership for one application run. Batch jobs access it serially.
#[derive(Default)]
pub struct BatchHistory {
    images: HashMap<BatchId, Vec<ImageId>>,
}

impl BatchHistory {
    /// Applies a batch and records only images whose sidecars changed, including changes
    /// that do not appear in the capped report.
    pub fn apply_sync(
        &mut self,
        writer: &SidecarWriter,
        sessions: &SessionRegistry,
        batch_id: &str,
        clipboard: &SettingsClipboard,
        groups: &[CopyGroup],
        targets: &[BatchTarget],
    ) -> SyncReport {
        self.apply_sync_retouch(
            writer,
            sessions,
            batch_id,
            clipboard,
            groups,
            targets,
            None,
            DEFAULT_RETOUCH_SCALE,
            false,
        )
    }

    /// Applies a batch with optional retouch face resolution, Amount scaling, and liquify
    /// confirmation.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_sync_retouch(
        &mut self,
        writer: &SidecarWriter,
        sessions: &SessionRegistry,
        batch_id: &str,
        clipboard: &SettingsClipboard,
        groups: &[CopyGroup],
        targets: &[BatchTarget],
        analysis: Option<&RetouchAnalysisStore>,
        retouch_scale: f32,
        liquify_confirmed: bool,
    ) -> SyncReport {
        let images = self.images.entry(batch_id.into()).or_default();
        apply_sync_recording(
            writer,
            sessions,
            batch_id,
            clipboard,
            groups,
            targets,
            Some(images),
            analysis,
            retouch_scale,
            liquify_confirmed,
        )
    }

    /// Resolves the recorded IDs against the current library and undoes each available image.
    /// Failed or temporarily unavailable images can be retried with the same batch ID.
    ///
    /// # Errors
    /// `E_NOT_FOUND` if the batch was not applied in this application run.
    pub fn undo(
        &mut self,
        writer: &SidecarWriter,
        sessions: &SessionRegistry,
        batch_id: &str,
        resolve: impl FnMut(&str) -> Option<BatchTarget>,
    ) -> Result<SyncReport, IpcError> {
        let started = Instant::now();
        let images = self
            .images
            .get_mut(batch_id)
            .ok_or_else(|| IpcError::new(ErrorCode::NotFound))?;
        let resolved: Vec<_> = images.iter().map(String::as_str).map(resolve).collect();
        let targets: Vec<_> = images
            .iter()
            .map(String::as_str)
            .zip(resolved.iter().map(Option::as_ref))
            .collect();
        let batch_writer = batch_writer();
        let results = run_targets(sessions, &targets, |target, session| {
            undo_one(writer, &batch_writer, batch_id, target, session)
        });
        let report = report(batch_id, started, &targets, &results);
        // Terminal outcomes are removed so retries only touch unfinished images.
        let mut outcomes = results.iter();
        images.retain(|_| matches!(outcomes.next(), Some(Err(_))));
        Ok(report)
    }
}

/// Applies one batch for the job that owns `batch_id`. Targets contain paths resolved by the
/// library. Open sessions update first so their preview request doesn't wait for closed images.
#[must_use]
pub fn apply_sync(
    writer: &SidecarWriter,
    sessions: &SessionRegistry,
    batch_id: &str,
    clipboard: &SettingsClipboard,
    groups: &[CopyGroup],
    targets: &[BatchTarget],
) -> SyncReport {
    apply_sync_recording(
        writer,
        sessions,
        batch_id,
        clipboard,
        groups,
        targets,
        None,
        None,
        DEFAULT_RETOUCH_SCALE,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_sync_recording(
    writer: &SidecarWriter,
    sessions: &SessionRegistry,
    batch_id: &str,
    clipboard: &SettingsClipboard,
    groups: &[CopyGroup],
    targets: &[BatchTarget],
    images: Option<&mut Vec<ImageId>>,
    analysis: Option<&RetouchAnalysisStore>,
    retouch_scale: f32,
    liquify_confirmed: bool,
) -> SyncReport {
    let started = Instant::now();
    let mut seen = HashSet::new();
    let targets: Vec<_> = targets
        .iter()
        .filter(|target| seen.insert(&target.image))
        .map(|target| (target.image_id.as_str(), Some(target)))
        .collect();
    let batch_writer = batch_writer();
    let results = run_targets(sessions, &targets, |target, session| {
        apply_one(
            writer,
            &batch_writer,
            batch_id,
            clipboard,
            groups,
            target,
            session,
            analysis,
            retouch_scale,
            liquify_confirmed,
        )
    });
    if let Some(images) = images {
        let mut recorded: HashSet<_> = images.iter().cloned().collect();
        for (&(id, _), result) in targets.iter().zip(&results) {
            if matches!(result, Ok(ImageResult::Applied { changed: true, .. }))
                && recorded.insert(id.to_owned())
            {
                images.push(id.to_owned());
            }
        }
    }
    report_batch(sessions, batch_id, &results);
    report(batch_id, started, &targets, &results)
}

type ResolvedTarget<'a> = (&'a str, Option<&'a BatchTarget>);

#[derive(Clone)]
enum ImageResult {
    Applied {
        changed: bool,
        skips: Vec<SkipItem>,
        limited: bool,
        /// A `graduation` image whose retouch changed and ends at level 2 or more (REQ-R06-12).
        qualifies: bool,
    },
    Skipped(SkipReason),
    Ignored,
}

fn batch_writer() -> SidecarWriter {
    // Closed-image writes flush synchronously. A failed write must not retry after its soft
    // lock is released. The app writer is still used to drain pending edits from a closed session.
    SidecarWriter::new(Arc::new(|| Duration::ZERO))
}

fn run_targets(
    sessions: &SessionRegistry,
    targets: &[ResolvedTarget<'_>],
    operation: impl Fn(&BatchTarget, Option<&EditSession>) -> Result<ImageResult, ErrorCode> + Sync,
) -> Vec<Result<ImageResult, ErrorCode>> {
    let open: HashMap<_, _> = sessions
        .briefs()
        .into_iter()
        .filter_map(|brief| Some((brief.image_id, sessions.get(&brief.session_id).ok()?)))
        .collect();
    let lock = FileSoftLock::new();
    let run = |target: &BatchTarget, session: Option<&EditSession>| {
        let _guard = lock_target(&lock, target)?;
        operation(target, session)
    };
    let mut results = vec![Err(ErrorCode::NotFound); targets.len()];
    let mut closed = Vec::new();
    for (&(id, target), result) in targets.iter().zip(&mut results) {
        if let Some(target) = target {
            if let Some(session) = open.get(id) {
                *result = run(target, Some(session));
            } else {
                closed.push((target, result));
            }
        }
    }
    let chunk_size = closed.len().div_ceil(WRITER_IO_THREADS).max(1);
    thread::scope(|scope| {
        for chunk in closed.chunks_mut(chunk_size) {
            let run = &run;
            scope.spawn(move || {
                for (target, result) in chunk {
                    **result = run(target, None);
                }
            });
        }
    });
    results
}

fn report(
    batch_id: &str,
    started: Instant,
    targets: &[ResolvedTarget<'_>],
    results: &[Result<ImageResult, ErrorCode>],
) -> SyncReport {
    let mut report = SyncReport {
        batch_id: batch_id.into(),
        ok: 0,
        skipped_count: 0,
        failed_count: 0,
        limited_count: 0,
        skipped: Vec::new(),
        failed: Vec::new(),
        limited: Vec::new(),
        ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
    };
    for (&(id, _), result) in targets.iter().zip(results) {
        let mut remaining = MAX_REPORT_ITEMS
            .saturating_sub(report.skipped.len() + report.failed.len() + report.limited.len());
        let skips = match result {
            Ok(ImageResult::Applied { skips, limited, .. }) => {
                report.ok += 1;
                if *limited {
                    report.limited_count += 1;
                    if remaining > 0 {
                        report.limited.push(id.into());
                        remaining -= 1;
                    }
                }
                skips.clone()
            }
            Ok(ImageResult::Ignored) => continue,
            Ok(ImageResult::Skipped(reason)) => vec![SkipItem {
                image_id: id.into(),
                reason: *reason,
                group: None,
            }],
            Err(code) => {
                let reason = match code {
                    ErrorCode::Permission => SkipReason::Readonly,
                    ErrorCode::SidecarNewer => SkipReason::NewerSchema,
                    ErrorCode::SidecarLocked => SkipReason::Locked,
                    _ => {
                        report.failed_count += 1;
                        if remaining > 0 {
                            report.failed.push(FailItem {
                                image_id: id.into(),
                                code: code.as_str().into(),
                            });
                        }
                        continue;
                    }
                };
                vec![SkipItem {
                    image_id: id.into(),
                    reason,
                    group: None,
                }]
            }
        };
        report.skipped_count += u32::try_from(skips.len()).unwrap_or(u32::MAX);
        report.skipped.extend(skips.into_iter().take(remaining));
    }
    report
}

fn lock_target(lock: &FileSoftLock, target: &BatchTarget) -> Result<LockGuard, ErrorCode> {
    if !fs::metadata(&target.image)
        .map_err(|e| sidecar_code(&SidecarError::Read(e.kind())))?
        .is_file()
    {
        return Err(ErrorCode::NotFound);
    }
    let sidecar = sidecar_path(&target.image);
    let guard = lock.acquire(&sidecar).map_err(|error| match error {
        LockError::Locked(_) => ErrorCode::SidecarLocked,
        LockError::Io(kind) => sidecar_code(&SidecarError::Write(kind)),
    })?;
    match fs::metadata(&sidecar) {
        Ok(meta) if meta.permissions().readonly() => return Err(ErrorCode::Permission),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(sidecar_code(&SidecarError::Read(e.kind()))),
    }

    Ok(guard)
}

#[allow(clippy::too_many_arguments)]
fn apply_one(
    writer: &SidecarWriter,
    batch_writer: &SidecarWriter,
    batch_id: &str,
    clipboard: &SettingsClipboard,
    groups: &[CopyGroup],
    target: &BatchTarget,
    session: Option<&EditSession>,
    analysis: Option<&RetouchAnalysisStore>,
    retouch_scale: f32,
    liquify_confirmed: bool,
) -> Result<ImageResult, ErrorCode> {
    let (params, kind, context_id) = if let Some(session) = session {
        let (params, kind) = session.batch_params().map_err(|e| e.code)?;
        let context_id = session
            .stored_context()
            .and_then(|(is_new, id)| (!is_new).then_some(id).flatten());
        (params, kind, context_id)
    } else {
        match load_closed(writer, target)? {
            Some(loaded) => (
                loaded.doc.params,
                loaded.doc.source.kind,
                loaded.doc.meta.context_id,
            ),
            None => (
                DevelopParams::defaults_for(target.source.kind),
                target.source.kind,
                None,
            ),
        }
    };
    let analysis_entry;
    let target_faces;
    let target_context;
    let retouch_target =
        if groups.contains(&CopyGroup::Retouch) || groups.contains(&CopyGroup::Liquify) {
            analysis_entry = analysis.and_then(|store| store.get(&target.image_id));
            target_faces = analysis_entry
                .as_ref()
                .map(|result| faces_from_set(&result.faces));
            target_context = resolve_context(context_id.as_deref());
            Some(RetouchTarget {
                faces: target_faces.as_deref(),
                face_set: analysis_entry.as_ref().map(|result| result.faces.as_ref()),
                context: &target_context,
                scale: retouch_scale,
            })
        } else {
            None
        };
    let plan = plan_sync_with_retouch(
        clipboard,
        groups,
        SyncTarget {
            image_id: &target.image_id,
            params: &params,
            kind,
            same_orientation: target.same_orientation,
        },
        retouch_target,
        liquify_confirmed,
    )
    .map_err(|err| match err {
        PlanError::InvalidGroups | PlanError::InvalidRetouchScale => ErrorCode::InvalidArg,
        PlanError::Params(_) => ErrorCode::SidecarCorrupt,
    })?;
    let changed = !plan.patch.is_empty();
    let qualifies = context_id.as_deref().is_some_and(|id| {
        resolve_context(Some(id)).id == "graduation" && ends_at_level_2(&plan.patch)
    });
    if changed {
        if let Some(session) = session {
            session
                .apply_batch(plan.patch, batch_id)
                .map_err(|e| e.code)?;
        } else {
            apply_batch_patch(
                batch_writer,
                &target.image,
                &target.source,
                plan.patch,
                batch_id,
            )
            .map_err(|e| sidecar_code(&e))?;
        }
    }
    Ok(ImageResult::Applied {
        changed,
        skips: plan.skipped,
        limited: plan.limited,
        qualifies,
    })
}

/// Whether `patch` writes retouch layers with a skin smoothing of level 2 or more, manual
/// layers included.
fn ends_at_level_2(patch: &[PatchOp]) -> bool {
    patch.iter().any(|op| match op {
        PatchOp::Add { path, value } | PatchOp::Replace { path, value, .. } => {
            path == "/retouch/layers"
                && value.as_array().into_iter().flatten().any(|l| {
                    l["type"] == "skin_smooth"
                        && l["enabled"] != false
                        && l["params"]["amount"]
                            .as_u64()
                            .is_some_and(|a| a > u64::from(LEVEL_CAP[1]))
                })
        }
        PatchOp::Remove { .. } => false,
    })
}

/// Sends G-10 once for a finished batch.
fn report_batch(
    sessions: &SessionRegistry,
    batch_id: &str,
    results: &[Result<ImageResult, ErrorCode>],
) {
    let qualifying = results
        .iter()
        .filter(|r| {
            matches!(
                r,
                Ok(ImageResult::Applied {
                    qualifies: true,
                    ..
                })
            )
        })
        .count();
    let inputs = GuardInputs {
        faces: Vec::new(),
        grain_amount: None,
        image_line_bend_count: None,
        batch: Some(BatchEvent {
            qualifying_images: u32::try_from(qualifying).unwrap_or(u32::MAX),
        }),
    };
    let warning = image_rules(&inputs, &resolve_context(Some("graduation")))
        .into_iter()
        .find(|w| w.rule == Rule::G10);
    if let (Some(warning), Some(sink)) = (warning, sessions.guard_sink()) {
        sink(GuardEvent::Batch(DevGuardBatch {
            batch_id: batch_id.to_owned(),
            warning: (&warning).into(),
        }));
    }
}

fn load_closed(writer: &SidecarWriter, target: &BatchTarget) -> Result<Option<Loaded>, ErrorCode> {
    writer
        .flush(&target.image, Duration::from_millis(200))
        .map_err(|e| sidecar_code(&e))?;
    let loaded = load(
        &sidecar_path(&target.image),
        &target.source.fast_hash,
        target.source.size,
    )
    .map_err(|e| sidecar_code(&e))?;
    if loaded
        .as_ref()
        .is_some_and(|loaded| loaded.doc.process_version > PROCESS_VERSION)
    {
        return Err(ErrorCode::SidecarNewer);
    }
    Ok(loaded)
}

fn undo_one(
    writer: &SidecarWriter,
    batch_writer: &SidecarWriter,
    batch_id: &str,
    target: &BatchTarget,
    session: Option<&EditSession>,
) -> Result<ImageResult, ErrorCode> {
    let outcome = if let Some(session) = session {
        session.undo_batch(batch_id).map_err(|e| e.code)?
    } else {
        if load_closed(writer, target)?.is_none() {
            return Ok(ImageResult::Ignored);
        }
        undo_batch(
            batch_writer,
            &target.image,
            &target.source.fast_hash,
            target.source.size,
            batch_id,
        )
        .map_err(|e| sidecar_code(&e))?
    };
    Ok(match outcome {
        UndoBatchOutcome::Restored => ImageResult::Applied {
            changed: true,
            skips: Vec::new(),
            limited: false,
            qualifies: false,
        },
        UndoBatchOutcome::EditedAfterBatch => ImageResult::Skipped(SkipReason::EditedAfterBatch),
        UndoBatchOutcome::NotInBatch => ImageResult::Ignored,
    })
}

pub(crate) fn sidecar_code(err: &SidecarError) -> ErrorCode {
    match err {
        SidecarError::Newer(_) => ErrorCode::SidecarNewer,
        SidecarError::Write(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => {
            ErrorCode::Permission
        }
        SidecarError::Read(ErrorKind::NotFound) | SidecarError::Write(ErrorKind::NotFound) => {
            ErrorCode::NotFound
        }
        SidecarError::Write(_) => ErrorCode::SidecarWrite,
        _ => ErrorCode::SidecarCorrupt,
    }
}
