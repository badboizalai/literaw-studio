//! T-P13-13 — fallback sidecar folder `%LOCALAPPDATA%/LiteRAW/sidecars/` (REQ-P13-24, AC-P13-11).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use literaw_io::sidecar::{
    fallback_sidecar_path_in, load_with_fallback, sidecar_path, write_fallback,
};
use serde_json::Value;

const HASH: &str = "b3:9f2c4e1a0b7d6c5e8f9a1b2c3d4e5f60";
const SIZE: u64 = 52_428_800;
const V3_FULL: &str = include_str!("fixtures/sidecars/v3/full.literaw.json");

/// Unique temp base dir (stands in for `%LOCALAPPDATA%`), removed on drop.
struct TmpDir(PathBuf);

impl TmpDir {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("literaw-fallback-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// TC-INT-IO-004: fallback write lands in the sidecars folder, and reopening the image loads it.
#[test]
fn tc_int_io_004_fallback_write_then_reload() {
    let base = TmpDir::new("reload");
    let image = base.0.join("IMG_0001.RAF");
    let fallback = fallback_sidecar_path_in(&base.0, HASH);
    assert_eq!(
        fallback,
        base.0
            .join("LiteRAW")
            .join("sidecars")
            .join("b3_9f2c4e1a0b7d6c5e8f9a1b2c3d4e5f60.literaw.json")
    );

    let raw: Value = serde_json::from_str(V3_FULL).unwrap();
    let report = write_fallback(&fallback, V3_FULL.as_bytes()).unwrap();
    assert!(report.wrote && report.fallback && !report.made_bak);
    assert!(!sidecar_path(&image).exists());

    let loaded = load_with_fallback(&sidecar_path(&image), &fallback, HASH, SIZE)
        .unwrap()
        .expect("fallback copy is loaded when no sidecar sits beside the image");
    assert_eq!(loaded.doc.raw, raw);
}

// TC-INT-IO-004: a sidecar beside the image wins over the fallback copy.
#[test]
fn tc_int_io_004_sidecar_beside_image_wins() {
    let base = TmpDir::new("priority");
    let image = base.0.join("IMG_0002.RAF");
    let fallback = fallback_sidecar_path_in(&base.0, HASH);
    write_fallback(&fallback, V3_FULL.as_bytes()).unwrap();

    let mut beside: Value = serde_json::from_str(V3_FULL).unwrap();
    beside["ext"] = serde_json::json!({ "marker": 1 });
    std::fs::write(sidecar_path(&image), beside.to_string()).unwrap();

    let loaded = load_with_fallback(&sidecar_path(&image), &fallback, HASH, SIZE)
        .unwrap()
        .expect("sidecar beside the image is loaded");
    assert_eq!(loaded.doc.raw["ext"]["marker"], 1);
}

// TC-INT-IO-004: neither file present -> None (caller starts from defaults).
#[test]
fn tc_int_io_004_no_sidecar_anywhere_is_none() {
    let base = TmpDir::new("none");
    let image = base.0.join("IMG_0003.RAF");
    let fallback = fallback_sidecar_path_in(&base.0, HASH);
    let loaded = load_with_fallback(&sidecar_path(&image), &fallback, HASH, SIZE).unwrap();
    assert!(loaded.is_none());
}
