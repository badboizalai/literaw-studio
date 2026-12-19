//! EXIF by policy and a minimal little-endian TIFF/IFD writer (plan §2.5, BOM #2 fallback:
//! `little_exif` is blocked by `cargo deny`, CHG-0025 item 3).

use super::table::{Row, Rule, Sel, col, exif_row};
use super::{EncodedMetadata, MetadataWriter, SourceMeta, clean_text, has_path, xmp};
use crate::export::settings::{ColorSpace, MetadataPolicy};
use exif::{Context, In, Rational, Tag, Value};
use std::collections::BTreeMap;

/// JPEG APP1 payload limit (65 533) minus `Exif\0\0`.
const MAX_EXIF: usize = 65_527;

/// IFD order in the file, then tag number: a fixed write order (REQ-P12-22).
type Key = (u8, u16);

impl MetadataWriter {
    /// `dpi` → X/YResolution (inch); `cs` → ColorSpace (1 sRGB, else 0xFFFF uncalibrated).
    pub fn build(
        src: &SourceMeta,
        out_w: u32,
        out_h: u32,
        dpi: u16,
        cs: ColorSpace,
        p: MetadataPolicy,
        app_version: &str,
    ) -> EncodedMetadata {
        if p == MetadataPolicy::None {
            return EncodedMetadata::default();
        }
        let software = format!("LiteRAW Studio {app_version}");
        let c = col(p);
        let mut fields: BTreeMap<Key, Value> = BTreeMap::new();
        for f in &src.exif {
            let Some(row) = exif_row(f.tag) else { continue };
            if f.ifd_num == In::PRIMARY && row.rules[c] == Rule::Keep && keepable(&f.value) {
                fields.insert(key(f.tag), f.value.clone());
            }
        }
        let rewrites = super::table::EXIF_TABLE
            .iter()
            .filter(|r| r.rules[c] == Rule::Rewrite);
        for &tag in rewrites.flat_map(row_tags) {
            let v = match tag {
                Tag::DateTime => src
                    .exif
                    .iter()
                    .find(|f| f.tag == Tag::DateTimeOriginal && f.ifd_num == In::PRIMARY)
                    .map(|f| f.value.clone())
                    .filter(keepable),
                Tag::Orientation => Some(Value::Short(vec![1])),
                Tag::PixelXDimension => Some(Value::Long(vec![out_w])),
                Tag::PixelYDimension => Some(Value::Long(vec![out_h])),
                Tag::XResolution | Tag::YResolution => Some(Value::Rational(vec![Rational {
                    num: u32::from(dpi),
                    denom: 1,
                }])),
                Tag::ResolutionUnit => Some(Value::Short(vec![2])),
                Tag::Software => Some(Value::Ascii(vec![software.clone().into_bytes()])),
                Tag::ColorSpace => Some(Value::Short(vec![if cs == ColorSpace::Srgb {
                    1
                } else {
                    0xFFFF
                }])),
                _ => None,
            };
            if let Some(v) = v {
                fields.insert(key(tag), v);
            }
        }
        let mut exif = encode(&fields);
        if exif.len() > MAX_EXIF {
            fields.remove(&key(Tag::UserComment));
            exif = encode(&fields);
        }
        EncodedMetadata {
            // shortcut: still over 64 KB (huge source strings) → no EXIF at all; drop more fields
            // one by one if real files hit this.
            exif: (exif.len() <= MAX_EXIF).then_some(exif),
            xmp: Some(xmp::packet(&src.xmp, p, &software)),
        }
    }
}

fn row_tags(r: &Row) -> &'static [Tag] {
    match r.sel {
        Sel::Tags(t) => t,
        Sel::GpsIfd | Sel::Other => &[],
    }
}

fn key(t: Tag) -> Key {
    let ifd = match t.context() {
        Context::Tiff => 0,
        Context::Exif => 1,
        _ => 2,
    };
    (ifd, t.number())
}

/// Source strings must be valid UTF-8 without a path; values we cannot re-encode are dropped.
fn keepable(v: &Value) -> bool {
    match v {
        Value::Ascii(parts) => parts
            .iter()
            .all(|b| std::str::from_utf8(b).is_ok_and(clean_text)),
        // UserComment / GPSProcessingMethod: 8-byte charset id then text, maybe UCS-2.
        Value::Undefined(b, _) => {
            let text: Vec<u8> = b.iter().copied().filter(|&c| c != 0).collect();
            !has_path(&String::from_utf8_lossy(&text))
        }
        Value::Unknown(..) => false,
        _ => true,
    }
}

