//! SPEC-U08 — mixed open/closed batch writes and bounded reports.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use literaw_app::batch::{
    BatchTarget, CopyGroup, MAX_REPORT_ITEMS, MAX_TARGETS, SettingsClipboard, SkipReason,
    apply_sync,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::open::{OpenRequest, open_session, set_history_persist};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{
    BATCH_PASTE_LABEL_KEY, FileSoftLock, SIDECAR_SCHEMA_VERSION, SidecarError, SidecarWriter,
    SoftLock, load, sidecar_path, write_atomic,
};
use serde_json::json;
use sha2::{Digest, Sha256};

fn image(dir: &Path, n: usize) -> BatchTarget {
    let filename = format!("{n}.dng");
    let path = dir.join(&filename);
    fs::write(&path, n.to_le_bytes()).unwrap();
    BatchTarget {
        image_id: format!("i{n:032x}"),
        image: path,
        source: literaw_io::sidecar::SourceInfo {
            filename,
            size: n.to_le_bytes().len() as u64,
            fast_hash: format!("{n:016x}"),
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: serde_json::Map::default(),
        },
        same_orientation: true,
    }
}

fn clipboard(groups: &[CopyGroup]) -> SettingsClipboard {
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    params.exposure.ev = 1.5;
    params.geometry.crop.angle = 6.0;
    SettingsClipboard::copy("source".into(), &params, groups)
        .unwrap()
        .0
}

const BATCH_ID: &str = "j_0123456789abcdef";

// TC-INT-BAT-002: read-only/newer skips, open session preview request, atomic History and RAW safety.
#[test]
fn pastes_eight_of_ten_and_updates_open_session() {
    let dir = tempfile::tempdir().unwrap();
    let images: Vec<_> = (0..10).map(|n| image(dir.path(), n)).collect();
    let hashes: Vec<_> = images
        .iter()
        .map(|t| Sha256::digest(fs::read(&t.image).unwrap()))
        .collect();
    let groups = [CopyGroup::Tone];
    let clip = clipboard(&groups);
    let sessions = SessionRegistry::default();
    let reject = Arc::new(AtomicBool::new(false));
    let rejected = Arc::clone(&reject);
    let writer = Arc::new(SidecarWriter::with_write_fn(
        Arc::new(|| Duration::ZERO),
        Arc::new(move |path, bytes, backup| {
            if rejected.load(Ordering::Relaxed) {
                return Err(SidecarError::Write(ErrorKind::StorageFull));
            }
            write_atomic(path, bytes, backup)
        }),
    ));
    let open = &images[0];
    let (events, received) = channel();
    open_session(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "open".into(),
            image_id: open.image_id.clone(),
            image: &open.image,
            source: open.source.clone(),
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: 8,
                    h: 8,
                },
                0,
            ),
            stamp: "20261225T000000",
        },
        move |event| events.send(event).unwrap(),
        |_| {},
        |_| {},
    )
    .unwrap();

    let readonly = sidecar_path(&images[8].image);
    let snapshot = serde_json::to_vec(&json!({
        "schema_version": SIDECAR_SCHEMA_VERSION, "process_version": 1,
        "source": images[8].source, "params": {}
    }))
    .unwrap();
    fs::write(&readonly, &snapshot).unwrap();
    let permissions = fs::metadata(&readonly).unwrap().permissions();
    let mut restricted = permissions.clone();
    restricted.set_readonly(true);
    fs::set_permissions(&readonly, restricted).unwrap();
    let newer = sidecar_path(&images[9].image);
    let future = format!(r#"{{"schema_version":{}}}"#, SIDECAR_SCHEMA_VERSION + 1);
    fs::write(&newer, &future).unwrap();

    let report = apply_sync(&writer, &sessions, BATCH_ID, &clip, &groups, &images);
    fs::set_permissions(&readonly, permissions).unwrap();
    assert_eq!(
        (report.ok, report.skipped_count, report.failed_count),
        (8, 2, 0)
    );
    assert_eq!(
        report
            .skipped
            .iter()
            .map(|item| item.reason)
            .collect::<Vec<_>>(),
        [SkipReason::Readonly, SkipReason::NewerSchema]
    );
    assert_eq!(fs::read(readonly).unwrap(), snapshot);
    assert_eq!(fs::read_to_string(newer).unwrap(), future);
    for target in &images[..8] {
        let doc = load(
            &sidecar_path(&target.image),
            &target.source.fast_hash,
            target.source.size,
        )
        .unwrap()
        .unwrap()
        .doc;
        assert_eq!(
            doc.params.to_sparse_json(SourceKind::Raw)["exposure"]["ev"],
            json!(1.5)
        );
        assert_eq!(doc.meta.last_batch_id.as_deref(), Some(BATCH_ID));
        assert_eq!(doc.history.len(), 1);
        assert_eq!(doc.history.entries[0].label_key, BATCH_PASTE_LABEL_KEY);
        assert_eq!(doc.history.entries[0].batch_id.as_deref(), Some(BATCH_ID));
    }
    for (target, hash) in images.iter().zip(hashes) {
        assert_eq!(Sha256::digest(fs::read(&target.image).unwrap()), hash);
    }

    let session = sessions.get("open").unwrap();
    assert_eq!(received.try_recv().unwrap().version, 1);
    assert_eq!(session.scheduler().next(Duration::ZERO).unwrap().req.rev, 1);
    assert_eq!(session.history_list().entries.len(), 1);
    let mut changed_clip = clip.clone();
    changed_clip
        .values
        .insert("/exposure/ev".into(), json!(2.0));
    let sidecar = sidecar_path(&open.image);
    let before = fs::read(&sidecar).unwrap();
    reject.store(true, Ordering::Relaxed);
    let failed = apply_sync(
        &writer,
        &sessions,
        "j_0123456789abcdeg",
        &changed_clip,
        &groups,
        &images[..1],
    );
    reject.store(false, Ordering::Relaxed);
    assert_eq!(failed.failed[0].code, "E_SIDECAR_WRITE");
    assert_eq!(session.version(), 1);
    assert_eq!(session.history_list().entries.len(), 1);
    assert!(received.try_recv().is_err());
    assert!(!writer.flush(&open.image, Duration::ZERO).unwrap().wrote);
    assert_eq!(fs::read(sidecar).unwrap(), before);
    assert_eq!(
        session.undo().unwrap().label_key.as_deref(),
        Some(BATCH_PASTE_LABEL_KEY)
    );
    assert!(session.params().params.0.pointer("/exposure/ev").is_none());
    session.redo().unwrap();
    assert_eq!(session.params().params.0["exposure"]["ev"], json!(1.5));

    // The batch entry is part of the atomic write even when ordinary History retention is off.
    let second_id = "j_0123456789abcdeg";
    set_history_persist(0);
    let report = apply_sync(
        &writer,
        &sessions,
        second_id,
        &changed_clip,
        &groups,
        &images[..1],
    );
    set_history_persist(50);
    assert_eq!(report.ok, 1);
    let bytes = fs::read(sidecar_path(&open.image)).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["history"]["entries"][0]["batch_id"], second_id);
    assert!(!writer.flush(&open.image, Duration::ZERO).unwrap().wrote);
}

