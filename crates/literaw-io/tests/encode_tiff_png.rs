//! TC-INT-EXP-003 (TIFF/PNG part) and TC-INT-IO-009: AC-P12-05, AC-P12-07, AC-P12-08.
//! TIFF is read back with the `tiff` crate, which the encoder does not use.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use exif::{In, Tag as ExifTag};
use literaw_color::icc::{TargetKind, icc_bytes_for};
use literaw_io::export::encode::jpeg::JpegEncoder;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::encode::tiff::TiffEncoder;
use literaw_io::export::encode::{Encoder, ExportError, RowInfo, RowSink};
use literaw_io::export::metadata::{EncodedMetadata, MetadataWriter, SourceMeta, SourceXmp};
use literaw_io::export::{ColorSpace, ExportSettings, MetadataPolicy, parse};
use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::Tag;

/// Large enough for more than one TIFF strip.
const W: u32 = 301;
const H: u32 = 1203;
const ICC_TAG: u16 = 34675;
const XMP_TAG: u16 = 700;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("literaw-tp-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn settings(format: &serde_json::Value, embed_icc: bool) -> ExportSettings {
    let json = serde_json::json!({
        "format": format,
        "colorSpace": "srgb",
        "embedIcc": embed_icc,
        "resize": { "dpi": 240 },
        "destination": { "kind": "sameAsSource" },
    });
    parse(&json, false).unwrap()
}

fn tiff_settings(bits: u8, compression: &str, embed_icc: bool) -> ExportSettings {
    settings(
        &serde_json::json!({ "kind": "tiff", "bits": bits.to_string(), "compression": compression }),
        embed_icc,
    )
}

fn png_settings(bits: u8, embed_icc: bool) -> ExportSettings {
    settings(
        &serde_json::json!({ "kind": "png", "bits": bits.to_string() }),
        embed_icc,
    )
}

fn info(bits: u8) -> RowInfo {
    RowInfo {
        width: W,
        height: H,
        channels: 3,
        bits,
    }
}

fn samples() -> impl Iterator<Item = u16> {
    (0..W * H * 3).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u16 & 0xF0FF)
}

/// Interleaved RGB as a `RowSink` receives it (16-bit little-endian).
fn pixels(bits: u8) -> Vec<u8> {
    if bits == 8 {
        samples().map(|v| v as u8).collect()
    } else {
        samples().flat_map(u16::to_le_bytes).collect()
    }
}

fn feed(enc: &mut impl RowSink, bits: u8) {
    enc.begin(info(bits)).unwrap();
    let px = pixels(bits);
    let stride = px.len() / H as usize;
    // Bands that do not line up with strips.
    for (i, band) in px.chunks(stride * 97).enumerate() {
        enc.push_band(i as u32 * 97, (band.len() / stride) as u32, band)
            .unwrap();
    }
    enc.finish().unwrap();
}

fn encode<E: Encoder>(
    dir: &Path,
    bits: u8,
    s: &ExportSettings,
    icc: &[u8],
    meta: &EncodedMetadata,
) -> Vec<u8> {
    let mut enc = E::new_temp(dir, "a.img", s, icc, meta).unwrap();
    feed(&mut enc, bits);
    fs::read(enc.commit(true).unwrap()).unwrap()
}

/// Decodes to the `RowSink` byte layout.
fn decode_tiff(file: &[u8]) -> (Vec<u8>, Decoder<Cursor<&[u8]>>) {
    let mut d = Decoder::new(Cursor::new(file)).unwrap();
    assert_eq!(d.dimensions().unwrap(), (W, H));
    let px = match d.read_image().unwrap() {
        DecodingResult::U8(v) => v,
        DecodingResult::U16(v) => v.into_iter().flat_map(u16::to_le_bytes).collect(),
        other => panic!("unexpected {other:?}"),
    };
    (px, d)
}

