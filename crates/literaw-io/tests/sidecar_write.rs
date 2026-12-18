//! T-P13-05 — `write_atomic`, `.bak`, `sweep_temp`, and Unicode / long paths.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use literaw_io::sidecar::{
    ORPHAN_TMP_AGE, SIDECAR_SUFFIX, SidecarError, backup_path, sidecar_path, sweep_temp,
    write_atomic,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("literaw-io-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tmp_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect()
}

// TC-UNIT-SIDE-001: atomic write creates target cleanly with no leftover .tmp files.
#[test]
fn write_atomic_creates_file_and_leaves_no_tmp() {
    let dir = TempDir::new("atomic-new");
    let target = sidecar_path(&dir.path().join("IMG_0001.RAF"));
    let body = b"{\"schema_version\":3}\n";

    let report = write_atomic(&target, body, true).unwrap();
    assert!(report.wrote);
    assert!(!report.made_bak);
    assert!(!report.fallback);
    assert!(report.ms >= 0.0);

    assert_eq!(fs::read(&target).unwrap(), body);
    assert!(!backup_path(&target).exists());
    assert!(tmp_files(dir.path()).is_empty());
}

// TC-UNIT-SIDE-001: backup semantics for first overwrite, subsequent overwrite, and make_bak=false.
#[test]
fn write_atomic_backup_behavior() {
    let dir = TempDir::new("atomic-bak");
    let target = sidecar_path(&dir.path().join("IMG_0002.RAF"));
    let bak = backup_path(&target);

    write_atomic(&target, b"v1", false).unwrap();
    assert!(!bak.exists());

    // Overwrite without backup keeps no .bak.
    let r2 = write_atomic(&target, b"v2", false).unwrap();
    assert!(!r2.made_bak);
    assert_eq!(fs::read(&target).unwrap(), b"v2");
    assert!(!bak.exists());

    // Overwrite with backup saves v2 byte-identically to .bak.
    let r3 = write_atomic(&target, b"v3", true).unwrap();
    assert!(r3.made_bak);
    assert_eq!(fs::read(&target).unwrap(), b"v3");
    assert_eq!(fs::read(&bak).unwrap(), b"v2");

    // Subsequent overwrite with make_bak=false leaves .bak untouched.
    let r4 = write_atomic(&target, b"v4", false).unwrap();
    assert!(!r4.made_bak);
    assert_eq!(fs::read(&target).unwrap(), b"v4");
    assert_eq!(fs::read(&bak).unwrap(), b"v2");

    // Subsequent overwrite with make_bak=true replaces .bak with v4.
    let r5 = write_atomic(&target, b"v5", true).unwrap();
    assert!(r5.made_bak);
    assert_eq!(fs::read(&target).unwrap(), b"v5");
    assert_eq!(fs::read(&bak).unwrap(), b"v4");

    assert!(tmp_files(dir.path()).is_empty());
}

// TC-UNIT-SIDE-001: error cases return SidecarError::Write and leave no .tmp behind.
#[test]
fn write_atomic_errors() {
    let missing_dir = TempDir::new("atomic-err");
    let missing_target = missing_dir
        .path()
        .join("no_such_dir")
        .join("a.literaw.json");
    assert!(matches!(
        write_atomic(&missing_target, b"{}", false),
        Err(SidecarError::Write(_))
    ));

    // Path without a filename (e.g. root or empty).
    assert!(matches!(
        write_atomic(Path::new(""), b"{}", false),
        Err(SidecarError::Write(_))
    ));
}

