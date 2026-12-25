//! SPEC-U08 — undo a batch across open and closed images.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use literaw_app::batch::{BatchHistory, BatchTarget, CopyGroup, SettingsClipboard, SkipReason};
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::events::DevParamsChanged;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::Roi;
use literaw_core::params::{ChangeSource, DevelopParams, SourceKind, StepTable, canonical_bytes};
use literaw_io::sidecar::{FileSoftLock, SidecarWriter, SoftLock, SourceInfo, load, sidecar_path};
use serde_json::json;

fn image(dir: &Path, n: usize) -> BatchTarget {
    let filename = format!("{n}.dng");
    let image = dir.join(&filename);
    fs::write(&image, [0]).unwrap();
    BatchTarget {
        image_id: format!("i{n:032x}"),
        image,
        source: SourceInfo {
            filename,
            size: 1,
            fast_hash: format!("{n:016x}"),
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: serde_json::Map::default(),
        },
        same_orientation: true,
    }
}

fn disk_params(target: &BatchTarget) -> Vec<u8> {
    let params = load(
        &sidecar_path(&target.image),
        &target.source.fast_hash,
        target.source.size,
    )
    .unwrap()
    .map_or_else(
        || DevelopParams::defaults_for(SourceKind::Raw),
        |loaded| loaded.doc.params,
    );
    canonical_bytes(
        &params.to_sparse_json(SourceKind::Raw),
        StepTable::builtin(),
    )
}

fn open_image(
    sessions: &SessionRegistry,
    writer: &Arc<SidecarWriter>,
    target: &BatchTarget,
) -> Receiver<DevParamsChanged> {
    let (sender, receiver) = channel();
    open_session(
        sessions,
        writer,
        OpenRequest {
            session_id: target.image_id.clone(),
            image_id: target.image_id.clone(),
            image: &target.image,
            source: target.source.clone(),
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
        move |event| sender.send(event).unwrap(),
        |_| {},
        |_| {},
    )
    .unwrap();
    receiver
}

// TC-INT-BAT-003: restore 199 of 200 images and preserve an edit pending in the open session.
#[test]
fn undoes_200_image_batch_except_later_edit() {
    let dir = tempfile::tempdir().unwrap();
    let images: Vec<_> = (1..=200).map(|n| image(dir.path(), n)).collect();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO)));
    let events = [0, 6].map(|i| open_image(&sessions, &writer, &images[i]));
    let open = sessions.get(&images[0].image_id).unwrap();
    open.set_params(&json!({"exposure": {"ev": -0.5}}), None, None)
        .unwrap();
    writer
        .flush(&images[0].image, Duration::from_secs(5))
        .unwrap();

    let before: Vec<_> = images.iter().map(disk_params).collect();
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    params.exposure.ev = 1.5;
    let groups = [CopyGroup::Tone];
    let (clipboard, _) = SettingsClipboard::copy("source".into(), &params, &groups).unwrap();
    let mut history = BatchHistory::default();
    let batch_id = "j_0123456789abcdef";
    let report = history.apply_sync(&writer, &sessions, batch_id, &clipboard, &groups, &images);
    assert_eq!(
        (report.ok, report.skipped_count, report.failed_count),
        (200, 0, 0)
    );

    let edited = sessions.get(&images[6].image_id).unwrap();
    edited
        .set_params(&json!({"exposure": {"ev": 2.0}}), None, None)
        .unwrap();
    let edited_state = edited.params().params.0;
    let edited_version = edited.version();
    let resolve = |id: &str| images.iter().find(|target| target.image_id == id).cloned();
    assert_eq!(
        BatchHistory::default()
            .undo(&writer, &sessions, batch_id, resolve)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    let started = Instant::now();
    let report = history.undo(&writer, &sessions, batch_id, resolve).unwrap();
    eprintln!(
        "TC-INT-BAT-003: 200 images, undo elapsed {:?}",
        started.elapsed()
    );
    assert_eq!(report.batch_id, batch_id);
    assert_eq!(
        (report.ok, report.skipped_count, report.failed_count),
        (199, 1, 0)
    );
    assert_eq!(report.skipped[0].image_id, images[6].image_id);
    assert_eq!(report.skipped[0].reason, SkipReason::EditedAfterBatch);
    assert_eq!(report.skipped[0].group, None);
    assert_eq!(edited.params().params.0, edited_state);
    assert_eq!(edited.version(), edited_version);
    assert_eq!(events[1].try_iter().count(), 2);
    let event = events[0].try_iter().last().unwrap();
    assert_eq!(event.version, open.version());
    assert_eq!(event.source, ChangeSource::Undo);
    assert_eq!(
        open.scheduler().next(Duration::ZERO).unwrap().req.rev,
        open.version()
    );
    assert_eq!(open.history_list().head, 1);
    writer
        .flush(&images[6].image, Duration::from_secs(5))
        .unwrap();
    for (i, target) in images.iter().enumerate() {
        assert_eq!(fs::read(&target.image).unwrap(), [0]);
        let expected = if i == 6 {
            canonical_bytes(&edited_state, StepTable::builtin())
        } else {
            before[i].clone()
        };
        assert_eq!(disk_params(target), expected, "image {}", i + 1);
    }
    assert_eq!(
        canonical_bytes(&open.params().params.0, StepTable::builtin()),
        before[0]
    );
    assert_eq!(
        open.redo().unwrap().label_key.as_deref(),
        Some("common.history.paste_settings")
    );
    assert_eq!(open.params().params.0["exposure"]["ev"], json!(1.5));
}

