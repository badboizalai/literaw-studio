//! Folder scanner: extension filter, `imageId`, batched upsert, refresh diff (SPEC-U02 T-U02-03).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use literaw_io::library::{LibraryIndex, ScanDiff, folder_id, image_id, scan_folder};
use proptest::prelude::*;

/// A fresh, empty directory per test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("library_scan")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, b"x").unwrap();
    path
}

/// A library index outside the scanned folder, and that folder.
fn setup(name: &str) -> (LibraryIndex, PathBuf) {
    let root = dir(name);
    let photos = root.join("photos");
    fs::create_dir_all(&photos).unwrap();
    (LibraryIndex::open(root.join("index.db")).unwrap(), photos)
}

fn column(index: &LibraryIndex, sql: &'static str) -> Vec<String> {
    index
        .read(move |c| {
            c.prepare(sql)?
                .query_map([], |r| r.get(0))?
                .collect::<Result<Vec<String>, _>>()
        })
        .unwrap()
}

// TC-UNIT-LIB-001
#[test]
fn lists_supported_extensions_only() {
    let (index, photos) = setup("extensions");
    let supported = [
        "a.RAF", "b.arw", "c.Sr2", "d.cr2", "e.cr3", "f.nef", "g.nrw", "h.rw2", "i.orf", "j.dng",
        "k.jpg", "l.JPEG", "m.tif", "n.tiff", "o.png",
    ];
    let ignored = [
        "a.RAF.literaw.json",
        "a.xmp",
        "a.jpg.bak",
        ".~a.jpg",
        ".hidden.jpg",
        "desktop.ini",
        "noext",
        "a.gif",
    ];
    for name in supported.iter().chain(&ignored) {
        touch(&photos, name);
    }
    fs::create_dir(photos.join("folder.jpg")).unwrap();

    let scan = scan_folder(&index, &photos, false).unwrap();

    assert_eq!(scan.diff.added.len(), supported.len());
    assert_eq!(
        column(&index, "SELECT filename FROM images ORDER BY filename"),
        supported
    );
    assert_eq!(
        column(&index, "SELECT DISTINCT kind FROM images ORDER BY kind"),
        ["jpeg", "png", "raw", "tiff"]
    );
    // Only `a.RAF` has a sidecar next to it.
    assert_eq!(
        column(&index, "SELECT filename FROM images WHERE has_sidecar = 1"),
        ["a.RAF"]
    );
}

