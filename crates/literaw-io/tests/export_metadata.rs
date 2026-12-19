//! T-P12-05 — `MetadataWriter`: EXIF/XMP by policy. `contracts/metadata-mapping.md`.

#![allow(clippy::expect_used, clippy::panic, clippy::too_many_lines)]

use exif::{Context, Field, In, Tag, Value};
use literaw_io::export::metadata::{
    EXIF_TABLE, EncodedMetadata, MetadataWriter, Rule, SourceMeta, SourceXmp, XMP_TABLE, read_exif,
};
use literaw_io::export::{ColorSpace, MetadataPolicy};
use std::collections::BTreeSet;

const POLICIES: [MetadataPolicy; 4] = [
    MetadataPolicy::All,
    MetadataPolicy::AllExceptGps,
    MetadataPolicy::CopyrightOnly,
    MetadataPolicy::None,
];
const VERSION: &str = "1.2.3";

fn source() -> SourceMeta {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/exif/source.tif"
    ))
    .expect("fixture");
    SourceMeta {
        exif: read_exif(&bytes).expect("read fixture"),
        xmp: SourceXmp {
            rating: Some(4),
            label: Some("Red".into()),
            creator: vec!["Trần Minh".into()],
            rights: Some("(c) 2026 Trần Minh".into()),
            marked: Some(true),
            gps: vec![
                ("GPSLongitude".into(), "106,41.0E".into()),
                ("GPSLatitude".into(), "10,46.5N".into()),
            ],
            location: Some("Bến Nghé".into()),
            city: Some("Hồ Chí Minh".into()),
            state: None,
            country: Some("Việt Nam".into()),
        },
    }
}

fn build(src: &SourceMeta, p: MetadataPolicy) -> EncodedMetadata {
    MetadataWriter::build(src, 3000, 2000, 300, ColorSpace::Srgb, p, VERSION)
}

fn read_back(m: &EncodedMetadata) -> Vec<Field> {
    let blob = m.exif.clone().expect("exif present");
    exif::Reader::new()
        .read_raw(blob)
        .expect("kamadak-exif reads output")
        .fields()
        .cloned()
        .collect()
}

fn is_pointer(t: Tag) -> bool {
    matches!(
        t,
        Tag::ExifIFDPointer | Tag::GPSInfoIFDPointer | Tag::InteropIFDPointer
    )
}

fn tags(fields: &[Field]) -> BTreeSet<(u8, u16)> {
    fields
        .iter()
        .filter(|f| !is_pointer(f.tag))
        .map(|f| (ctx(f.tag.context()), f.tag.number()))
        .collect()
}

fn ctx(c: Context) -> u8 {
    match c {
        Context::Tiff => 0,
        Context::Exif => 1,
        Context::Gps => 2,
        _ => 3,
    }
}

fn get(fields: &[Field], t: Tag) -> Option<&Value> {
    fields
        .iter()
        .find(|f| f.tag == t && f.ifd_num == In::PRIMARY)
        .map(|f| &f.value)
}

fn uint(fields: &[Field], t: Tag) -> Option<u32> {
    get(fields, t).and_then(|v| v.get_uint(0))
}

fn ascii(v: Option<&Value>) -> String {
    match v {
        Some(Value::Ascii(parts)) => String::from_utf8(parts.concat()).expect("utf8"),
        other => panic!("not ascii: {other:?}"),
    }
}

const T: u8 = 0;
const E: u8 = 1;
const G: u8 = 2;

fn expected(p: MetadataPolicy) -> BTreeSet<(u8, u16)> {
    // Rewritten for every policy that writes EXIF: Orientation, PixelX/Y, X/YResolution,
    // ResolutionUnit, Software; Artist/Copyright are kept.
    let common = [
        (T, 0x0112),
        (E, 0xA002),
        (E, 0xA003),
        (T, 0x011A),
        (T, 0x011B),
        (T, 0x0128),
        (T, 0x0131),
        (T, 0x013B),
        (T, 0x8298),
    ];
    let standard = [
        (T, 0x010F),
        (T, 0x0110),
        (E, 0xA433),
        (E, 0xA434),
        (E, 0x829A),
        (E, 0x829D),
        (E, 0x8827),
        (E, 0x920A),
        (E, 0xA405),
        (E, 0x9204),
        (E, 0x8822),
        (E, 0x9207),
        (E, 0x9209),
        (E, 0xA403),
        (E, 0x9003),
        (E, 0x9011),
        (E, 0x9291),
        (T, 0x0132),
        (T, 0x010E),
        (E, 0x9286),
        (E, 0xA001),
    ];
    let private = [
        (G, 0x0000),
        (G, 0x0001),
        (G, 0x0002),
        (G, 0x0003),
        (G, 0x0004),
        (E, 0xA431),
        (E, 0xA435),
        (E, 0xA430),
        (E, 0xA420),
    ];
    let mut s: BTreeSet<_> = common.into_iter().collect();
    match p {
        MetadataPolicy::All => s.extend(standard.into_iter().chain(private)),
        MetadataPolicy::AllExceptGps => s.extend(standard),
        MetadataPolicy::CopyrightOnly => {}
        MetadataPolicy::None => s.clear(),
    }
    s
}