fn decode_png(file: &[u8]) -> (Vec<u8>, png::Info<'static>) {
    let mut r = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    r.next_frame(&mut buf).unwrap();
    r.finish().unwrap();
    let info = r.info().clone();
    assert_eq!((info.width, info.height), (W, H));
    assert_eq!(info.color_type, png::ColorType::Rgb);
    if info.bit_depth == png::BitDepth::Sixteen {
        for s in buf.chunks_exact_mut(2) {
            s.swap(0, 1);
        }
    }
    (buf, info)
}

// TC-INT-EXP-003
#[test]
fn tiff_bits_by_compression() {
    let dir = TempDir::new("tiff");
    for bits in [8, 16] {
        for (name, code) in [("none", 1), ("lzw", 5), ("deflate", 8)] {
            let s = tiff_settings(bits, name, false);
            let file = encode::<TiffEncoder>(&dir.0, bits, &s, b"icc", &EncodedMetadata::default());
            let (px, mut d) = decode_tiff(&file);
            assert_eq!(px, pixels(bits), "{bits} {name}");
            assert_eq!(d.get_tag_u32(Tag::Compression).unwrap(), code);
            assert_eq!(
                d.get_tag_u32_vec(Tag::BitsPerSample).unwrap(),
                [u32::from(bits); 3]
            );
            assert!(d.strip_count().unwrap() > 1);
            assert!(
                d.find_tag(Tag::from_u16_exhaustive(ICC_TAG))
                    .unwrap()
                    .is_none()
            );
            // The compressor really ran: the test pixels have four zero bits per low byte.
            assert_eq!(file.len() < pixels(bits).len(), code != 1, "{bits} {name}");
        }
    }
}

// TC-INT-EXP-003
#[test]
fn png_bits() {
    let dir = TempDir::new("png");
    for bits in [8, 16] {
        let s = png_settings(bits, false);
        let file = encode::<PngEncoder>(&dir.0, bits, &s, b"icc", &EncodedMetadata::default());
        let (px, info) = decode_png(&file);
        assert_eq!(px, pixels(bits), "{bits}");
        assert_eq!(info.bit_depth as u8, bits);
        assert!(info.icc_profile.is_none());
        assert_eq!(info.pixel_dims.unwrap().xppu, 9449);
    }
}

// TC-INT-IO-009
#[test]
fn project_icc_profiles_are_embedded_byte_for_byte() {
    let dir = TempDir::new("icc");
    let none = EncodedMetadata::default();
    for kind in [
        TargetKind::Srgb,
        TargetKind::DisplayP3,
        TargetKind::AdobeRgbCompatible,
        TargetKind::Rec2020,
    ] {
        let icc = icc_bytes_for(kind).unwrap();
        for bits in [8, 16] {
            let s = tiff_settings(bits, "lzw", true);
            let file = encode::<TiffEncoder>(&dir.0, bits, &s, &icc, &none);
            let (_, mut d) = decode_tiff(&file);
            let tag = Tag::from_u16_exhaustive(ICC_TAG);
            assert_eq!(d.get_tag_u8_vec(tag).unwrap(), icc);

            let file = encode::<PngEncoder>(&dir.0, bits, &png_settings(bits, true), &icc, &none);
            assert_eq!(decode_png(&file).1.icc_profile.unwrap().as_ref(), icc);
        }
    }
}

fn source() -> SourceMeta {
    let bytes = include_bytes!("fixtures/exif/source.tif");
    SourceMeta {
        exif: literaw_io::export::metadata::read_exif(bytes).unwrap(),
        xmp: SourceXmp {
            creator: vec!["Trần Minh".into()],
            ..SourceXmp::default()
        },
    }
}

