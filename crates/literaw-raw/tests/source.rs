//! Unit and integration tests for `RawSource` and magic byte sniffing (SPEC-P01 T-P01-02).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use literaw_raw::{
    DecodeLimits, FileKind, RawError, RawSource, ReadStrategy, fast_hash,
    normalize_windows_long_path, sniff,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn make_raf_bytes() -> Vec<u8> {
    let mut buf = b"FUJIFILMCCD-RAW 0201".to_vec();
    buf.resize(128, 0xAA);
    buf
}

fn make_cr3_bytes(major_brand: [u8; 4], compat_brands: &[[u8; 4]]) -> Vec<u8> {
    let box_size = u32::try_from(16 + compat_brands.len() * 4).unwrap();
    let mut buf = Vec::with_capacity(box_size as usize + 32);
    buf.extend_from_slice(&box_size.to_be_bytes());
    buf.extend_from_slice(b"ftyp");
    buf.extend_from_slice(&major_brand);
    buf.extend_from_slice(&0u32.to_be_bytes()); // minor version
    for b in compat_brands {
        buf.extend_from_slice(b);
    }
    buf.resize(64, 0);
    buf
}

fn make_jpeg_bytes() -> Vec<u8> {
    let mut buf = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10];
    buf.extend_from_slice(b"Exif\0\0fake jpeg payload");
    buf.extend_from_slice(&[0xFF, 0xD9]);
    buf
}

fn make_png_bytes() -> Vec<u8> {
    let mut buf = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    buf.resize(64, 0);
    buf
}

fn make_webp_bytes() -> Vec<u8> {
    let mut buf = b"RIFF\x24\x00\x00\x00WEBPVP8 ".to_vec();
    buf.resize(64, 0);
    buf
}

// TC-UNIT-IO-003
#[test]
fn tc_unit_io_003_audit_open_options_read_only() {
    let src_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/source.rs");
    let source = fs::read_to_string(&src_path).expect("read src/source.rs");

    // Strip line comments and test module before auditing production code.
    let prod_code = source.split("#[cfg(test)]").next().unwrap_or(&source);
    let code_no_comments: String = prod_code
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        code_no_comments.contains("OpenOptions::new()") && code_no_comments.contains(".read(true)"),
        "RawSource must open files explicitly via OpenOptions::new().read(true)"
    );

    for forbidden in [
        ".write(true)",
        ".append(true)",
        ".truncate(true)",
        ".create(true)",
        ".create_new(true)",
    ] {
        assert!(
            !code_no_comments.contains(forbidden),
            "forbidden write mode `{forbidden}` found in crates/literaw-raw/src/source.rs"
        );
    }
}

// TC-UNIT-IO-003
#[test]
fn tc_unit_io_003_open_does_not_modify_file_or_mtime() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.raf");
    let data = make_raf_bytes();
    fs::write(&path, &data).unwrap();

    // Make file read-only on Unix/Windows to confirm read-only access works.
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();

    let mtime_before = fs::metadata(&path).unwrap().modified().unwrap();
    let hash_before = fast_hash(&data);
    let cancel = CancellationToken::new();

    for strategy in [ReadStrategy::ForceMmap, ReadStrategy::ForceBuffered] {
        let src = RawSource::open_with_strategy(&path, &DecodeLimits::default(), &cancel, strategy)
            .expect("read-only open should succeed");
        assert_eq!(src.as_bytes(), data.as_slice());
        assert_eq!(src.info().fast_hash, hash_before);
    }

    let mtime_after = fs::metadata(&path).unwrap().modified().unwrap();
    let bytes_after = fs::read(&path).unwrap();
    assert_eq!(mtime_before, mtime_after);
    assert_eq!(data, bytes_after);
}

