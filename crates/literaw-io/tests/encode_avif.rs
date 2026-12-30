//! TC-INT-EXP-004: AVIF 8/10-bit sRGB encoder and feature gate (REQ-P12-07, AC-P12-06).
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use literaw_io::export::{parse, validate};
use serde_json::json;

// TC-INT-EXP-004: feature flag controls whether AVIF is accepted; non-sRGB is always rejected.
#[test]
fn feature_flag_and_color_space_gate() {
    let avif_with = |cs: &str| {
        json!({
            "format": { "kind": "avif", "quality": 80, "bits": "8" },
            "colorSpace": cs,
            "destination": { "kind": "sameAsSource" },
        })
    };

    // Flag off: AVIF is rejected even for sRGB.
    let err = parse(&avif_with("srgb"), false).unwrap_err();
    assert_eq!(err.len(), 1);
    assert_eq!(err[0].path, "/format/kind");
    assert_eq!(err[0].reason, "avif_disabled");

    // Flag on: sRGB passes, all other colour spaces are rejected (CHG-0025).
    let ok = parse(&avif_with("srgb"), true).unwrap();
    assert!(validate(&ok, true).is_ok());

    for cs in ["displayP3", "adobeRgb", "rec2020"] {
        let err = parse(&avif_with(cs), true).unwrap_err();
        assert_eq!(err.len(), 1, "colorSpace={cs}");
        assert_eq!(err[0].path, "/colorSpace");
        assert_eq!(err[0].reason, "avif_color_space");
    }
}

#[cfg(feature = "export-avif")]
mod enabled {
    use std::fs;
    use std::io::Cursor;
    use std::path::{Path, PathBuf};

    use literaw_color::icc::{TargetKind, icc_bytes_for};
    use literaw_io::export::encode::avif::AvifEncoder;
    use literaw_io::export::encode::{Encoder, ExportError, RowInfo, RowSink};
    use literaw_io::export::metadata::{EncodedMetadata, MetadataWriter, SourceMeta};
    use literaw_io::export::{ColorSpace, ExportSettings, MetadataPolicy, parse};
    use serde_json::json;

    const W: u32 = 67;
    const H: u32 = 45;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("literaw-avif-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn settings(quality: u8, bits: &str, color_space: &str, embed_icc: bool) -> ExportSettings {
        let json = json!({
            "format": { "kind": "avif", "quality": quality, "bits": bits },
            "colorSpace": color_space,
            "embedIcc": embed_icc,
            "destination": { "kind": "sameAsSource" },
        });
        serde_json::from_value(json).unwrap()
    }

    fn pixels_8bit() -> Vec<u8> {
        (0..H)
            .flat_map(|y| (0..W).flat_map(move |x| [(x * 3) as u8, (y * 5) as u8, 128]))
            .collect()
    }

    fn pixels_16bit() -> Vec<u8> {
        (0..H)
            .flat_map(|y| {
                (0..W).flat_map(move |x| {
                    let r = ((x * 970) % 65_536) as u16;
                    let g = ((y * 1450) % 65_536) as u16;
                    let b = 32_768_u16;
                    [r, g, b].into_iter().flat_map(u16::to_le_bytes)
                })
            })
            .collect()
    }

    fn encode(
        dir: &Path,
        name: &str,
        s: &ExportSettings,
        bits: u8,
        px: &[u8],
        icc: &[u8],
        meta: &EncodedMetadata,
    ) -> Vec<u8> {
        let mut enc = AvifEncoder::new_temp(dir, name, s, icc, meta).unwrap();
        enc.begin(RowInfo {
            width: W,
            height: H,
            channels: 3,
            bits,
        })
        .unwrap();
        let stride = W as usize * 3 * usize::from(bits / 8);
        for (i, band) in px.chunks(stride * 16).enumerate() {
            let rows = (band.len() / stride) as u32;
            enc.push_band(i as u32 * 16, rows, band).unwrap();
        }
        enc.finish().unwrap();
        fs::read(enc.commit(true).unwrap()).unwrap()
    }