/// (IFD, tag number, value) of every field except the IFD pointers and the image structure.
fn exif_fields(file: &[u8]) -> Vec<String> {
    const STRUCTURE: [u16; 14] = [
        256, 257, 258, 259, 262, 273, 277, 278, 279, 284, 317, XMP_TAG, ICC_TAG, 34665,
    ];
    let exif = exif::Reader::new()
        .read_from_container(&mut Cursor::new(file))
        .unwrap();
    let mut out: Vec<String> = exif
        .fields()
        .filter(|f| !STRUCTURE.contains(&f.tag.number()) && f.tag != ExifTag::GPSInfoIFDPointer)
        .map(|f| {
            let value = f.display_value();
            format!("{:?} {} {value}", f.tag.context(), f.tag.number())
        })
        .collect();
    out.sort();
    out
}

// TC-INT-IO-009
#[test]
fn exif_and_xmp_follow_the_policy_in_real_files() {
    let dir = TempDir::new("meta");
    let src = source();
    for policy in [
        MetadataPolicy::All,
        MetadataPolicy::AllExceptGps,
        MetadataPolicy::CopyrightOnly,
    ] {
        let meta = MetadataWriter::build(&src, W, H, 240, ColorSpace::Srgb, policy, "1.2.3");
        let jpeg_s = settings(&serde_json::json!({ "kind": "jpeg", "quality": 92 }), false);
        let jpeg = encode::<JpegEncoder>(&dir.0, 8, &jpeg_s, &[], &meta);
        let expected = exif_fields(&jpeg);
        assert!(!expected.is_empty());
        let xmp = meta.xmp.as_deref().unwrap();

        let s = tiff_settings(16, "deflate", false);
        let file = encode::<TiffEncoder>(&dir.0, 16, &s, &[], &meta);
        assert_eq!(exif_fields(&file), expected, "tiff {policy:?}");
        let (px, mut d) = decode_tiff(&file);
        assert_eq!(px, pixels(16));
        let tag = Tag::from_u16_exhaustive(XMP_TAG);
        assert_eq!(d.get_tag_u8_vec(tag).unwrap(), xmp);

        let file = encode::<PngEncoder>(&dir.0, 16, &png_settings(16, false), &[], &meta);
        assert_eq!(exif_fields(&file), expected, "png {policy:?}");
        let info = decode_png(&file).1;
        assert_eq!(info.exif_metadata.as_deref(), meta.exif.as_deref());
        let text = &info.utf8_text[0];
        assert_eq!(text.keyword, "XML:com.adobe.xmp");
        assert_eq!(text.get_text().unwrap().as_bytes(), xmp);
    }

    let meta = MetadataWriter::build(
        &src,
        W,
        H,
        240,
        ColorSpace::Srgb,
        MetadataPolicy::None,
        "1.2.3",
    );
    let file = encode::<PngEncoder>(&dir.0, 8, &png_settings(8, false), &[], &meta);
    let info = decode_png(&file).1;
    assert!(info.exif_metadata.is_none() && info.utf8_text.is_empty());
    // TIFF keeps only the resolution next to the image structure.
    let file = encode::<TiffEncoder>(&dir.0, 8, &tiff_settings(8, "lzw", false), &[], &meta);
    let numbers: Vec<u16> = exif::Reader::new()
        .read_from_container(&mut Cursor::new(&file[..]))
        .unwrap()
        .fields()
        .filter(|f| f.ifd_num == In::PRIMARY && [271, 305, 34665].contains(&f.tag.number()))
        .map(|f| f.tag.number())
        .collect();
    assert!(numbers.is_empty());
}