// TC-INT-BAT-003: an already-identical target belongs to its original batch only.
#[test]
fn leaves_noop_targets_alone_and_retries_locked_images() {
    let dir = tempfile::tempdir().unwrap();
    let images = [image(dir.path(), 1), image(dir.path(), 2)];
    let sessions = SessionRegistry::default();
    let writer = SidecarWriter::new(Arc::new(|| Duration::ZERO));
    let groups = [CopyGroup::Tone];
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    params.exposure.ev = 1.5;
    let (clipboard, _) = SettingsClipboard::copy("source".into(), &params, &groups).unwrap();
    let mut history = BatchHistory::default();
    let resolve = |id: &str| images.iter().find(|target| target.image_id == id).cloned();

    assert_eq!(
        history
            .apply_sync(
                &writer,
                &sessions,
                "first",
                &clipboard,
                &groups,
                &images[..1]
            )
            .ok,
        1
    );
    let first_sidecar = sidecar_path(&images[0].image);
    let first_bytes = fs::read(&first_sidecar).unwrap();
    assert_eq!(
        history
            .apply_sync(&writer, &sessions, "second", &clipboard, &groups, &images)
            .ok,
        2
    );

    let lock = FileSoftLock::new();
    let guard = lock.acquire(&sidecar_path(&images[1].image)).unwrap();
    let locked = history.undo(&writer, &sessions, "second", resolve).unwrap();
    assert_eq!(
        (locked.ok, locked.skipped_count, locked.failed_count),
        (0, 1, 0)
    );
    assert_eq!(locked.skipped[0].reason, SkipReason::Locked);
    assert_eq!(locked.skipped[0].image_id, images[1].image_id);
    drop(guard);

    let restored = history.undo(&writer, &sessions, "second", resolve).unwrap();
    assert_eq!(
        (restored.ok, restored.skipped_count, restored.failed_count),
        (1, 0, 0)
    );
    assert_eq!(fs::read(&first_sidecar).unwrap(), first_bytes);
    assert_eq!(disk_params(&images[1]), disk_params(&image(dir.path(), 3)));

    params.exposure.ev = 2.0;
    let (later, _) = SettingsClipboard::copy("source".into(), &params, &groups).unwrap();
    assert_eq!(
        history
            .apply_sync(&writer, &sessions, "later", &later, &groups, &images[..1])
            .ok,
        1
    );
    let later_bytes = fs::read(&first_sidecar).unwrap();
    let skipped = history.undo(&writer, &sessions, "first", resolve).unwrap();
    assert_eq!(
        (skipped.ok, skipped.skipped_count, skipped.failed_count),
        (0, 1, 0)
    );
    assert_eq!(skipped.skipped[0].reason, SkipReason::EditedAfterBatch);
    assert_eq!(fs::read(first_sidecar).unwrap(), later_bytes);
}
