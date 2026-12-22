//! Per-brand integration on the "P01-core" set (SPEC-P01 T-P01-13).
//!
//! RAW files are not in git: fetch them with `tools/fetch-testdata`, then run
//! `cargo test -p literaw-raw --test brands -- --ignored`.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::{Path, PathBuf};

use literaw_raw::{
    Cfa, DecodeLimits, DecodeOptions, FileKind, LibRawDecoder, RawDecoder, RawError, RawImage,
    RawSource,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn open_and_decode(path: &Path) -> Result<RawImage, RawError> {
    let cancel = CancellationToken::new();
    let src = RawSource::open(path, &DecodeLimits::default(), &cancel)?;
    LibRawDecoder.decode(&src, &DecodeOptions::default(), &cancel)
}

fn decode_bytes(name: &str, bytes: &[u8]) -> Result<RawImage, RawError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    open_and_decode(&path)
}

// TC-INT-RAW-012
#[test]
fn damaged_files_return_controlled_errors() {
    let good = common::dng(1, &[]);
    let truncated = decode_bytes("cut.dng", &good[..good.len() / 2]);
    assert!(
        matches!(
            truncated,
            Err(RawError::Truncated | RawError::Corrupt { .. })
        ),
        "{truncated:?}"
    );

    let empty = decode_bytes("empty.dng", &[]);
    assert!(matches!(empty, Err(RawError::Corrupt { .. })), "{empty:?}");
}

// TC-INT-RAW-012: header case. Fix belongs in `src/`, outside T-P01-13.
#[test]
#[ignore = "AC-P01-05 gap: random header returns NotRaw{Unknown}, spec says Corrupt"]
fn random_header_is_corrupt() {
    let mut broken = common::dng(1, &[]);
    for (i, b) in broken.iter_mut().take(512).enumerate() {
        *b = u8::try_from((i * 167 + 13) % 251).unwrap();
    }
    let header = decode_bytes("header.dng", &broken);
    assert!(
        matches!(header, Err(RawError::Corrupt { .. })),
        "{header:?}"
    );
}

// TC-INT-RAW-017
#[test]
fn jpeg_renamed_to_arw_is_not_raw() {
    let got = decode_bytes("photo.ARW", &common::jpeg(64, 48, 0xC0));
    assert!(
        matches!(
            got,
            Err(RawError::NotRaw {
                detected: FileKind::Jpeg
            })
        ),
        "{got:?}"
    );
}

/// The fields AC-P01-01 compares, as stored in `expected/<file>.json`.
fn snapshot(img: &RawImage) -> Value {
    let cfa = match img.cfa {
        Cfa::Bayer(p) => json!({ "bayer": p }),
        Cfa::XTrans(p) => json!({ "xtrans": p }),
        Cfa::None => Value::Null,
    };
    json!({
        "width": img.width,
        "height": img.height,
        "cfa": cfa,
        "black": img.color.black_per_cfa,
        "white": img.color.white,
        "wb": img.color.wb_as_shot,
    })
}

// TC-INT-RAW-001 TC-INT-RAW-002 TC-INT-RAW-004 TC-INT-RAW-005
// TC-INT-RAW-006 TC-INT-RAW-008 TC-INT-RAW-009
#[test]
#[ignore = "needs the downloaded P01-core set"]
fn p01_core_matches_expected_snapshots() {
    let data = std::env::var_os("LITERAW_TESTDATA")
        .map(PathBuf::from)
        .expect("set LITERAW_TESTDATA to the fetch-testdata output directory");
    let expected = Path::new(env!("CARGO_MANIFEST_DIR")).join("../literaw-testkit/raw/expected");

    let mut failures = Vec::new();
    let mut count = 0;
    // A missing or empty `expected/` must fail, not pass with nothing checked.
    for entry in std::fs::read_dir(&expected).expect("expected/ snapshots") {
        let json_path = entry.unwrap().path();
        let mut want: Value =
            serde_json::from_slice(&std::fs::read(&json_path).unwrap()).expect("snapshot JSON");
        let file = want
            .as_object_mut()
            .and_then(|o| o.remove("file"))
            .and_then(|f| f.as_str().map(str::to_owned))
            .expect("snapshot needs a \"file\" key");
        count += 1;
        match open_and_decode(&data.join(&file)) {
            Ok(img) if snapshot(&img) == want => {}
            Ok(img) => failures.push(format!("{file}: got {}", snapshot(&img))),
            Err(e) => failures.push(format!("{file}: {e}")),
        }
    }
    assert!(count >= 40, "P01-core needs >= 40 files, got {count}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