/// Parses one `| label | all | allExceptGps | copyrightOnly | none |` table of the md.
fn md_rows(section: &str) -> Vec<(String, [Rule; 4])> {
    let md = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../specs/features/SPEC-P12-export-encoders/contracts/metadata-mapping.md"
    ))
    .expect("metadata-mapping.md");
    let body = md.split(section).nth(1).expect("section");
    let body = body.split("\n## ").next().expect("section body");
    body.lines()
        .filter(|l| l.starts_with('|'))
        .skip(2) // header + separator
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split(" | ").map(str::trim).collect();
            assert_eq!(cells.len(), 5, "row {l}");
            let rule = |c: &str| match c.chars().next() {
                Some('G') => Rule::Keep,
                Some('V') => Rule::Rewrite,
                Some('—') => Rule::Drop,
                _ => panic!("cell {c}"),
            };
            (
                cells[0].to_owned(),
                [
                    rule(cells[1]),
                    rule(cells[2]),
                    rule(cells[3]),
                    rule(cells[4]),
                ],
            )
        })
        .collect()
}

// TC-UNIT-EXP-002
#[test]
fn rust_tables_match_metadata_mapping_md() {
    let exif: Vec<_> = EXIF_TABLE
        .iter()
        .map(|r| (r.label.to_owned(), r.rules))
        .collect();
    assert_eq!(exif, md_rows("## 1. EXIF"));
    let xmp: Vec<_> = XMP_TABLE
        .iter()
        .map(|r| (r.label.to_owned(), r.rules))
        .collect();
    assert_eq!(xmp, md_rows("## 2. XMP"));
}

// TC-UNIT-EXP-002
#[test]
fn read_exif_keeps_primary_image_only() {
    let src = source();
    assert!(src.exif.iter().all(|f| f.ifd_num == In::PRIMARY));
    assert!(get(&src.exif, Tag::MakerNote).is_some());
    assert!(get(&src.exif, Tag::GPSLatitude).is_some());
    assert_eq!(uint(&src.exif, Tag::Orientation), Some(6));
    assert!(read_exif(b"not an image").is_err());
}

// TC-UNIT-EXP-002 — AC-P12-08: fields per policy, read back with kamadak-exif.
#[test]
fn fields_follow_policy_table() {
    let src = source();
    for p in POLICIES {
        let m = build(&src, p);
        if p == MetadataPolicy::None {
            assert!(m.exif.is_none() && m.xmp.is_none(), "{p:?}");
            continue;
        }
        let out = read_back(&m);
        assert_eq!(tags(&out), expected(p), "{p:?}");
        assert!(out.iter().all(|f| f.ifd_num == In::PRIMARY), "IFD1 {p:?}");
        assert!(get(&out, Tag::MakerNote).is_none());
        assert_eq!(uint(&out, Tag::Orientation), Some(1));
        assert_eq!(uint(&out, Tag::PixelXDimension), Some(3000));
        assert_eq!(uint(&out, Tag::PixelYDimension), Some(2000));
        assert_eq!(uint(&out, Tag::ResolutionUnit), Some(2));
        match get(&out, Tag::XResolution) {
            Some(Value::Rational(r)) => assert_eq!((r[0].num, r[0].denom), (300, 1)),
            other => panic!("XResolution {other:?}"),
        }
        assert_eq!(
            ascii(get(&out, Tag::Software)),
            format!("LiteRAW Studio {VERSION}")
        );
        assert_eq!(ascii(get(&out, Tag::Artist)), "Trần Minh");
        if p != MetadataPolicy::CopyrightOnly {
            // REQ-P12-22: DateTime = DateTimeOriginal, never the export time.
            assert_eq!(ascii(get(&out, Tag::DateTime)), "2026:12:16 10:30:45");
            assert_eq!(uint(&out, Tag::ColorSpace), Some(1));
        }
    }
}

// TC-UNIT-EXP-002
#[test]
fn colorspace_uncalibrated_for_wide_gamut() {
    let m = MetadataWriter::build(
        &source(),
        10,
        10,
        72,
        ColorSpace::DisplayP3,
        MetadataPolicy::AllExceptGps,
        VERSION,
    );
    assert_eq!(uint(&read_back(&m), Tag::ColorSpace), Some(0xFFFF));
}

// TC-UNIT-EXP-002 — REQ-P12-22
#[test]
fn output_is_deterministic() {
    let src = source();
    for p in POLICIES {
        let a = build(&src, p);
        let b = build(&src, p);
        assert_eq!(a.exif, b.exif, "{p:?}");
        assert_eq!(a.xmp, b.xmp, "{p:?}");
    }
}