    /// Walks top-level and nested ISOBMFF boxes to collect matching 4CC payloads.
    fn find_boxes<'a>(data: &'a [u8], fourcc: [u8; 4], out: &mut Vec<&'a [u8]>) {
        let mut at = 0;
        while at + 8 <= data.len() {
            let size =
                u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
            let end = if size == 0 { data.len() } else { at + size };
            if size < 8 || end > data.len() {
                break;
            }
            let kind = &data[at + 4..at + 8];
            let payload = &data[at + 8..end];
            if kind == fourcc {
                out.push(payload);
            }
            // Container boxes that hold child boxes inside an AVIF file.
            match kind {
                b"meta" if payload.len() > 4 => find_boxes(&payload[4..], fourcc, out),
                b"iprp" | b"ipco" => find_boxes(payload, fourcc, out),
                _ => {}
            }
            at = end;
        }
    }

    // TC-INT-EXP-004: 8-bit and 10-bit sRGB AVIF encode valid ISOBMFF with expected av1C depth,
    // dimensions, EXIF, and no `colr` box (CHG-0025).
    #[test]
    fn encode_8bit_and_10bit_srgb() {
        let dir = TempDir::new("depths");
        let icc = icc_bytes_for(TargetKind::Srgb).unwrap();
        let src = SourceMeta::default();
        let s8 = parse(
            &json!({
                "format": { "kind": "avif", "quality": 80, "bits": "8" },
                "colorSpace": "srgb",
                "embedIcc": true,
                "destination": { "kind": "sameAsSource" },
            }),
            true,
        )
        .unwrap();
        let meta = MetadataWriter::build(
            &src,
            W,
            H,
            300,
            ColorSpace::Srgb,
            MetadataPolicy::AllExceptGps,
            "0.1.0",
        );

        let cases = [
            ("out8.avif", &s8, 8_u8, pixels_8bit(), false),
            (
                "out10.avif",
                &settings(80, "10", "srgb", true),
                16_u8,
                pixels_16bit(),
                true,
            ),
        ];

        for (name, s, in_bits, px, high_bitdepth) in cases {
            let bytes = encode(&dir.0, name, s, in_bits, &px, &icc, &meta);

            // `ftyp` box: major brand `avif`, compatible brand `mif1`.
            let mut ftyp = Vec::new();
            find_boxes(&bytes, *b"ftyp", &mut ftyp);
            assert_eq!(ftyp.len(), 1, "{name}: missing ftyp");
            assert_eq!(&ftyp[0][..4], b"avif");
            assert!(ftyp[0][8..].chunks_exact(4).any(|b| b == b"mif1"));

            // `ispe` box: full box (4 bytes version/flags) + width (u32 BE) + height (u32 BE).
            let mut ispe = Vec::new();
            find_boxes(&bytes, *b"ispe", &mut ispe);
            assert!(!ispe.is_empty(), "{name}: missing ispe");
            let w = u32::from_be_bytes(ispe[0][4..8].try_into().unwrap());
            let h = u32::from_be_bytes(ispe[0][8..12].try_into().unwrap());
            assert_eq!((w, h), (W, H), "{name}: wrong ispe dimensions");

            // `av1C` box: byte 0 = marker/version (0x81), byte 1 = profile/level,
            // byte 2 bit 6 = high_bitdepth, bit 5 = twelve_bit.
            let mut av1c = Vec::new();
            find_boxes(&bytes, *b"av1C", &mut av1c);
            assert_eq!(av1c.len(), 1, "{name}: missing av1C");
            assert_eq!(av1c[0][0], 0x81);
            let is_high = (av1c[0][2] & 0x40) != 0;
            let is_twelve = (av1c[0][2] & 0x20) != 0;
            assert_eq!(is_high, high_bitdepth, "{name}: unexpected av1C bit depth");
            assert!(!is_twelve, "{name}: must not be 12-bit");

            // CHG-0025: ravif produces no `colr` box (sRGB implicit, no ICC).
            let mut colr = Vec::new();
            find_boxes(&bytes, *b"colr", &mut colr);
            assert!(
                colr.is_empty(),
                "{name}: expected no colr box, got {colr:?}"
            );

            // Non-empty `mdat`.
            let mut mdat = Vec::new();
            find_boxes(&bytes, *b"mdat", &mut mdat);
            assert_eq!(mdat.len(), 1, "{name}: missing mdat");
            assert!(!mdat[0].is_empty(), "{name}: empty mdat");

            // EXIF embedded in AVIF is readable back with kamadak-exif.
            let parsed_exif = exif::Reader::new()
                .read_from_container(&mut Cursor::new(&bytes))
                .expect("EXIF in AVIF should be readable");
            let software = parsed_exif
                .get_field(exif::Tag::Software, exif::In::PRIMARY)
                .map(|f| f.display_value().to_string());
            assert!(
                software
                    .as_deref()
                    .is_some_and(|s| s.contains("LiteRAW Studio 0.1.0")),
                "{name}: expected Software in EXIF, got {software:?}"
            );
        }
    }

    // TC-INT-EXP-004: same input + settings produces byte-identical output (REQ-P12-22).
    #[test]
    fn deterministic_output() {
        let dir = TempDir::new("det");
        let meta = EncodedMetadata::default();
        let s8 = settings(75, "8", "srgb", false);
        let px8 = pixels_8bit();
        let a8 = encode(&dir.0, "a8.avif", &s8, 8, &px8, &[], &meta);
        let b8 = encode(&dir.0, "b8.avif", &s8, 8, &px8, &[], &meta);
        assert_eq!(a8, b8);

        let s10 = settings(75, "10", "srgb", false);
        let px16 = pixels_16bit();
        let a10 = encode(&dir.0, "a10.avif", &s10, 16, &px16, &[], &meta);
        let b10 = encode(&dir.0, "b10.avif", &s10, 16, &px16, &[], &meta);
        assert_eq!(a10, b10);
    }

    // TC-INT-EXP-004: rejects wrong format, non-sRGB, bad RowSink calls, and cleans up on abort.
    #[test]
    fn rejects_invalid_settings_and_handles_lifecycle() {
        let dir = TempDir::new("err");
        let meta = EncodedMetadata::default();

        // Wrong format.
        let jpeg: ExportSettings = serde_json::from_value(json!({
            "format": { "kind": "jpeg", "quality": 90 },
            "colorSpace": "srgb",
            "destination": { "kind": "sameAsSource" },
        }))
        .unwrap();
        assert!(matches!(
            AvifEncoder::new_temp(&dir.0, "a.avif", &jpeg, &[], &meta),
            Err(ExportError::Invalid(_))
        ));

        // Non-sRGB colour spaces.
        for cs in ["displayP3", "adobeRgb", "rec2020"] {
            let s = settings(80, "8", cs, false);
            assert!(
                matches!(
                    AvifEncoder::new_temp(&dir.0, "a.avif", &s, &[], &meta),
                    Err(ExportError::Invalid(_))
                ),
                "expected Invalid for colorSpace={cs}"
            );
        }

        // Wrong bit depth for 8-bit / 10-bit settings.
        let s8 = settings(80, "8", "srgb", false);
        let mut enc = AvifEncoder::new_temp(&dir.0, "bad.avif", &s8, &[], &meta).unwrap();
        assert!(
            enc.begin(RowInfo {
                width: W,
                height: H,
                channels: 3,
                bits: 16
            })
            .is_err()
        );
        assert!(
            enc.begin(RowInfo {
                width: 0,
                height: H,
                channels: 3,
                bits: 8
            })
            .is_err()
        );

        // Out-of-order band and restart recovery.
        enc.begin(RowInfo {
            width: W,
            height: H,
            channels: 3,
            bits: 8,
        })
        .unwrap();
        let px8 = pixels_8bit();
        let stride = W as usize * 3;
        assert!(enc.push_band(1, 1, &px8[..stride]).is_err());
        enc.push_band(0, 10, &px8[..stride * 10]).unwrap();
        assert!(enc.finish().is_err());

        // Restart drops partial rows and allows a clean full pass.
        enc.restart().unwrap();
        enc.push_band(0, H, &px8).unwrap();
        enc.finish().unwrap();
        let path = enc.commit(false).unwrap();
        assert!(path.exists());

        // Existing target with allow_replace = false fails without overwriting.
        let mut enc2 = AvifEncoder::new_temp(&dir.0, "bad.avif", &s8, &[], &meta).unwrap();
        enc2.begin(RowInfo {
            width: W,
            height: H,
            channels: 3,
            bits: 8,
        })
        .unwrap();
        enc2.push_band(0, H, &px8).unwrap();
        enc2.finish().unwrap();
        assert!(enc2.commit(false).is_err());

        // Abort removes the temp file.
        let mut enc3 = AvifEncoder::new_temp(&dir.0, "aborted.avif", &s8, &[], &meta).unwrap();
        enc3.begin(RowInfo {
            width: W,
            height: H,
            channels: 3,
            bits: 8,
        })
        .unwrap();
        enc3.abort();
        assert!(!dir.0.join(".aborted.avif.literaw-tmp").exists());
        assert!(!dir.0.join("aborted.avif").exists());
    }
}