// TC-UNIT-RAW-014
#[test]
fn tc_unit_raw_014_sniff_magic_table() {
    let cases: Vec<(&str, Vec<u8>, FileKind)> = vec![
        ("fuji_raf", make_raf_bytes(), FileKind::Raf),
        (
            "canon_cr3_major",
            make_cr3_bytes(*b"crx ", &[*b"crx ", *b"isom"]),
            FileKind::Cr3,
        ),
        (
            "canon_cr3_compat",
            make_cr3_bytes(*b"isom", &[*b"iso2", *b"crx "]),
            FileKind::Cr3,
        ),
        (
            "olympus_iiro",
            b"IIRO\x08\x00\x00\x00".to_vec(),
            FileKind::Orf,
        ),
        (
            "olympus_iirs",
            b"IIRS\x08\x00\x00\x00".to_vec(),
            FileKind::Orf,
        ),
        (
            "olympus_mmor",
            b"MMOR\x00\x00\x00\x08".to_vec(),
            FileKind::Orf,
        ),
        (
            "panasonic_rw2",
            b"IIU\x00\x18\x00\x00\x00".to_vec(),
            FileKind::Rw2,
        ),
        (
            "tiff_le_raw",
            vec![b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00],
            FileKind::TiffBasedRaw,
        ),
        (
            "tiff_be_raw",
            vec![b'M', b'M', 0x00, 0x2A, 0x00, 0x00, 0x00, 0x08],
            FileKind::TiffBasedRaw,
        ),
        (
            "bigtiff_le_raw",
            vec![b'I', b'I', 0x2B, 0x00, 0x08, 0x00, 0x00, 0x00],
            FileKind::TiffBasedRaw,
        ),
        ("jpeg", make_jpeg_bytes(), FileKind::Jpeg),
        ("png", make_png_bytes(), FileKind::Png),
        (
            "heif_heic",
            make_cr3_bytes(*b"heic", &[*b"mif1", *b"heic"]),
            FileKind::Heif,
        ),
        (
            "heif_avif",
            make_cr3_bytes(*b"avif", &[*b"mif1", *b"avif"]),
            FileKind::Heif,
        ),
        ("webp", make_webp_bytes(), FileKind::Webp),
        ("empty", vec![], FileKind::Unknown),
        ("short_2_bytes", vec![0xFF, 0xD8], FileKind::Unknown),
        (
            "random_garbage",
            vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02],
            FileKind::Unknown,
        ),
    ];

    for (name, bytes, expected) in cases {
        assert_eq!(sniff(&bytes), expected, "magic sniff mismatch for {name}");
    }
}

// TC-UNIT-RAW-014
#[test]
fn tc_unit_raw_014_renamed_non_raw_returns_not_raw() {
    let dir = tempdir().unwrap();
    let cancel = CancellationToken::new();

    let non_raw_cases = [
        ("renamed.ARW", make_jpeg_bytes(), FileKind::Jpeg),
        ("renamed.RAF", make_png_bytes(), FileKind::Png),
        (
            "renamed.CR3",
            make_cr3_bytes(*b"heic", &[*b"mif1"]),
            FileKind::Heif,
        ),
        ("renamed.NEF", make_webp_bytes(), FileKind::Webp),
    ];

    for (filename, payload, expected_kind) in non_raw_cases {
        // Test from_bytes
        let mem_err = RawSource::from_bytes(Arc::from(payload.as_slice()), "ARW")
            .err()
            .expect("from_bytes must reject non-RAW");
        assert!(
            matches!(mem_err, RawError::NotRaw { detected } if detected == expected_kind),
            "from_bytes for {filename}: expected NotRaw({expected_kind:?}), got {mem_err:?}"
        );

        // Test open from disk
        let path = dir.path().join(filename);
        fs::write(&path, &payload).unwrap();
        let disk_err = RawSource::open(&path, &DecodeLimits::default(), &cancel)
            .err()
            .expect("open must reject non-RAW");
        assert!(
            matches!(disk_err, RawError::NotRaw { detected } if detected == expected_kind),
            "open for {filename}: expected NotRaw({expected_kind:?}), got {disk_err:?}"
        );
    }
}

#[test]
fn open_unicode_vietnamese_path_and_no_pii_in_source_info() {
    let dir = tempdir().unwrap();
    let sub = dir.path().join("Ảnh cưới Huế");
    fs::create_dir_all(&sub).unwrap();
    let path = sub.join("Chị Hạnh.RAF");
    let data = make_raf_bytes();
    fs::write(&path, &data).unwrap();

    let cancel = CancellationToken::new();
    let src = RawSource::open(&path, &DecodeLimits::default(), &cancel).unwrap();
    assert_eq!(src.info().detected, FileKind::Raf);
    assert_eq!(src.info().len, data.len() as u64);
    assert_eq!(src.info().ext, "raf");
    assert!(src.info().fast_hash.0.starts_with("b3:"));
    assert_eq!(src.info().fast_hash.0.len(), 3 + 32);
    assert!(src.is_mapped(), "local tempdir should default to Mapped");
}

