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
    FileSoftLock, LockError, SidecarError, SidecarWriter, SoftLock, SourceInfo, WRITER_IO_THREADS,
    apply_batch_patch, load, sidecar_path,
};

use super::{
    CopyGroup, FailItem, ImageId, MAX_REPORT_ITEMS, PlanError, SettingsClipboard, SkipItem,
    SkipReason, SyncReport, SyncTarget, plan_sync,
};
use crate::ipc::error::ErrorCode;
use crate::ipc::version::SessionRegistry;
use crate::session::edit_session::EditSession;
use crate::session::open::PROCESS_VERSION;

pub struct BatchTarget {
    pub image_id: ImageId,
    pub image: PathBuf,
    pub source: SourceInfo,
    pub same_orientation: bool,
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
    let started = Instant::now();
    let open: HashMap<_, _> = sessions
        .briefs()
        .into_iter()
        .filter_map(|brief| Some((brief.image_id, sessions.get(&brief.session_id).ok()?)))
        .collect();
    let mut seen = HashSet::new();
    let targets: Vec<_> = targets
        .iter()
        .filter(|target| seen.insert(&target.image))
        .collect();
    let lock = FileSoftLock::new();
    // Closed-image writes flush synchronously. A failed write must not retry after its soft lock
    // is released. The app writer is still used to drain pending edits from a closed session.
    let batch_writer = SidecarWriter::new(Arc::new(|| Duration::ZERO));
    let apply = |target: &BatchTarget, session: Option<&EditSession>| {
        apply_one(
            writer,
            &batch_writer,
            &lock,
            batch_id,
            clipboard,
            groups,
            target,
            session,
        )
    };
    let mut results = vec![Ok(Vec::new()); targets.len()];
    let mut closed = Vec::new();
    for (&target, result) in targets.iter().zip(&mut results) {
        if let Some(session) = open.get(&target.image_id) {
            *result = apply(target, Some(session));
        } else {
            closed.push((target, result));
        }
    }
    let chunk_size = closed.len().div_ceil(WRITER_IO_THREADS).max(1);
    thread::scope(|scope| {
        for chunk in closed.chunks_mut(chunk_size) {
            let apply = &apply;
            scope.spawn(move || {
                for (target, result) in chunk {
                    **result = apply(target, None);
                }
            });
        }
    });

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
    for (target, result) in targets.into_iter().zip(results) {
        let remaining = MAX_REPORT_ITEMS - report.skipped.len() - report.failed.len();
        let skips = match result {
            Ok(skips) => {
                report.ok += 1;
                skips
            }
            Err(code) => {
                let reason = match code {
                    ErrorCode::Permission => SkipReason::Readonly,
                    ErrorCode::SidecarNewer => SkipReason::NewerSchema,
                    ErrorCode::SidecarLocked => SkipReason::Locked,
                    _ => {
                        report.failed_count += 1;
                        if remaining > 0 {
                            report.failed.push(FailItem {
                                image_id: target.image_id.clone(),
                                code: code.as_str().into(),
                            });
                        }
                        continue;
                    }
                };
                vec![SkipItem {
                    image_id: target.image_id.clone(),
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

#[allow(clippy::too_many_arguments)] // The shared batch inputs and one resolved target.
fn apply_one(
    writer: &SidecarWriter,
    batch_writer: &SidecarWriter,
    lock: &FileSoftLock,
    batch_id: &str,
    clipboard: &SettingsClipboard,
    groups: &[CopyGroup],
    target: &BatchTarget,
    session: Option<&EditSession>,
) -> Result<Vec<SkipItem>, ErrorCode> {
    if !fs::metadata(&target.image)
        .map_err(|e| sidecar_code(&SidecarError::Read(e.kind())))?
        .is_file()
    {
        return Err(ErrorCode::NotFound);
    }
    let sidecar = sidecar_path(&target.image);
    let _lock = lock.acquire(&sidecar).map_err(|error| match error {
        LockError::Locked(_) => ErrorCode::SidecarLocked,
        LockError::Io(kind) => sidecar_code(&SidecarError::Write(kind)),
    })?;
    match fs::metadata(&sidecar) {
        Ok(meta) if meta.permissions().readonly() => return Err(ErrorCode::Permission),
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(sidecar_code(&SidecarError::Read(e.kind()))),
    }

    let (params, kind) = if let Some(session) = session {
        session.batch_params().map_err(|e| e.code)?
    } else {
        writer
            .flush(&target.image, Duration::from_millis(200))
            .map_err(|e| sidecar_code(&e))?;
        match load(&sidecar, &target.source.fast_hash, target.source.size)
            .map_err(|e| sidecar_code(&e))?
        {
            Some(loaded) if loaded.doc.process_version > PROCESS_VERSION => {
                return Err(ErrorCode::SidecarNewer);
            }
            Some(loaded) => (loaded.doc.params, loaded.doc.source.kind),
            None => (
                DevelopParams::defaults_for(target.source.kind),
                target.source.kind,
            ),
        }
    };
    let (patch, skipped) = plan_sync(
        clipboard,
        groups,
        SyncTarget {
            image_id: &target.image_id,
            params: &params,
            kind,
            same_orientation: target.same_orientation,
        },
    )
    .map_err(|err| match err {
        PlanError::InvalidGroups => ErrorCode::InvalidArg,
        PlanError::Params(_) => ErrorCode::SidecarCorrupt,
    })?;
    if !patch.is_empty() {
        if let Some(session) = session {
            session.apply_batch(patch, batch_id).map_err(|e| e.code)?;
        } else {
            apply_batch_patch(batch_writer, &target.image, &target.source, patch, batch_id)
                .map_err(|e| sidecar_code(&e))?;
        }
    }
    Ok(skipped)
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