fn bad_input<E: Encoder>(dir: &Path, s: &ExportSettings) {
    let none = EncodedMetadata::default();
    let new = || E::new_temp(dir, "b.img", s, &[], &none).unwrap();
    let row = vec![0; W as usize * 3];

    let mut enc = new();
    assert!(enc.begin(info(16)).is_err(), "settings say 8-bit");
    assert!(
        enc.begin(RowInfo {
            width: 0,
            ..info(8)
        })
        .is_err()
    );
    assert!(enc.push_band(0, 1, &row).is_err(), "no begin");
    enc.begin(info(8)).unwrap();
    assert!(enc.push_band(1, 1, &row).is_err(), "gap");
    assert!(enc.push_band(0, 2, &row).is_err(), "short buffer");
    enc.push_band(0, 1, &row).unwrap();
    assert!(enc.finish().is_err(), "missing rows");
    assert!(matches!(enc.commit(true), Err(ExportError::Encode(_))));

    let mut enc = new();
    enc.begin(info(8)).unwrap();
    enc.push_band(0, 1, &row).unwrap();
    enc.abort();
    drop(enc);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);

    // Restart drops the rows already received.
    let mut enc = new();
    enc.begin(info(8)).unwrap();
    enc.push_band(0, 1, &row).unwrap();
    enc.restart().unwrap();
    feed(&mut enc, 8);
    fs::write(dir.join("b.img"), b"old").unwrap();
    assert!(enc.commit(false).is_err());
    assert_eq!(fs::read(dir.join("b.img")).unwrap(), b"old");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

// TC-INT-EXP-003
#[test]
fn bad_input_abort_and_restart() {
    bad_input::<TiffEncoder>(&TempDir::new("bad-tiff").0, &tiff_settings(8, "lzw", false));
    bad_input::<PngEncoder>(&TempDir::new("bad-png").0, &png_settings(8, false));
}

// TC-INT-EXP-003
#[test]
fn tiff_over_4_gb_is_refused() {
    let dir = TempDir::new("big");
    let s = tiff_settings(16, "none", false);
    let mut enc =
        TiffEncoder::new_temp(&dir.0, "big.tif", &s, &[], &EncodedMetadata::default()).unwrap();
    let big = RowInfo {
        width: 40_000,
        height: 20_000,
        ..info(16)
    };
    let err = enc.begin(big).unwrap_err();
    assert!(err.to_string().contains("tiff_too_large"), "{err}");
    // 102 MP 16-bit stays below the limit.
    enc.begin(RowInfo {
        width: 11_648,
        height: 8736,
        ..info(16)
    })
    .unwrap();
}

fn write_color_patch<E: Encoder>(
    dir: &Path,
    settings: &ExportSettings,
    icc: &[u8],
    pixels: [u8; 6],
) -> Vec<u8> {
    let mut enc =
        E::new_temp(dir, "patch.img", settings, icc, &EncodedMetadata::default()).unwrap();
    enc.begin(RowInfo {
        width: 1,
        height: 1,
        channels: 3,
        bits: 16,
    })
    .unwrap();
    enc.push_band(0, 1, &pixels).unwrap();
    enc.finish().unwrap();
    fs::read(enc.commit(true).unwrap()).unwrap()
}

