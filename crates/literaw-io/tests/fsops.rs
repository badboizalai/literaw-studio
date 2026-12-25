//! Safe library file operations: Trash + restore, rename, move with sidecar
//! (SPEC-U02 T-U02-10, REQ-U02-19, REQ-U02-20, AC-U02-16).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use literaw_io::library::{
    FsOpError, image_bundle, move_image, rename_image, restore_trashed, trash_images,
};
use literaw_io::sidecar::{backup_path, sidecar_path};

fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("fsops")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_bundle(
    dir: &Path,
    name: &str,
    raw: &[u8],
    sc: Option<&[u8]>,
    bak: Option<&[u8]>,
) -> PathBuf {
    let img = dir.join(name);
    fs::write(&img, raw).unwrap();
    let sc_path = sidecar_path(&img);
    if let Some(bytes) = sc {
        fs::write(&sc_path, bytes).unwrap();
    }
    if let Some(bytes) = bak {
        fs::write(backup_path(&sc_path), bytes).unwrap();
    }
    img
}

fn blake3_file(path: &Path) -> blake3::Hash {
    blake3::hash(&fs::read(path).unwrap())
}

// TC-INT-LIB-005: bundle collects image + .literaw.json + .bak when present.
#[test]
fn tc_int_lib_005_bundle_collects_existing_files() {
    let root = dir("bundle");
    let img = write_bundle(&root, "IMG_1.RAF", b"RAWDATA", Some(b"{}"), Some(b"{old}"));
    let sc = sidecar_path(&img);
    let bak = backup_path(&sc);
    assert_eq!(image_bundle(&img).unwrap(), vec![img.clone(), sc, bak]);

    let solo = write_bundle(&root, "SOLO.ARW", b"SOLO", None, None);
    assert_eq!(image_bundle(&solo).unwrap(), vec![solo]);

    assert_eq!(
        image_bundle(&root.join("MISSING.RAF")),
        Err(FsOpError::NotFound)
    );
}

// TC-INT-LIB-005, TC-INT-IO-003: trashing sends image + sidecar + .bak to OS Trash and restores all 3 bit-for-bit.
#[test]
fn tc_int_lib_005_trash_and_restore_bundle() {
    let root = dir("trash_restore");
    let raw = b"FUJIFILM-RAW-BYTES-0123456789";
    let sc_bytes = br#"{"schema_version":1,"meta":{"rating":4}}"#;
    let bak_bytes = br#"{"schema_version":1,"meta":{"rating":3}}"#;
    let img = write_bundle(&root, "IMG_001.RAF", raw, Some(sc_bytes), Some(bak_bytes));
    let sc = sidecar_path(&img);
    let bak = backup_path(&sc);
    let hash_before = blake3_file(&img);

    let receipt = trash_images(&[&img]).unwrap();
    assert_eq!(receipt.paths().len(), 3);
    assert!(!img.exists());
    assert!(!sc.exists());
    assert!(!bak.exists());

    let restored = restore_trashed(&receipt).unwrap();
    assert_eq!(restored, 3);
    assert!(img.exists());
    assert!(sc.exists());
    assert!(bak.exists());
    // TC-INT-IO-003: original image bytes unmodified.
    assert_eq!(blake3_file(&img), hash_before);
    assert_eq!(fs::read(&sc).unwrap(), sc_bytes);
    assert_eq!(fs::read(&bak).unwrap(), bak_bytes);
}

// TC-INT-LIB-005: restore refuses to overwrite if a new file now occupies the original path.
#[test]
fn tc_int_lib_005_restore_refuses_collision() {
    let root = dir("trash_collision");
    let img = write_bundle(&root, "IMG_COLLIDE.RAF", b"OLD_RAW", Some(b"{old}"), None);
    let receipt = trash_images(&[&img]).unwrap();
    assert!(!img.exists());

    // A new file appears at the original path.
    fs::write(&img, b"NEW_RAW").unwrap();
    let new_hash = blake3_file(&img);

    let err = restore_trashed(&receipt).unwrap_err();
    assert_eq!(err, FsOpError::Exists);
    // New file must not be overwritten.
    assert_eq!(blake3_file(&img), new_hash);

    // Clean up: remove colliding file and restore so Trash stays clean.
    fs::remove_file(&img).unwrap();
    let _ = restore_trashed(&receipt);
}

// TC-INT-LIB-005: UNC network paths are rejected before attempting deletion (Q-U02-06).
#[test]
fn tc_int_lib_005_trash_rejects_unc_paths() {
    assert_eq!(
        trash_images(&[Path::new(r"\\nas\share\IMG_1.RAF")]),
        Err(FsOpError::TrashUnavailable)
    );
    assert_eq!(
        trash_images(&[Path::new(r"\\?\UNC\nas\share\IMG_1.RAF")]),
        Err(FsOpError::TrashUnavailable)
    );
}

