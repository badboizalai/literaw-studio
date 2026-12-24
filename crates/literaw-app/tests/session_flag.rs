//! TC-UNIT-SHELL-015: session flag state machine (open / close / clean exit / kill)
//! and guarantee that no filename or path is ever written to `settings.json` (REQ-U01-24, AC-U01-19).

use literaw_app::shell::session_flag::{
    MAX_OPEN_IMAGES, SessionFlag, SessionFlagError, SessionFlagStore, SessionModule,
};
use serde_json::{Value, json};
use std::fs;
use tempfile::TempDir;

// TC-UNIT-SHELL-015
#[test]
fn kill_with_two_open_images_requires_restore_and_clean_exit_clears_it() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("settings.json");

    // Pre-populate settings.json with unrelated keys to verify they are preserved.
    fs::write(
        &path,
        serde_json::to_vec_pretty(&json!({
            "schema_version": 2,
            "theme": "dark",
            "ui": {
                "level": "advanced",
                "module": "retouch"
            }
        }))
        .expect("serialize"),
    )
    .expect("write seed");

    {
        let mut store = SessionFlagStore::open(&path).expect("open store");
        assert!(store.pending_restore().is_none());

        store
            .open_image("img_0001", Some(SessionModule::Edit))
            .expect("open img_0001");
        store
            .open_image("img_0002", Some(SessionModule::Retouch))
            .expect("open img_0002");
        // Drop without mark_clean_exit() -> simulates kill -9.
    }

    // No lingering .tmp file after atomic writes.
    assert!(!path.with_extension("tmp").exists());

    // Raw settings.json preserves existing keys and writes ui.session properly.
    let raw: Value = serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
    assert_eq!(raw["schema_version"], 2);
    assert_eq!(raw["theme"], "dark");
    assert_eq!(raw["ui"]["level"], "advanced");
    assert_eq!(raw["ui"]["session"]["clean_exit"], false);
    assert_eq!(
        raw["ui"]["session"]["open_images"],
        json!(["img_0001", "img_0002"])
    );
    assert_eq!(raw["ui"]["session"]["module"], "retouch");

    // Reopen after simulated kill -> pending restore lists both image IDs and last module.
    let mut reopened = SessionFlagStore::open(&path).expect("reopen");
    assert_eq!(
        reopened.pending_restore(),
        Some(&SessionFlag {
            clean_exit: false,
            open_images: vec!["img_0001".into(), "img_0002".into()],
            module: Some(SessionModule::Retouch),
        })
    );

    // Clean exit clears restore flag for next startup.
    reopened.mark_clean_exit().expect("clean exit");
    drop(reopened);

    let after_clean = SessionFlagStore::open(&path).expect("reopen after clean exit");
    assert!(after_clean.pending_restore().is_none());
}

// TC-UNIT-SHELL-015
#[test]
fn close_image_removes_id_and_closing_all_leaves_nothing_to_restore() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("settings.json");

    {
        let mut store = SessionFlagStore::open(&path).expect("open");
        store
            .open_image("img_a", Some(SessionModule::Edit))
            .expect("open a");
        store.open_image("img_b", None).expect("open b");
        store.close_image("img_a").expect("close a");
    }

    let mut reopened = SessionFlagStore::open(&path).expect("reopen");
    let pending = reopened.pending_restore().expect("one image still open");
    assert_eq!(pending.open_images, vec!["img_b"]);

    reopened.close_image("img_b").expect("close b");
    drop(reopened);

    let after_all_closed = SessionFlagStore::open(&path).expect("reopen");
    assert!(after_all_closed.pending_restore().is_none());
}

// TC-UNIT-SHELL-015
#[test]
fn dismiss_prevents_dialog_on_subsequent_start() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("settings.json");

    {
        let mut store = SessionFlagStore::open(&path).expect("open");
        store
            .open_image("img_1", Some(SessionModule::Effects))
            .expect("open");
    }

    let mut reopened = SessionFlagStore::open(&path).expect("reopen");
    assert!(reopened.pending_restore().is_some());
    reopened.dismiss().expect("dismiss");
    drop(reopened);

    let next_start = SessionFlagStore::open(&path).expect("reopen next");
    assert!(next_start.pending_restore().is_none());
}

// TC-UNIT-SHELL-015
#[test]
fn open_images_is_capped_at_three_and_deduplicates_most_recent() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("settings.json");

    let mut store = SessionFlagStore::open(&path).expect("open");
    store.open_image("id1", None).expect("id1");
    store.open_image("id2", None).expect("id2");
    store.open_image("id3", None).expect("id3");
    store.open_image("id4", None).expect("id4");
    assert_eq!(store.flag().open_images.len(), MAX_OPEN_IMAGES);
    assert_eq!(store.flag().open_images, vec!["id2", "id3", "id4"]);

    // Re-opening an already open id moves it to the end without duplicating.
    store.open_image("id2", None).expect("id2 again");
    assert_eq!(store.flag().open_images, vec!["id3", "id4", "id2"]);
}

// TC-UNIT-SHELL-015 (DoD: never write filenames or paths into settings.json)
#[test]
fn rejects_paths_and_filenames_as_image_id() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("settings.json");

    let mut store = SessionFlagStore::open(&path).expect("open");
    for bad in [
        "",
        "D:\\Photos\\IMG_0001.RAF",
        "/home/user/IMG_0001.ARW",
        "../secret.raf",
        "C:IMG.CR3",
    ] {
        let err = store
            .open_image(bad, None)
            .expect_err("path-like image_id must be rejected");
        assert!(matches!(err, SessionFlagError::InvalidImageId));
    }
    assert!(store.flag().open_images.is_empty());
}
