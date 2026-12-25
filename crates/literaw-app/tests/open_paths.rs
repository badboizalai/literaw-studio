//! Drag-drop / argv / single-instance paths (T-U01-12).

#![allow(clippy::expect_used)]

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::events::{AppOpenPaths, MAX_EVENT_PAYLOAD, serialized_event_size};
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::shell::open_paths::{PendingPaths, batches, existing_paths};

struct Silent;
impl LibrarySink for Silent {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

fn text(p: &std::path::Path) -> String {
    p.to_str().expect("utf-8").to_owned()
}

// TC-UNIT-SHELL-014: folder, RAF, docx, path > 260 characters, NFD.
#[test]
fn classifies_folder_raf_docx_long_and_nfd_paths() {
    let tmp = tempfile::tempdir().expect("tmp");
    let library = Library::open(tmp.path().join("index.db"), Arc::new(Silent)).expect("library");
    let long = tmp.path().join("a".repeat(100)).join("b".repeat(100));
    // "Ảnh cưới" decomposed: the bytes must survive unchanged.
    let nfd = tmp.path().join("A\u{309}nh cu\u{31b}o\u{31b}\u{301}i");
    for dir in [&long, &nfd] {
        fs::create_dir_all(dir).expect("dir");
    }
    let raf = long.join(format!("{}.RAF", "c".repeat(80)));
    let nfd_raf = nfd.join("IMG 1.raf");
    let docx = nfd.join("notes.docx");
    for file in [&raf, &nfd_raf, &docx] {
        fs::write(file, b"x").expect("file");
    }
    assert!(text(&raf).len() > 260);

    let wanted = [text(&nfd), text(&raf), text(&nfd_raf), text(&docx)];
    let args = wanted.iter().map(OsString::from);
    assert_eq!(existing_paths(args, tmp.path()), wanted);

    assert!(library.open_path(&nfd).expect("folder").image_id.is_none());
    for file in [&raf, &nfd_raf] {
        assert!(library.open_path(file).expect("raf").image_id.is_some());
    }
    let err = library.open_path(&docx).expect_err("docx");
    assert_eq!(err.code, ErrorCode::InvalidArg);
}

// TC-UNIT-SHELL-014: argv filtering.
#[test]
fn keeps_only_existing_paths_and_resolves_them_against_the_callers_directory() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::write(tmp.path().join("a.raf"), b"x").expect("file");
    let args = ["--flag", "missing.raf", "", "a.raf"].map(OsString::from);
    assert_eq!(
        existing_paths(args, tmp.path()),
        [text(&tmp.path().join("a.raf"))]
    );
}

#[test]
fn long_lists_are_split_below_the_event_limit_without_loss() {
    let paths: Vec<String> = (0..500)
        .map(|i| format!(r"\\?\UNC\máy chủ\ảnh cưới\{i:0>100}.RAF"))
        .collect();
    let events: Vec<AppOpenPaths> = batches(paths.clone());
    assert!(events.len() > 1);
    for event in &events {
        assert!(serialized_event_size(event).expect("json") <= MAX_EVENT_PAYLOAD);
    }
    let joined: Vec<String> = events.into_iter().flat_map(|e| e.paths).collect();
    assert_eq!(joined, paths);
    assert!(batches(Vec::new()).is_empty());
}

#[test]
fn paths_wait_until_the_ui_listens() {
    let pending = PendingPaths::default();
    let one = vec![text(&PathBuf::from("a.raf"))];
    assert!(pending.push(one.clone()).is_empty());
    assert_eq!(pending.ready(), one);
    assert_eq!(pending.push(one.clone()), one);
    assert!(pending.ready().is_empty());
}
