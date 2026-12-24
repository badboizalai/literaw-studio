//! `metadata()`: LibRaw + EXIF + IPTC merge, capture time, GPS, serial gating (SPEC-P01 T-P01-10).

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{Entry, dng_tagged};
use literaw_raw::meta::{ImageMeta, metadata};
use literaw_raw::{DecodeLimits, RawError, RawSource};

const SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-P01-raw-decode-metadata/contracts/raw-meta.schema.json"
);

fn ascii(tag: u16, s: &str) -> Entry {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    (tag, 2, u32::try_from(v.len()).unwrap(), v)
}

fn short(tag: u16, v: u16) -> Entry {
    (tag, 3, 1, v.to_le_bytes().to_vec())
}

fn rationals(tag: u16, ty: u16, v: &[(i32, i32)]) -> Entry {
    let bytes = v
        .iter()
        .flat_map(|&(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat())
        .collect();
    (tag, ty, u32::try_from(v.len()).unwrap(), bytes)
}

/// Appends a sub-IFD at the end of `file` and points the IFD0 tag `pointer` at it.
fn sub_ifd(file: &mut Vec<u8>, pointer: u16, mut entries: Vec<Entry>) {
    entries.sort_by_key(|e| e.0);
    let start = u32::try_from(file.len()).unwrap();
    let mut extra = Vec::new();
    let extra_off = file.len() + 2 + entries.len() * 12 + 4;
    file.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
    for (tag, ty, count, mut val) in entries {
        if val.len() > 4 {
            let off = u32::try_from(extra_off + extra.len()).unwrap();
            extra.extend_from_slice(&val);
            val = off.to_le_bytes().to_vec();
        }
        val.resize(4, 0);
        file.extend_from_slice(&tag.to_le_bytes());
        file.extend_from_slice(&ty.to_le_bytes());
        file.extend_from_slice(&count.to_le_bytes());
        file.extend_from_slice(&val);
    }
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&extra);

    let n = usize::from(u16::from_le_bytes([file[8], file[9]]));
    let at = (0..n)
        .map(|i| 10 + i * 12)
        .find(|&at| u16::from_le_bytes([file[at], file[at + 1]]) == pointer)
        .unwrap();
    file[at + 8..at + 12].copy_from_slice(&start.to_le_bytes());
}

fn iim(dataset: u8, value: &str) -> Vec<u8> {
    let mut v = vec![0x1C, 2, dataset];
    v.extend_from_slice(&u16::try_from(value.len()).unwrap().to_be_bytes());
    v.extend_from_slice(value.as_bytes());
    v
}

/// DNG with every EXIF/GPS/IPTC field the merge reads.
fn full_file(offset: Option<&str>) -> Vec<u8> {
    let iptc = [
        iim(120, "Đám cưới Hạnh – Huế"),
        iim(25, "cưới"),
        iim(90, "Hue\u{0302}\u{0301}"),
        iim(101, "Việt Nam"),
        iim(80, "Hạnh"),
    ]
    .concat();
    let mut file = dng_tagged(
        6,
        &[],
        vec![
            ascii(315, "Nguyễn Văn A"),
            ascii(33432, "© 2026 A"),
            (33723, 7, u32::try_from(iptc.len()).unwrap(), iptc),
            (34665, 4, 1, vec![0; 4]),
            (34853, 4, 1, vec![0; 4]),
        ],
    );
    let mut exif = vec![
        rationals(33434, 5, &[(1, 250)]),
        rationals(33437, 5, &[(28, 10)]),
        short(34855, 400),
        ascii(36867, "2026:12:01 14:30:05"),
        rationals(37380, 10, &[(-2, 3)]),
        short(37383, 5),
        short(37385, 1),
        rationals(37386, 5, &[(50, 1)]),
        short(41987, 0),
        short(41989, 75),
        ascii(42033, "BODY-123"),
        rationals(42034, 5, &[(24, 1), (70, 1), (28, 10), (28, 10)]),
        ascii(42035, "LensCo"),
        ascii(42036, "LensCo 24-70mm F2.8"),
        ascii(42037, "LENS-456"),
    ];
    if let Some(o) = offset {
        exif.push(ascii(36881, o));
    }
    sub_ifd(&mut file, 34665, exif);
    sub_ifd(
        &mut file,
        34853,
        vec![
            ascii(1, "N"),
            rationals(2, 5, &[(16, 1), (27, 1), (36, 1)]),
            ascii(3, "E"),
            rationals(4, 5, &[(107, 1), (35, 1), (24, 1)]),
            (5, 1, 1, vec![1]),
            rationals(6, 5, &[(5, 1)]),
        ],
    );
    file
}