// TC-UNIT-EXP-002 — mapping §4: invalid strings are dropped, not repaired.
#[test]
fn invalid_or_path_strings_are_dropped() {
    let mut src = SourceMeta::default();
    src.exif.push(Field {
        tag: Tag::Make,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![vec![0xff, 0xfe]]),
    });
    src.exif.push(Field {
        tag: Tag::ImageDescription,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![b"D:\\Shoot\\a.NEF".to_vec()]),
    });
    src.exif.push(Field {
        tag: Tag::Model,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![b"Z 8".to_vec()]),
    });
    src.xmp.creator = vec!["\\\\server\\share".into(), "A & <B>".into()];
    src.xmp.label = Some("Magenta".into());
    src.xmp.rating = Some(9);
    let m = build(&src, MetadataPolicy::AllExceptGps);
    let out = read_back(&m);
    assert!(get(&out, Tag::Make).is_none());
    assert!(get(&out, Tag::ImageDescription).is_none());
    assert_eq!(ascii(get(&out, Tag::Model)), "Z 8");
    let xmp = String::from_utf8(m.xmp.expect("xmp")).expect("utf8");
    assert!(xmp.contains("<rdf:li>A &amp; &lt;B&gt;</rdf:li>"), "{xmp}");
    assert!(!xmp.contains("server"));
    assert!(!xmp.contains("xmp:Label") && !xmp.contains("xmp:Rating"));
}

// TC-UNIT-EXP-002 — JPEG APP1 ≤ 64 KB: UserComment goes first.
#[test]
fn oversize_drops_user_comment_first() {
    let mut src = source();
    for f in &mut src.exif {
        if f.tag == Tag::UserComment {
            let mut v = b"ASCII\0\0\0".to_vec();
            v.resize(70_000, b'x');
            f.value = Value::Undefined(v, 0);
        }
    }
    let m = build(&src, MetadataPolicy::AllExceptGps);
    assert!(m.exif.as_ref().expect("exif").len() <= 65_527);
    let out = read_back(&m);
    assert!(get(&out, Tag::UserComment).is_none());
    assert!(get(&out, Tag::Make).is_some());
}

// TC-UNIT-EXP-002 — mapping §2
#[test]
fn xmp_fields_follow_policy() {
    let src = source();
    let xmp = |p| String::from_utf8(build(&src, p).xmp.expect("xmp")).expect("utf8");
    let all = xmp(MetadataPolicy::All);
    let def = xmp(MetadataPolicy::AllExceptGps);
    let cr = xmp(MetadataPolicy::CopyrightOnly);
    let tool = format!("<xmp:CreatorTool>LiteRAW Studio {VERSION}</xmp:CreatorTool>");
    for x in [&all, &def, &cr] {
        assert!(x.starts_with("<?xpacket begin="), "{x}");
        assert!(x.ends_with("<?xpacket end=\"w\"?>"), "{x}");
        assert!(x.contains(&tool));
        assert!(x.contains("<rdf:li>Trần Minh</rdf:li>"));
        assert!(x.contains("<rdf:li xml:lang=\"x-default\">(c) 2026 Trần Minh</rdf:li>"));
        assert!(x.contains("<xmpRights:Marked>True</xmpRights:Marked>"));
        assert!(!x.contains("crs:") && !x.contains("xmpMM:"));
    }
    for x in [&all, &def] {
        assert!(x.contains("<xmp:Rating>4</xmp:Rating>"));
        assert!(x.contains("<xmp:Label>Red</xmp:Label>"));
    }
    assert!(!cr.contains("<xmp:Rating>") && !cr.contains("<xmp:Label>"));
    // GPS sorted by name: deterministic whatever the input order.
    let lat = all.find("<exif:GPSLatitude>").expect("lat");
    let lon = all.find("<exif:GPSLongitude>").expect("lon");
    assert!(lat < lon);
    assert!(all.contains("<photoshop:City>Hồ Chí Minh</photoshop:City>"));
    assert!(all.contains("<Iptc4xmpCore:Location>Bến Nghé</Iptc4xmpCore:Location>"));
    for x in [&def, &cr] {
        assert!(!x.contains("<exif:GPS") && !x.contains("<photoshop:City>"));
        assert!(!x.contains("<Iptc4xmpCore:Location>"));
    }
}

// TC-INT-EXP-005 — AC-P12-09: no path, Windows user or machine name in any policy's output.
#[test]
fn no_private_strings_in_output() {
    let src = source();
    for p in POLICIES {
        let m = build(&src, p);
        let bytes: Vec<u8> = [m.exif.unwrap_or_default(), m.xmp.unwrap_or_default()].concat();
        let text = String::from_utf8_lossy(&bytes);
        for needle in [
            "Hạnh",
            "HANH-PC",
            "C:\\",
            "Users",
            "Khách VIP",
            "DSC0001",
            "SECRET-MAKERNOTE",
            "THUMBNAIL",
            "Camera Firmware",
            "2030:01:01",
        ] {
            assert!(!text.contains(needle), "{p:?} leaks {needle}");
        }
        if p != MetadataPolicy::All {
            for needle in ["SERIAL-BODY", "SERIAL-LENS", "UNIQUE-ID"] {
                assert!(!text.contains(needle), "{p:?} leaks {needle}");
            }
        }
    }
}
