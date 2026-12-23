//! TC-INT-EXP-003 (JPEG part): AC-P12-05, AC-P12-07.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::fs;
use std::path::{Path, PathBuf};

use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::{Encoder, ExportError, RowInfo, RowSink};
use literaw_io::export::metadata::EncodedMetadata;
use literaw_io::export::{ExportSettings, Subsampling, parse};
use turbojpeg::Subsamp;

const W: u32 = 67;
const H: u32 = 45;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("literaw-jpeg-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn settings(quality: u8, subsampling: &str, progressive: bool, embed_icc: bool) -> ExportSettings {
    let json = serde_json::json!({
        "format": { "kind": "jpeg", "quality": quality, "subsampling": subsampling,
                    "progressive": progressive },
        "colorSpace": "srgb",
        "embedIcc": embed_icc,
        "resize": { "dpi": 240 },
        "destination": { "kind": "sameAsSource" },
    });
    parse(&json, false).unwrap()
}

fn info() -> RowInfo {
    RowInfo {
        width: W,
        height: H,
        channels: 3,
        bits: 8,
    }
}

/// Smooth gradient, so the decoded pixels stay close to the input.
fn pixels() -> Vec<u8> {
    (0..H)
        .flat_map(|y| (0..W).flat_map(move |x| [(x * 3) as u8, (y * 5) as u8, 128]))
        .collect()
}

fn encode(dir: &Path, s: &ExportSettings, icc: &[u8], meta: &EncodedMetadata) -> Vec<u8> {
    let mut enc = JpegEncoder::new_temp(dir, "a.jpg", s, icc, meta).unwrap();
    enc.begin(info()).unwrap();
    let px = pixels();
    let stride = W as usize * 3;
    // Uneven bands: 16 rows, 16 rows, 13 rows.
    for (i, band) in px.chunks(stride * 16).enumerate() {
        let rows = (band.len() / stride) as u32;
        enc.push_band(i as u32 * 16, rows, band).unwrap();
    }
    enc.finish().unwrap();
    fs::read(enc.commit(true).unwrap()).unwrap()
}

/// Marker segments before the first scan: (marker, payload).
fn segments(jpeg: &[u8]) -> Vec<(u8, &[u8])> {
    assert_eq!(&jpeg[..2], [0xFF, 0xD8]);
    let (mut at, mut out) = (2, Vec::new());
    while jpeg[at + 1] != 0xDA {
        assert_eq!(jpeg[at], 0xFF);
        let len = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        out.push((jpeg[at + 1], &jpeg[at + 4..at + 2 + len]));
        at += 2 + len;
    }
    out
}

fn icc_of(jpeg: &[u8]) -> Vec<u8> {
    let chunks: Vec<&[u8]> = segments(jpeg)
        .into_iter()
        .filter(|(m, p)| *m == 0xE2 && p.starts_with(b"ICC_PROFILE\0"))
        .map(|(_, p)| p)
        .collect();
    let mut out = Vec::new();
    for (i, c) in chunks.iter().enumerate() {
        assert_eq!(usize::from(c[12]), i + 1);
        assert_eq!(usize::from(c[13]), chunks.len());
        assert!(c.len() - 14 <= 65_519);
        out.extend_from_slice(&c[14..]);
    }
    out
}

// TC-INT-EXP-003
#[test]
fn quality_subsampling_progressive_matrix() {
    let dir = TempDir::new("matrix");
    let px = pixels();
    for q in [60, 85, 92, 100] {
        for sub in ["auto", "s444", "s422", "s420"] {
            for progressive in [false, true] {
                let s = settings(q, sub, progressive, false);
                let jpeg = encode(&dir.0, &s, &[], &EncodedMetadata::default());
                let header = turbojpeg::read_header(&jpeg).unwrap();
                let expected = match sub {
                    "s444" => Subsamp::None,
                    "s422" => Subsamp::Sub2x1,
                    "s420" => Subsamp::Sub2x2,
                    _ if q >= 90 => Subsamp::None,
                    _ => Subsamp::Sub2x2,
                };
                assert_eq!(header.subsamp, expected, "q{q} {sub}");
                assert_eq!(header.is_progressive, progressive);
                assert_eq!((header.width, header.height), (W as usize, H as usize));
                let out = turbojpeg::decompress(&jpeg, turbojpeg::PixelFormat::RGB).unwrap();
                let err: u64 = out
                    .pixels
                    .iter()
                    .zip(&px)
                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                    .sum();
                assert!(err / (px.len() as u64) < 6, "q{q} {sub}");
            }
        }
    }
    assert_eq!(Subsampling::default(), Subsampling::Auto);
}