fn read(file: Vec<u8>, show_serials: bool) -> ImageMeta {
    let src = RawSource::from_bytes(Arc::from(file), "dng").unwrap();
    metadata(&src, &DecodeLimits::default(), show_serials).unwrap()
}

fn assert_schema(meta: &ImageMeta) {
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let value = serde_json::to_value(meta).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{errors:?}\n{value:#}");
}

// TC-UNIT-RAW-003: date, lens, ISO, focal length, Vietnamese IPTC, GPS (AC-P01-04).
#[test]
fn reads_exif_gps_and_vietnamese_iptc() {
    let m = read(full_file(Some("+07:00")), false);

    assert_eq!(
        (m.make.as_str(), m.model.as_str()),
        ("Literaw", "Synthetic")
    );
    assert_eq!(m.orientation, 6);
    assert_eq!((m.dims.width, m.dims.height), (64, 48));

    let lens = m.lens.as_ref().unwrap();
    assert_eq!(lens.make.as_deref(), Some("LensCo"));
    assert_eq!(lens.model.as_deref(), Some("LensCo 24-70mm F2.8"));
    assert_eq!(
        (lens.min_focal_mm, lens.max_focal_mm),
        (Some(24.0), Some(70.0))
    );
    assert_eq!(lens.max_aperture_at_min_focal, Some(2.8));

    let e = &m.exposure;
    assert_eq!(e.iso, Some(400));
    let shutter = e.shutter.unwrap();
    assert_eq!((shutter.num, shutter.den), (1, 250));
    assert_eq!(e.f_number, Some(2.8));
    assert_eq!(e.focal_mm, Some(50.0));
    assert_eq!(e.focal_35mm, Some(75));
    assert!((e.bias_ev.unwrap() + 2.0 / 3.0).abs() < 1e-6);
    assert_eq!(e.metering, Some("matrix"));
    assert_eq!(e.flash_fired, Some(true));
    assert_eq!(e.wb_mode, Some("auto"));

    let at = m.captured_at.as_ref().unwrap();
    assert_eq!(at.local, "2026-12-01T14:30:05");
    assert_eq!(at.offset.as_deref(), Some("+07:00"));
    assert!(!at.tz_assumed);

    let gps = m.gps.as_ref().unwrap();
    assert!((gps.lat - 16.46).abs() < 1e-9 && (gps.lon - 107.59).abs() < 1e-9);
    assert_eq!(gps.alt_m, Some(-5.0));

    assert_eq!(m.artist.as_deref(), Some("Nguyễn Văn A"));
    assert_eq!(m.copyright.as_deref(), Some("© 2026 A"));
    let iptc = m.iptc.as_ref().unwrap();
    assert_eq!(iptc.caption.as_deref(), Some("Đám cưới Hạnh – Huế"));
    assert_eq!(iptc.keywords, ["cưới"]);
    assert_eq!(iptc.city.as_deref(), Some("Hu\u{1EBF}"));
    assert_eq!(iptc.country.as_deref(), Some("Việt Nam"));
    assert_eq!(iptc.creator.as_deref(), Some("Hạnh"));
}

/// DNG of a Canon body whose maker note names the lens (tag 0x0095), as bodies before EXIF 2.3 do.
fn canon_file(exif_lens: Option<&str>) -> Vec<u8> {
    let mut file = dng_tagged(1, &[], vec![(34665, 4, 1, vec![0; 4])]);
    let make = file.windows(8).position(|w| w == b"Literaw\0").unwrap();
    file[make..make + 8].copy_from_slice(b"Canon\0\0\0");
    // Offsets in a Canon maker note count from the start of the file.
    let at = u32::try_from(file.len()).unwrap();
    let mut name = b"EF-S17-85mm f/4-5.6 IS USM".to_vec();
    name.resize(64, 0);
    file.extend_from_slice(&name);
    let mut note = 1u16.to_le_bytes().to_vec();
    note.extend_from_slice(&0x95u16.to_le_bytes());
    note.extend_from_slice(&2u16.to_le_bytes());
    note.extend_from_slice(&64u32.to_le_bytes());
    note.extend_from_slice(&at.to_le_bytes());
    note.extend_from_slice(&[0; 4]);
    let mut exif = vec![(37500, 7, u32::try_from(note.len()).unwrap(), note)];
    exif.extend(exif_lens.map(|l| ascii(42036, l)));
    sub_ifd(&mut file, 34665, exif);
    file
}

// TC-UNIT-RAW-003: the maker note names the lens when EXIF does not; EXIF still wins (REQ-P01-06).
#[test]
fn lens_name_falls_back_to_the_maker_note() {
    let model = |file| read(file, false).lens.and_then(|l| l.model);
    assert_eq!(
        model(canon_file(None)).as_deref(),
        Some("EF-S 17-85mm f/4-5.6 IS USM")
    );
    assert_eq!(
        model(canon_file(Some("EF50mm f/1.4 USM"))).as_deref(),
        Some("EF50mm f/1.4 USM")
    );
}

// TC-UNIT-RAW-003: without OffsetTimeOriginal the local time zone is assumed (REQ-P01-07).
#[test]
fn missing_or_bad_offset_sets_tz_assumed() {
    for offset in [None, Some("+7")] {
        let at = read(full_file(offset), false).captured_at.unwrap();
        assert!(at.tz_assumed, "{offset:?}");
        assert_eq!(at.offset, None);
    }
}

// TC-UNIT-RAW-003: LibRaw alone supplies the time when there is no DateTimeOriginal.
#[test]
fn libraw_fallback_without_exif_ifd() {
    let file = dng_tagged(1, &[], vec![ascii(306, "2026:03:04 05:06:07")]);
    let m = read(file, true);
    let at = m.captured_at.unwrap();
    assert_eq!(at.local, "2026-03-04T05:06:07");
    assert!(at.tz_assumed);
    assert!(m.gps.is_none() && m.iptc.is_none() && m.serials.is_none());
}

#[test]
fn serials_only_on_request_and_pii_never_in_debug() {
    let hidden = read(full_file(None), false);
    assert!(hidden.serials.is_none());
    assert!(!serde_json::to_string(&hidden).unwrap().contains("BODY-123"));

    let shown = read(full_file(None), true);
    let serials = shown.serials.as_ref().unwrap();
    assert_eq!(serials.body.as_deref(), Some("BODY-123"));
    assert_eq!(serials.lens.as_deref(), Some("LENS-456"));

    let debug = format!("{shown:?} {serials:?} {:?} {:?}", shown.gps, shown.iptc);
    for secret in ["BODY-123", "LENS-456", "Nguyễn", "107.", "Đám"] {
        assert!(!debug.contains(secret), "{secret} leaked: {debug}");
    }
}

// TC-UNIT-RAW-016: serialized metadata validates against raw-meta.schema.json.
#[test]
fn serialized_meta_matches_schema() {
    assert_schema(&read(full_file(Some("+07:00")), true));
    assert_schema(&read(dng_tagged(1, &[], vec![]), false));
    // Over-long strings are cut to the schema limits instead of failing validation.
    let long = "ữ".repeat(600);
    let file = dng_tagged(1, &[], vec![ascii(315, &long), ascii(33432, &long)]);
    assert_schema(&read(file, false));
}

// TC-UNIT-RAW-011: replays the minimized fuzz findings (active size above the 32768 px edge).
#[test]
fn fuzz_regressions_never_break_the_schema() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fuzz/regressions/decode_meta_only"
    );
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        count += 1;
        let Ok(src) = RawSource::from_bytes(Arc::from(bytes), "dng") else {
            continue;
        };
        if let Ok(meta) = metadata(&src, &DecodeLimits::default(), true) {
            assert_schema(&meta);
        }
    }
    assert!(count > 0, "no regression inputs in {dir}");
}

#[test]
fn garbage_input_is_a_controlled_error() {
    let src = RawSource::from_bytes(Arc::from(&b"II*\0garbage"[..]), "dng").unwrap();
    let err = metadata(&src, &DecodeLimits::default(), false).unwrap_err();
    assert!(!matches!(err, RawError::Internal { .. }), "{err:?}");
}