// TC-UNIT-SIDE-001: sweep_temp removes only orphaned sidecar temp files older than 24 h.
#[test]
fn sweep_temp_removes_only_old_sidecar_tmps() {
    let dir = TempDir::new("sweep");
    let now = SystemTime::now();
    let old_time = now - ORPHAN_TMP_AGE - Duration::from_mins(1);
    let recent_time = now - Duration::from_mins(1);
    let future_time = now + Duration::from_hours(1);

    let touch = |name: &str, mtime: SystemTime| -> PathBuf {
        let p = dir.path().join(name);
        let f = File::create(&p).unwrap();
        f.set_modified(mtime).unwrap();
        p
    };

    let old_sidecar_tmp = touch(".~IMG_0001.RAF.literaw.json.123.deadbeef.tmp", old_time);
    let old_bak_tmp = touch(".~IMG_0001.RAF.literaw.json.bak.123.cafebabe.tmp", old_time);
    let recent_tmp = touch(".~IMG_0001.RAF.literaw.json.123.11111111.tmp", recent_time);
    let future_tmp = touch(".~IMG_0001.RAF.literaw.json.123.22222222.tmp", future_time);
    let unrelated_old_tmp = touch(".~other_app.123.tmp", old_time);
    let real_sidecar = touch("IMG_0001.RAF.literaw.json", old_time);
    let real_bak = touch("IMG_0001.RAF.literaw.json.bak", old_time);

    // Directory with a matching name must never be removed.
    let matching_dir = dir.path().join(".~DIR.literaw.json.123.0000.tmp");
    fs::create_dir(&matching_dir).unwrap();

    let removed = sweep_temp(dir.path());
    assert_eq!(removed, 2);

    assert!(!old_sidecar_tmp.exists());
    assert!(!old_bak_tmp.exists());
    assert!(recent_tmp.exists());
    assert!(future_tmp.exists());
    assert!(unrelated_old_tmp.exists());
    assert!(real_sidecar.exists());
    assert!(real_bak.exists());
    assert!(matching_dir.is_dir());

    // Missing directory returns 0 without panicking.
    assert_eq!(sweep_temp(&dir.path().join("does-not-exist")), 0);
}

// TC-UNIT-SIDE-006: Unicode NFC/NFD, spaces, multiple dots, and >260-char paths.
#[test]
fn sidecar_path_preserves_nfc_nfd_and_spaces() {
    // NFC: "Chị Hạnh" vs NFD: "Chi\u{0323} Ha\u{0323}nh"
    let nfc = Path::new("Ảnh cưới/Chị Hạnh.RAF");
    let nfd = Path::new("Ảnh cưới/Chi\u{0323} Ha\u{0323}nh.RAF");
    let composed = sidecar_path(nfc);
    let decomposed = sidecar_path(nfd);

    assert_eq!(
        composed.to_str().unwrap(),
        format!("Ảnh cưới/Chị Hạnh.RAF{SIDECAR_SUFFIX}")
    );
    assert_eq!(
        decomposed.to_str().unwrap(),
        format!("Ảnh cưới/Chi\u{0323} Ha\u{0323}nh.RAF{SIDECAR_SUFFIX}")
    );
    assert_ne!(composed.as_os_str(), decomposed.as_os_str());

    let multi_dot = sidecar_path(Path::new("IMG 0001.edit.v2.RAF"));
    assert_eq!(
        multi_dot.to_str().unwrap(),
        "IMG 0001.edit.v2.RAF.literaw.json"
    );
}

// TC-UNIT-SIDE-006: write and read back Unicode NFC/NFD and paths > 260 characters.
#[test]
fn write_atomic_unicode_and_long_path() {
    let dir = TempDir::new("unicode-long");

    let composed_dir = dir.path().join("Ảnh cưới").join("Chị Hạnh");
    fs::create_dir_all(&composed_dir).unwrap();
    let composed_target = sidecar_path(&composed_dir.join("IMG 0001.RAF"));
    write_atomic(&composed_target, b"{\"nfc\":true}\n", false).unwrap();
    assert_eq!(fs::read(&composed_target).unwrap(), b"{\"nfc\":true}\n");

    let decomposed_dir = dir.path().join("Chi\u{0323} Ha\u{0323}nh (NFD)");
    fs::create_dir_all(&decomposed_dir).unwrap();
    let decomposed_target = sidecar_path(&decomposed_dir.join("A\u{0309}nh 0002.RAF"));
    write_atomic(&decomposed_target, b"{\"nfd\":true}\n", false).unwrap();
    assert_eq!(fs::read(&decomposed_target).unwrap(), b"{\"nfd\":true}\n");

    // Build a nested path strictly longer than 260 characters.
    let mut deep = dir.path().to_path_buf();
    for i in 0..8 {
        deep.push(format!("thu-muc-anh-cuoi-rat-dai-so-{i:02}-xxxxxxxxxx"));
    }
    fs::create_dir_all(&deep).unwrap();
    let long_target = sidecar_path(&deep.join("IMG 0001.RAF"));
    assert!(
        long_target.to_string_lossy().chars().count() > 260,
        "expected > 260 chars, got {}",
        long_target.to_string_lossy().chars().count()
    );

    write_atomic(&long_target, b"{\"long\":1}\n", true).unwrap();
    write_atomic(&long_target, b"{\"long\":2}\n", true).unwrap();
    assert_eq!(fs::read(&long_target).unwrap(), b"{\"long\":2}\n");
    assert_eq!(
        fs::read(backup_path(&long_target)).unwrap(),
        b"{\"long\":1}\n"
    );
    assert!(tmp_files(&deep).is_empty());
}