// TC-UNIT-LIB-001
#[cfg(windows)]
#[test]
fn skips_hidden_and_system_attributes() {
    let (index, photos) = setup("attributes");
    for (name, flag) in [("h.jpg", "+h"), ("s.jpg", "+s")] {
        let path = touch(&photos, name);
        let status = std::process::Command::new("attrib")
            .arg(flag)
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let scan = scan_folder(&index, &photos, false).unwrap();
    assert!(scan.diff.added.is_empty());
}

// TC-UNIT-LIB-002
#[test]
fn image_id_ignores_prefix_drive_case_and_separator() {
    let id = image_id(Path::new(r"D:\Ảnh cưới\IMG 1.RAF"));
    assert_eq!(id.len(), 33);
    assert!(id.starts_with('i'));
    for other in [
        r"\\?\D:\Ảnh cưới\IMG 1.RAF",
        r"d:\Ảnh cưới\IMG 1.RAF",
        "D:/Ảnh cưới/IMG 1.RAF",
    ] {
        assert_eq!(image_id(Path::new(other)), id, "{other}");
    }
    assert_eq!(
        image_id(Path::new(r"\\?\UNC\nas\ảnh\a.jpg")),
        image_id(Path::new(r"\\nas\ảnh\a.jpg"))
    );
    // NFC and NFD names are different files.
    assert_ne!(
        image_id(Path::new("D:\\\u{e9}.jpg")),
        image_id(Path::new("D:\\e\u{301}.jpg"))
    );
    assert!(folder_id(Path::new(r"D:\a")).starts_with('f'));
    assert_eq!(
        folder_id(Path::new(r"D:\a\")),
        folder_id(Path::new(r"d:\a"))
    );
}

proptest! {
    // TC-UNIT-LIB-002
    #[test]
    fn image_id_is_stable(
        drive in "[a-z]",
        parts in proptest::collection::vec("[^\\\\/\\x00]{1,12}", 1..6),
    ) {
        let tail = parts.join("\\");
        let plain = format!("{}:\\{tail}", drive.to_uppercase());
        let id = image_id(Path::new(&plain));
        prop_assert_eq!(&image_id(Path::new(&plain)), &id);
        let verbatim = format!("\\\\?\\{drive}:\\{tail}");
        prop_assert_eq!(&image_id(Path::new(&verbatim)), &id);
    }
}

// TC-UNIT-LIB-002
#[test]
fn ids_survive_a_recreated_database() {
    let (index, photos) = setup("recreated");
    touch(&photos, "IMG 1.RAF");
    let first = scan_folder(&index, &photos, false).unwrap();
    let other = LibraryIndex::open(photos.with_file_name("other.db")).unwrap();
    let second = scan_folder(&other, &photos, false).unwrap();
    assert_eq!(first.folder_id, second.folder_id);
    assert_eq!(first.diff.added, second.diff.added);
    assert_eq!(first.diff.added, [image_id(&photos.join("IMG 1.RAF"))]);
}

// TC-INT-IO-005
#[test]
fn unicode_and_long_paths() {
    let (index, photos) = setup("unicode");
    let mut deep = photos.join("Chi\u{323} Ha\u{323}nh"); // NFD
    for i in 0..6 {
        deep = deep.join(format!("{i}-{}", "ả".repeat(30)));
    }
    fs::create_dir_all(&deep).unwrap();
    assert!(deep.as_os_str().len() > 260);
    let name = "A\u{309}nh cu\u{31b}\u{1a1}\u{301}i.jpg";
    touch(&deep, name);

    let scan = scan_folder(&index, &photos, true).unwrap();

    assert_eq!(scan.diff.added, [image_id(&deep.join(name))]);
    assert_eq!(column(&index, "SELECT filename FROM images"), [name]);
    assert_ne!(column(&index, "SELECT filename_nfc FROM images"), [name]);
}

// TC-INT-IO-006
#[test]
fn refresh_reports_the_diff_and_keeps_ratings() {
    let (index, photos) = setup("diff");
    // More than two write batches.
    for i in 0..1100 {
        touch(&photos, &format!("{i:04}.jpg"));
    }
    let first = scan_folder(&index, &photos, false).unwrap();
    assert_eq!(first.diff.added.len(), 1100);
    index
        .write(|c| c.execute("UPDATE images SET rating = 4, width = 10", []))
        .unwrap();
    let same = scan_folder(&index, &photos, false).unwrap();
    assert_eq!(same.diff, ScanDiff::default());

    for i in 0..5 {
        fs::remove_file(photos.join(format!("{i:04}.jpg"))).unwrap();
    }
    for i in 0..20 {
        touch(&photos, &format!("new{i}.jpg"));
    }
    fs::write(photos.join("0010.jpg"), b"longer").unwrap();
    touch(&photos, "0011.jpg.literaw.json");

    let diff = scan_folder(&index, &photos, false).unwrap().diff;

    assert_eq!(diff.added.len(), 20);
    assert_eq!(diff.removed.len(), 5);
    let mut changed = diff.changed;
    changed.sort();
    let mut expected = vec![
        image_id(&photos.join("0010.jpg")),
        image_id(&photos.join("0011.jpg")),
    ];
    expected.sort();
    assert_eq!(changed, expected);
    // A new source loses its metadata, a new sidecar does not; ratings stay.
    assert_eq!(
        column(
            &index,
            "SELECT rating || ':' || ifnull(width, '-') FROM images
             WHERE filename IN ('0010.jpg', '0011.jpg') ORDER BY filename"
        ),
        ["4:-", "4:10"]
    );
    assert_eq!(
        column(&index, "SELECT CAST(image_count AS TEXT) FROM folders"),
        ["1115"]
    );
}

// TC-INT-IO-006
#[test]
fn recursive_refresh_drops_deleted_subfolders_only() {
    let (index, photos) = setup("recursive");
    let sub = photos.join("sub");
    let hidden = photos.join(".hidden");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(&hidden).unwrap();
    touch(&photos, "a.jpg");
    touch(&sub, "b.jpg");
    touch(&hidden, "c.jpg");

    let first = scan_folder(&index, &photos, true).unwrap();
    assert_eq!(first.diff.added.len(), 2);
    // A flat rescan leaves the subfolder alone.
    let flat = scan_folder(&index, &photos, false).unwrap().diff;
    assert!(flat.removed.is_empty());

    fs::remove_dir_all(&sub).unwrap();
    let diff = scan_folder(&index, &photos, true).unwrap().diff;
    assert_eq!(diff.removed, [image_id(&sub.join("b.jpg"))]);
    assert_eq!(column(&index, "SELECT filename FROM images"), ["a.jpg"]);
}

// TC-INT-IO-006
#[test]
fn an_unreachable_folder_removes_nothing() {
    let (index, photos) = setup("offline");
    touch(&photos, "a.jpg");
    scan_folder(&index, &photos, false).unwrap();
    fs::rename(&photos, photos.with_file_name("gone")).unwrap();

    let error = scan_folder(&index, &photos, false).unwrap_err();

    assert!(!error.to_string().contains("photos"));
    assert_eq!(column(&index, "SELECT filename FROM images"), ["a.jpg"]);
}
