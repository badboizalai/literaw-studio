//! Offline folders and the folder watcher (SPEC-U02 REQ-U02-22..24).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use literaw_core::params::SourceKind;
use literaw_io::library::{
    FolderWatcher, LibraryIndex, MetaEdit, OfflineQueue, OfflineReason, probe, scan_folder,
    watch_folder,
};
use literaw_io::sidecar::{Flag, SidecarWriter, SourceInfo, load, sidecar_path};

const HASH: &str = "0123456789abcdef";

fn source() -> SourceInfo {
    SourceInfo {
        filename: "a.raf".to_owned(),
        size: 1,
        fast_hash: HASH.to_owned(),
        kind: SourceKind::Raw,
        camera: None,
        orientation: None,
        extra: serde_json::Map::new(),
    }
}

fn watched(dir: &Path) -> (FolderWatcher, Receiver<()>) {
    let (tx, rx) = channel();
    let watcher = watch_folder(dir, false, move || {
        let _ = tx.send(());
    })
    .unwrap();
    (watcher, rx)
}

// TC-INT-IO-004: a vanished folder is reported as offline, not as empty.
#[test]
fn probe_reports_missing_folder() {
    let tmp = tempfile_dir("probe");
    assert_eq!(probe(&tmp), Ok(()));
    fs::remove_dir_all(&tmp).unwrap();
    assert_eq!(probe(&tmp), Err(OfflineReason::Missing));
}

// TC-INT-IO-004: no read permission.
#[cfg(unix)]
#[test]
fn probe_reports_lost_permission() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile_dir("perm");
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o000)).unwrap();
    // root ignores the mode bits.
    let denied = fs::read_dir(&tmp).is_err();
    let got = probe(&tmp);
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o700)).unwrap();
    if denied {
        assert_eq!(got, Err(OfflineReason::Permission));
    }
    fs::remove_dir_all(&tmp).unwrap();
}

// TC-INT-IO-004: rating/flag made while the drive is gone are written when it returns.
#[test]
fn queued_meta_is_written_when_the_drive_returns() {
    let tmp = tempfile_dir("queue");
    let drive = tmp.join("usb");
    let image = drive.join("a.raf");
    let writer = SidecarWriter::start();
    let mut queue = OfflineQueue::default();

    let rating = MetaEdit {
        rating: Some(4),
        flag: None,
    };
    let flag = MetaEdit {
        rating: None,
        flag: Some(Some(Flag::Pick)),
    };
    queue.push(&image, source(), rating);
    queue.push(&image, source(), flag);
    assert_eq!(queue.flush(&writer), 0);
    assert_eq!(queue.len(), 1);
    assert!(!drive.exists(), "nothing is created while offline");

    fs::create_dir(&drive).unwrap();
    fs::write(&image, b"x").unwrap();
    assert_eq!(queue.flush(&writer), 1);
    assert!(queue.is_empty());
    let doc = load(&sidecar_path(&image), HASH, 1).unwrap().unwrap().doc;
    assert_eq!(doc.meta.rating, Some(4));
    assert_eq!(doc.meta.flag, Some(Flag::Pick));
    fs::remove_dir_all(&tmp).unwrap();
}

// TC-INT-LIB-007: 20 files copied in and 5 deleted reach the listener < 3 s, coalesced,
// and the refresh diff that follows matches.
#[test]
fn burst_is_coalesced_and_refresh_sees_it() {
    let tmp = tempfile_dir("burst");
    let dir = tmp.join("shoot");
    fs::create_dir(&dir).unwrap();
    for i in 0..5 {
        fs::write(dir.join(format!("old{i}.raf")), b"x").unwrap();
    }
    let index = LibraryIndex::open(tmp.join("index.db")).unwrap();
    scan_folder(&index, &dir, false).unwrap();

    let (watcher, rx) = watched(&dir);
    let start = Instant::now();
    for i in 0..20 {
        fs::write(dir.join(format!("new{i}.raf")), b"x").unwrap();
    }
    for i in 0..5 {
        fs::remove_file(dir.join(format!("old{i}.raf"))).unwrap();
    }
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(
        rx.recv_timeout(Duration::from_secs(1)).is_err(),
        "one burst, one call"
    );

    let diff = scan_folder(&index, &dir, false).unwrap().diff;
    assert_eq!((diff.added.len(), diff.removed.len()), (20, 5));
    // Reading the folder must not wake the watcher again (refresh loop).
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
    // Windows cannot delete files that are still open.
    drop((watcher, index));
    fs::remove_dir_all(&tmp).unwrap();
}

// TC-INT-IO-006: a rename made outside the app is reported.
#[test]
fn rename_is_reported() {
    let tmp = tempfile_dir("rename");
    fs::write(tmp.join("a.raf"), b"x").unwrap();
    let (watcher, rx) = watched(&tmp);
    fs::rename(tmp.join("a.raf"), tmp.join("b.raf")).unwrap();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    drop(watcher);
    fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn watching_a_missing_folder_fails() {
    let tmp = tempfile_dir("missing");
    assert!(watch_folder(&tmp.join("none"), false, || {}).is_err());
    fs::remove_dir_all(&tmp).unwrap();
}

/// Empty directory under the system temp dir, unique per test and process.
fn tempfile_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("literaw-watch-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