// TC-UNIT-BAT-002: total counts across a capped report, partial crop skip, and no-op writes.
#[test]
fn caps_mixed_report_and_preserves_noops() {
    assert_eq!(MAX_TARGETS, 1_500);
    let dir = tempfile::tempdir().unwrap();
    let mut images: Vec<_> = (0..103).map(|n| image(dir.path(), n)).collect();
    let corrupt = sidecar_path(&images[0].image);
    fs::write(&corrupt, b"broken").unwrap();
    let locked = sidecar_path(&images[1].image);
    let _lock = FileSoftLock::new().acquire(&locked).unwrap();
    for target in &mut images[3..] {
        target.same_orientation = false;
    }
    fs::remove_file(&images[2].image).unwrap();
    let groups = [CopyGroup::Tone, CopyGroup::Crop];
    let clip = clipboard(&groups);
    let writer = SidecarWriter::new(Arc::new(|| Duration::ZERO));
    let sessions = SessionRegistry::default();
    let report = apply_sync(&writer, &sessions, BATCH_ID, &clip, &groups, &images);
    assert_eq!(
        (report.ok, report.skipped_count, report.failed_count),
        (100, 101, 2)
    );
    assert_eq!(
        report.skipped.len() + report.failed.len() + report.limited.len(),
        MAX_REPORT_ITEMS
    );
    assert_eq!(report.failed[0].code, "E_SIDECAR_CORRUPT");
    assert_eq!(report.failed[1].code, "E_NOT_FOUND");
    assert_eq!(report.skipped[0].reason, SkipReason::Locked);
    assert_eq!(report.skipped[1].group, Some(CopyGroup::Crop));
    assert!(serde_json::to_vec(&report).unwrap().len() < 16 * 1024);
    assert!(!locked.exists());
    assert_eq!(fs::read(corrupt).unwrap(), b"broken");

    let partial = sidecar_path(&images[3].image);
    let before = fs::read(&partial).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(doc["params"]["exposure"]["ev"], json!(1.5));
    assert!(doc["params"].pointer("/geometry/crop/angle").is_none());
    let second = apply_sync(
        &writer,
        &sessions,
        "j_0123456789abcdeg",
        &clip,
        &groups,
        &images[3..4],
    );
    assert_eq!(
        (second.ok, second.skipped_count, second.failed_count),
        (1, 1, 0)
    );
    assert_eq!(fs::read(partial).unwrap(), before);
}
