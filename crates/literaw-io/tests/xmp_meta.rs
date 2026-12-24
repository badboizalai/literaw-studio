//! Lightroom XMP rating/label, read-only (SPEC-U02 T-U02-11, REQ-U02-14).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use literaw_io::library::{XmpMeta, read_xmp_meta};
use literaw_io::sidecar::ColorLabel;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/xmp");

/// A fresh, empty directory per test.
fn dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("xmp_meta")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(FIXTURES).join(name)).unwrap()
}

/// Writes `IMG_1.ARW` (raw bytes) and, if given, its `IMG_1.xmp` sidecar.
fn image_with(name: &str, image: &[u8], sidecar: Option<&[u8]>) -> PathBuf {
    let root = dir(name);
    let img = root.join("IMG_1.ARW");
    fs::write(&img, image).unwrap();
    if let Some(xmp) = sidecar {
        fs::write(root.join("IMG_1.xmp"), xmp).unwrap();
    }
    img
}

fn meta(rating: Option<i8>, label: Option<ColorLabel>) -> XmpMeta {
    XmpMeta { rating, label }
}

// TC-INT-IO-015: sidecar attributes (`xmp:Rating="4" xmp:Label="Red"`).
#[test]
fn tc_int_io_015_sidecar_attributes() {
    let img = image_with("attr", b"RAW", Some(&fixture("sidecar_attr.xmp")));
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(Some(4), Some(ColorLabel::Red)));
}

// TC-INT-IO-015: sidecar as child elements (`<xmp:Rating>5</xmp:Rating>`).
#[test]
fn tc_int_io_015_sidecar_elements() {
    let img = image_with("element", b"RAW", Some(&fixture("sidecar_element.xmp")));
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(Some(5), Some(ColorLabel::Green)));
}

// TC-INT-IO-015: no sidecar, so the XMP packet embedded in the image is used.
#[test]
fn tc_int_io_015_embedded_packet_without_sidecar() {
    let img = image_with("embedded", &fixture("embedded.jpg"), None);
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(Some(3), Some(ColorLabel::Blue)));
}

// TC-INT-IO-015: the sidecar wins over the embedded packet.
#[test]
fn tc_int_io_015_sidecar_wins_over_embedded() {
    let img = image_with(
        "precedence",
        &fixture("embedded.jpg"),
        Some(&fixture("sidecar_attr.xmp")),
    );
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(Some(4), Some(ColorLabel::Red)));
}

// TC-INT-IO-015: out-of-range rating and unknown label are dropped, not guessed.
#[test]
fn tc_int_io_015_invalid_values_ignored() {
    let img = image_with("invalid", b"RAW", Some(&fixture("sidecar_invalid.xmp")));
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(None, None));
}

// TC-INT-IO-015: a DOCTYPE (DTD/entities) makes the whole XMP ignored, nothing loaded.
#[test]
fn tc_int_io_015_doctype_ignored() {
    let img = image_with("doctype", b"RAW", Some(&fixture("sidecar_doctype.xmp")));
    let got = read_xmp_meta(&img).unwrap();
    assert_eq!(got, meta(None, None));
}

// TC-INT-IO-015: reading never writes `.xmp` (AC-U02-11: no file hash changes).
#[test]
fn tc_int_io_015_does_not_write_sidecar() {
    let xmp = fixture("sidecar_attr.xmp");
    let img = image_with("readonly", b"RAW", Some(&xmp));
    let before = fs::read(img.with_extension("xmp")).unwrap();
    let _ = read_xmp_meta(&img).unwrap();
    assert_eq!(fs::read(img.with_extension("xmp")).unwrap(), before);
    assert_eq!(before, xmp);
}