/// (TIFF type, count, little-endian bytes).
fn raw(v: &Value) -> (u16, u32, Vec<u8>) {
    fn le<T: Copy, const N: usize>(xs: &[T], f: fn(T) -> [u8; N]) -> Vec<u8> {
        xs.iter().flat_map(|&x| f(x)).collect()
    }
    let (typ, count, bytes) = match v {
        Value::Byte(x) => (1, x.len(), x.clone()),
        Value::Ascii(parts) => {
            let b: Vec<u8> = parts
                .iter()
                .flat_map(|p| p.iter().copied().chain([0]))
                .collect();
            (2, b.len(), b)
        }
        Value::Short(x) => (3, x.len(), le(x, u16::to_le_bytes)),
        Value::Long(x) => (4, x.len(), le(x, u32::to_le_bytes)),
        Value::Rational(x) => (
            5,
            x.len(),
            x.iter()
                .flat_map(|r| r.num.to_le_bytes().into_iter().chain(r.denom.to_le_bytes()))
                .collect(),
        ),
        Value::SByte(x) => (6, x.len(), le(x, i8::to_le_bytes)),
        Value::Undefined(x, _) => (7, x.len(), x.clone()),
        Value::SShort(x) => (8, x.len(), le(x, i16::to_le_bytes)),
        Value::SLong(x) => (9, x.len(), le(x, i32::to_le_bytes)),
        Value::SRational(x) => (
            10,
            x.len(),
            x.iter()
                .flat_map(|r| r.num.to_le_bytes().into_iter().chain(r.denom.to_le_bytes()))
                .collect(),
        ),
        Value::Float(x) => (11, x.len(), le(x, f32::to_le_bytes)),
        Value::Double(x) => (12, x.len(), le(x, f64::to_le_bytes)),
        Value::Unknown(..) => (7, 0, Vec::new()),
    };
    // Counts come from parsed source fields, far below u32::MAX.
    (typ, u32::try_from(count).unwrap_or(u32::MAX), bytes)
}

type Entry = (u16, u16, u32, Vec<u8>);

/// Bytes an IFD takes: count, 12-byte entries, next-IFD offset, then word-aligned out-of-line data.
fn ifd_len(entries: &[Entry]) -> usize {
    6 + 12 * entries.len()
        + entries
            .iter()
            .map(|e| e.3.len())
            .filter(|&n| n > 4)
            .map(|n| n + (n & 1))
            .sum::<usize>()
}

fn put_ifd(out: &mut Vec<u8>, entries: &[Entry]) {
    let data_base = out.len() + 6 + 12 * entries.len();
    let mut data = Vec::new();
    out.extend_from_slice(&len16(entries.len()).to_le_bytes());
    for (tag, typ, count, bytes) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&typ.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if bytes.len() <= 4 {
            let mut field = [0u8; 4];
            field[..bytes.len()].copy_from_slice(bytes);
            out.extend_from_slice(&field);
        } else {
            out.extend_from_slice(&len32(data_base + data.len()).to_le_bytes());
            data.extend_from_slice(bytes);
            if bytes.len() & 1 == 1 {
                data.push(0); // word alignment
            }
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes()); // next IFD: none, so never an IFD1
    out.extend_from_slice(&data);
}

fn len16(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn len32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// TIFF header + IFD0 (+ ExifIFD, GPS IFD), entries sorted by tag, no IFD1.
fn encode(fields: &BTreeMap<Key, Value>) -> Vec<u8> {
    let mut by_ifd: [Vec<Entry>; 3] = Default::default();
    for (&(ifd, tag), v) in fields {
        let (typ, count, bytes) = raw(v);
        if count > 0 {
            by_ifd[usize::from(ifd)].push((tag, typ, count, bytes));
        }
    }
    let [mut ifd0, exif, gps] = by_ifd;
    // Pointers have fixed size, so offsets can be computed before their values are known.
    let ptr = |tag: u16| (tag, 4u16, 1u32, vec![0u8; 4]);
    if !exif.is_empty() {
        ifd0.push(ptr(Tag::ExifIFDPointer.number()));
    }
    if !gps.is_empty() {
        ifd0.push(ptr(Tag::GPSInfoIFDPointer.number()));
    }
    let off_exif = 8 + ifd_len(&ifd0);
    let off_gps = off_exif + if exif.is_empty() { 0 } else { ifd_len(&exif) };
    for e in &mut ifd0 {
        if e.0 == Tag::ExifIFDPointer.number() {
            e.3 = len32(off_exif).to_le_bytes().to_vec();
        } else if e.0 == Tag::GPSInfoIFDPointer.number() {
            e.3 = len32(off_gps).to_le_bytes().to_vec();
        }
    }
    ifd0.sort_by_key(|e| e.0);
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    for ifd in [&ifd0, &exif, &gps] {
        if !ifd.is_empty() {
            put_ifd(&mut out, ifd);
        }
    }
    out
}