// TC-INT-LIB-005, TC-INT-IO-003: rename moves image + sidecar + .bak and keeps bytes identical.
#[test]
fn tc_int_lib_005_rename_with_sidecar_and_bak() {
    let root = dir("rename_ok");
    let img = write_bundle(
        &root,
        "IMG_1.RAF",
        b"RAW-CONTENT",
        Some(b"SC"),
        Some(b"BAK"),
    );
    let hash_before = blake3_file(&img);

    let dest = rename_image(&img, "Cuoi_001.RAF").unwrap();
    assert_eq!(dest, root.join("Cuoi_001.RAF"));
    assert!(!img.exists());
    assert!(!sidecar_path(&img).exists());
    assert!(!backup_path(&sidecar_path(&img)).exists());

    assert!(dest.exists());
    // TC-INT-IO-003: original image bytes unmodified.
    assert_eq!(blake3_file(&dest), hash_before);
    assert_eq!(fs::read(sidecar_path(&dest)).unwrap(), b"SC");
    assert_eq!(fs::read(backup_path(&sidecar_path(&dest))).unwrap(), b"BAK");
}

// TC-INT-LIB-005, TC-INT-IO-003: rename refuses to overwrite an existing image or sidecar.
#[test]
fn tc_int_lib_005_rename_refuses_overwrite() {
    let root = dir("rename_exists");
    let src = write_bundle(&root, "A.RAF", b"SRC-RAW", Some(b"SRC-SC"), None);
    let existing = write_bundle(&root, "B.RAF", b"DST-RAW", Some(b"DST-SC"), None);
    let src_hash = blake3_file(&src);
    let dst_hash = blake3_file(&existing);

    assert_eq!(rename_image(&src, "B.RAF"), Err(FsOpError::Exists));
    assert_eq!(blake3_file(&src), src_hash);
    assert_eq!(blake3_file(&existing), dst_hash);
    assert_eq!(fs::read(sidecar_path(&src)).unwrap(), b"SRC-SC");
    assert_eq!(fs::read(sidecar_path(&existing)).unwrap(), b"DST-SC");

    // Even when only the destination sidecar exists, refuse overwrite.
    let orphan_sc = sidecar_path(&root.join("C.RAF"));
    fs::write(&orphan_sc, b"ORPHAN").unwrap();
    assert_eq!(rename_image(&src, "C.RAF"), Err(FsOpError::Exists));
    assert!(src.exists());
    assert_eq!(fs::read(&orphan_sc).unwrap(), b"ORPHAN");
}

// TC-INT-LIB-005: rename rejects invalid filenames (empty, traversal, separators).
#[test]
fn tc_int_lib_005_rename_rejects_invalid_names() {
    let root = dir("rename_invalid");
    let src = write_bundle(&root, "A.RAF", b"RAW", None, None);

    for bad in ["", ".", "..", "sub/A.RAF", r"sub\A.RAF", "a\0b.RAF"] {
        assert_eq!(
            rename_image(&src, bad),
            Err(FsOpError::InvalidName),
            "name={bad:?}"
        );
    }
    assert!(src.exists());
}

// TC-INT-LIB-005, TC-INT-IO-003: move_image moves image + sidecar + .bak to destination dir without overwriting.
#[test]
fn tc_int_lib_005_move_with_sidecar_and_no_overwrite() {
    let root = dir("move_ok");
    let src_dir = root.join("src");
    let dst_dir = root.join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let img = write_bundle(
        &src_dir,
        "IMG_2.ARW",
        b"ARW-BYTES",
        Some(b"SC2"),
        Some(b"BAK2"),
    );
    let hash_before = blake3_file(&img);

    let moved = move_image(&img, &dst_dir).unwrap();
    assert_eq!(moved, dst_dir.join("IMG_2.ARW"));
    assert!(!img.exists());
    assert!(!sidecar_path(&img).exists());
    assert!(!backup_path(&sidecar_path(&img)).exists());
    assert_eq!(blake3_file(&moved), hash_before);
    assert_eq!(fs::read(sidecar_path(&moved)).unwrap(), b"SC2");
    assert_eq!(
        fs::read(backup_path(&sidecar_path(&moved))).unwrap(),
        b"BAK2"
    );

    // Moving another file with the same name into dst_dir must fail with Exists.
    let dup = write_bundle(&src_dir, "IMG_2.ARW", b"OTHER-BYTES", None, None);
    let dup_hash = blake3_file(&dup);
    assert_eq!(move_image(&dup, &dst_dir), Err(FsOpError::Exists));
    assert_eq!(blake3_file(&dup), dup_hash);
    assert_eq!(blake3_file(&moved), hash_before);
}

// REQ-U02-26: FsOpError Display/Debug must never contain file paths or names.
#[test]
fn error_messages_never_leak_paths() {
    let root = dir("privacy");
    let secret = root.join("Khách_VIP_Hạnh.RAF");
    let err = rename_image(&secret, "new.RAF").unwrap_err();
    let msg = format!("{err} {err:?}");
    assert!(!msg.contains("Khách"));
    assert!(!msg.contains("Hạnh"));
    assert!(!msg.contains("privacy"));
}