// TC-INT-PIPE-018
#[test]
fn prophoto_tiff_and_p3_png_export_with_target_profiles() {
    use literaw_color::cat::bradford_xy;
    use literaw_color::oklab::OklabWork;
    use literaw_color::primaries::{DISPLAY_P3, PROPHOTO, REC2020, SRGB, mat_mul, mat_vec};
    use literaw_color::transfer::Transfer;
    use literaw_core::nodes::output::{BitDepth, OutputTarget, OutputTransform};
    use literaw_core::nodes::rgb_input::{RgbEncoding, RgbSource, rgb_to_working};

    let dir = TempDir::new("rgb-color");
    let tiff = tiff_settings(16, "lzw", true);
    let png = png_settings(16, true);
    // Project-generated matrix/TRC profile with the ProPhoto toe and gamma.
    let prophoto = include_bytes!("fixtures/prophoto-synthetic.icc");
    let p3 = icc_bytes_for(TargetKind::DisplayP3).unwrap();
    let srgb = icc_bytes_for(TargetKind::Srgb).unwrap();
    // The ProPhoto codes encode linear sRGB [0.55, 0.12, -0.01], exercising gamut mapping.
    let tiff_file = write_color_patch::<TiffEncoder>(
        &dir.0,
        &tiff,
        prophoto,
        pack_rgb16([35_357, 23_564, 6_296]),
    );
    let png_file =
        write_color_patch::<PngEncoder>(&dir.0, &png, &p3, pack_rgb16([44_564, 28_180, 23_593]));

    let read_tiff = |file: &[u8]| {
        let mut reader = Decoder::new(Cursor::new(file)).unwrap();
        let icc = reader
            .get_tag_u8_vec(Tag::from_u16_exhaustive(ICC_TAG))
            .unwrap();
        let DecodingResult::U16(px) = reader.read_image().unwrap() else {
            panic!("expected 16-bit TIFF");
        };
        (icc, <[u16; 3]>::try_from(px).unwrap())
    };
    let read_png = |file: &[u8]| {
        let mut reader = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
        let mut px = [0; 6];
        reader.next_frame(&mut px).unwrap();
        let icc = reader.info().icc_profile.as_deref().unwrap().to_vec();
        (
            icc,
            [0, 2, 4].map(|i| u16::from_be_bytes([px[i], px[i + 1]])),
        )
    };
    let normalize = |px: [u16; 3]| px.map(|v| f32::from(v) / 65535.0);
    let ok = OklabWork::new().unwrap();
    let hue = |px, primaries: literaw_color::primaries::Primaries, transfer: Transfer| {
        let linear = normalize(px).map(|v| transfer.decode(f64::from(v)));
        let to_d65 = mat_mul(
            &bradford_xy(primaries.white, REC2020.white).unwrap(),
            &primaries.rgb_to_xyz().unwrap(),
        );
        let to_work = mat_mul(&REC2020.xyz_to_rgb().unwrap(), &to_d65);
        ok.lch_from_work(mat_vec(&to_work, linear))[2].to_degrees()
    };
    for ((icc, samples), source, transfer) in [
        (read_tiff(&tiff_file), PROPHOTO, Transfer::ProPhoto),
        (read_png(&png_file), DISPLAY_P3, Transfer::Srgb),
    ] {
        let decoded = [normalize(samples)];
        let work = rgb_to_working(&decoded, RgbSource::Icc(&icc)).unwrap()[0];
        if source == PROPHOTO {
            let analytic =
                rgb_to_working(&decoded, RgbSource::Standard(RgbEncoding::ProPhoto)).unwrap()[0];
            for (analytic, icc) in analytic.into_iter().zip(work) {
                assert!((analytic - icc).abs() < 0.0002);
            }
        }
        let expected = hue(samples, source, transfer);
        for (kind, target, profile) in [
            (TargetKind::Srgb, SRGB, &srgb),
            (TargetKind::DisplayP3, DISPLAY_P3, &p3),
        ] {
            let output = OutputTransform::new(
                OutputTarget {
                    kind,
                    icc_hash: None,
                    bits: BitDepth::U16,
                    dither: false,
                },
                None,
            )
            .unwrap();
            #[allow(clippy::cast_sign_loss)]
            let encoded = output.quantize(output.encode(work), 0, 0).map(|v| v as u16);
            let bytes = pack_rgb16(encoded);
            let (embedded, exported) = if kind == TargetKind::Srgb {
                read_tiff(&write_color_patch::<TiffEncoder>(
                    &dir.0, &tiff, profile, bytes,
                ))
            } else {
                read_png(&write_color_patch::<PngEncoder>(
                    &dir.0, &png, profile, bytes,
                ))
            };
            assert_eq!(&embedded, profile);
            let shift = ((hue(exported, target, Transfer::Srgb) - expected + 180.0)
                .rem_euclid(360.0)
                - 180.0)
                .abs();
            assert!(shift <= 1.0, "{kind:?}: skin hue shift {shift}°");
            eprintln!("{kind:?}: embedded ICC matches; skin hue shift {shift:.6}°");
        }
    }
}

fn pack_rgb16([r, g, b]: [u16; 3]) -> [u8; 6] {
    let [r0, r1] = r.to_le_bytes();
    let [g0, g1] = g.to_le_bytes();
    let [b0, b1] = b.to_le_bytes();
    [r0, r1, g0, g1, b0, b1]
}