#[test]
fn long_path_normalization_rules() {
    // Short path stays unchanged
    assert_eq!(
        normalize_windows_long_path(r"D:\Photos\IMG_0001.CR3"),
        r"D:\Photos\IMG_0001.CR3"
    );

    // Already prefixed stays unchanged
    let prefixed = format!(r"\\?\D:\{}\photo.raf", "a".repeat(260));
    assert_eq!(normalize_windows_long_path(&prefixed), prefixed);

    // Long drive path gets \\?\ prefix
    let long_drive = format!(r"D:\Ảnh cưới\{}\Chị Hạnh.RAF", "x".repeat(250));
    let norm_drive = normalize_windows_long_path(&long_drive);
    assert!(norm_drive.starts_with(r"\\?\D:\"));

    // Long UNC path gets \\?\UNC\ prefix
    let long_unc = format!(r"\\nas-studio\share\{}\Chị Hạnh.RAF", "y".repeat(250));
    let norm_unc = normalize_windows_long_path(&long_unc);
    assert!(norm_unc.starts_with(r"\\?\UNC\nas-studio\share\"));
}

#[test]
fn empty_limit_not_found_and_cancelled_errors() {
    let dir = tempdir().unwrap();
    let cancel = CancellationToken::new();

    // NotFound
    let missing = dir.path().join("missing.arw");
    assert!(matches!(
        RawSource::open(&missing, &DecodeLimits::default(), &cancel),
        Err(RawError::NotFound)
    ));

    // Empty file -> Corrupt { reason: "empty", partial: false }
    let empty_path = dir.path().join("empty.raf");
    fs::write(&empty_path, b"").unwrap();
    assert!(matches!(
        RawSource::open(&empty_path, &DecodeLimits::default(), &cancel),
        Err(RawError::Corrupt {
            reason: "empty",
            partial: false
        })
    ));
    assert!(matches!(
        RawSource::from_bytes(Arc::from(&[][..]), "raf"),
        Err(RawError::Corrupt {
            reason: "empty",
            partial: false
        })
    ));

    // Exceeds max_file_bytes -> Limit { kind: "file" }
    let raf_path = dir.path().join("big.raf");
    fs::write(&raf_path, make_raf_bytes()).unwrap();
    let tiny_limits = DecodeLimits {
        max_file_bytes: 32,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        RawSource::open(&raf_path, &tiny_limits, &cancel),
        Err(RawError::Limit { kind: "file" })
    ));

    // Cancelled before open
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert!(matches!(
        RawSource::open(&raf_path, &DecodeLimits::default(), &cancelled),
        Err(RawError::Cancelled)
    ));
}

#[test]
fn mapped_buffered_and_memory_produce_identical_bytes_and_hash() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.raf");
    let data = make_raf_bytes();
    fs::write(&path, &data).unwrap();

    let cancel = CancellationToken::new();
    let mapped = RawSource::open_with_strategy(
        &path,
        &DecodeLimits::default(),
        &cancel,
        ReadStrategy::ForceMmap,
    )
    .unwrap();
    let buffered = RawSource::open_with_strategy(
        &path,
        &DecodeLimits::default(),
        &cancel,
        ReadStrategy::ForceBuffered,
    )
    .unwrap();
    let memory = RawSource::from_bytes(Arc::from(data.as_slice()), "RAF").unwrap();

    assert!(mapped.is_mapped());
    assert!(buffered.is_buffered());
    assert!(!memory.is_mapped() && !memory.is_buffered());

    assert_eq!(mapped.as_bytes(), buffered.as_bytes());
    assert_eq!(mapped.as_bytes(), memory.as_bytes());
    assert_eq!(mapped.info().fast_hash, buffered.info().fast_hash);
    assert_eq!(mapped.info().fast_hash, memory.info().fast_hash);
    assert_eq!(memory.info().ext, "raf");
}