// TC-INT-EXP-003
#[test]
fn project_icc_profiles_round_trip() {
    let dir = TempDir::new("icc");
    for kind in [
        TargetKind::Srgb,
        TargetKind::DisplayP3,
        TargetKind::AdobeRgbCompatible,
        TargetKind::Rec2020,
    ] {
        let icc = icc_bytes_for(kind).unwrap();
        let s = settings(92, "auto", false, true);
        let jpeg = encode(&dir.0, &s, &icc, &EncodedMetadata::default());
        assert_eq!(icc_of(&jpeg), icc);
    }
}

// TC-INT-EXP-003
#[test]
fn large_icc_is_split_and_embed_icc_false_omits_it() {
    let dir = TempDir::new("icc-large");
    let icc: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
    let none = EncodedMetadata::default();
    let jpeg = encode(&dir.0, &settings(92, "auto", false, true), &icc, &none);
    assert_eq!(icc_of(&jpeg), icc);
    assert_eq!(segments(&jpeg).iter().filter(|s| s.0 == 0xE2).count(), 3);
    turbojpeg::decompress(&jpeg, turbojpeg::PixelFormat::RGB).unwrap();

    let jpeg = encode(&dir.0, &settings(92, "auto", false, false), &icc, &none);
    assert!(icc_of(&jpeg).is_empty());
}

// TC-INT-EXP-003
#[test]
fn app_segments_order_and_dpi() {
    let dir = TempDir::new("app");
    let meta = EncodedMetadata {
        exif: Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()),
        xmp: Some(b"<x:xmpmeta/>".to_vec()),
    };
    let jpeg = encode(&dir.0, &settings(92, "auto", false, true), b"icc", &meta);
    let segs = segments(&jpeg);
    let head: Vec<u8> = segs.iter().take(4).map(|s| s.0).collect();
    assert_eq!(head, [0xE0, 0xE1, 0xE1, 0xE2]);
    // JFIF: unit 1 = dots per inch, then X and Y density.
    assert_eq!(segs[0].1[7..12], [1, 0, 240, 0, 240]);
    assert_eq!(segs[1].1[..6], *b"Exif\0\0");
    assert_eq!(&segs[1].1[6..], meta.exif.as_deref().unwrap());
    assert_eq!(segs[2].1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>");
}

// TC-INT-EXP-003
#[test]
fn bad_input_and_abort_leave_nothing_behind() {
    let dir = TempDir::new("bad");
    let s = settings(92, "auto", false, false);
    let none = EncodedMetadata::default();
    let new = || JpegEncoder::new_temp(&dir.0, "b.jpg", &s, &[], &none).unwrap();
    let row = vec![0; W as usize * 3];

    let mut enc = new();
    assert!(enc.begin(RowInfo { bits: 16, ..info() }).is_err());
    assert!(
        enc.begin(RowInfo {
            width: 70_000,
            ..info()
        })
        .is_err()
    );
    enc.begin(info()).unwrap();
    assert!(enc.push_band(1, 1, &row).is_err(), "gap");
    assert!(enc.push_band(0, 2, &row).is_err(), "short buffer");
    enc.push_band(0, 1, &row).unwrap();
    assert!(enc.finish().is_err(), "missing rows");
    assert!(matches!(enc.commit(true), Err(ExportError::Encode(_))));

    // Restart drops the rows already received.
    let mut enc = new();
    enc.begin(info()).unwrap();
    enc.push_band(0, 1, &row).unwrap();
    enc.restart().unwrap();
    enc.push_band(0, 1, &row).unwrap();
    enc.abort();
    drop(enc);

    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

// TC-INT-EXP-003
#[test]
fn commit_does_not_replace_without_permission() {
    let dir = TempDir::new("replace");
    fs::write(dir.0.join("c.jpg"), b"old").unwrap();
    let s = settings(92, "auto", false, false);
    let mut enc =
        JpegEncoder::new_temp(&dir.0, "c.jpg", &s, &[], &EncodedMetadata::default()).unwrap();
    enc.begin(info()).unwrap();
    enc.push_band(0, H, &pixels()).unwrap();
    enc.finish().unwrap();
    assert!(enc.commit(false).is_err());
    assert_eq!(fs::read(dir.0.join("c.jpg")).unwrap(), b"old");
}
