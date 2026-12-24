//! `metadata()`: LibRaw (no unpack) merged with EXIF/GPS/IPTC (SPEC-P01 T-P01-10,
//! REQ-P01-06/07, `contracts/raw-meta.schema.json`). Standard EXIF wins over LibRaw.
//!
//! GPS, serials, artist and IPTC are personal data: the `Debug` impls redact them (plan 1.4).

use std::ffi::c_char;
use std::fmt;
use std::io::Cursor;

use exif::{Exif, In, Reader, Tag, Value};
use literaw_raw_sys as sys;
use serde::{Serialize, Serializer};
use tokio_util::sync::CancellationToken;

use crate::decoder::check_sizes;
use crate::handle::LibRawHandle;
use crate::iptc::{IptcFields, decode, parse_iim};
use crate::limits::check_header;
use crate::orientation::flip_to_exif;
use crate::source::{DecodeLimits, FileKind, RawError, RawSource};

/// shortcut: EXIF is read from the first 8 MiB only (kamadak-exif needs an owned copy and the
/// metadata budget is 15 ms); tags stored beyond that fall back to LibRaw.
const EXIF_PREFIX_BYTES: usize = 8 << 20;
const TAG_IPTC_NAA: Tag = Tag(exif::Context::Tiff, 33723);
const TAG_PHOTOSHOP: Tag = Tag(exif::Context::Tiff, 34377);

/// Normalised metadata of a RAW file.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMeta {
    #[serde(serialize_with = "format_id")]
    pub format: FileKind,
    pub make: String,
    pub model: String,
    pub lens: Option<LensInfo>,
    pub exposure: ExposureInfo,
    pub captured_at: Option<CaptureTime>,
    pub gps: Option<GpsInfo>,
    pub dims: Dims,
    /// EXIF orientation 1..=8.
    pub orientation: u8,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub iptc: Option<IptcInfo>,
    /// `rating`/`label` come from XMP (T-P01-12); always `None` until then.
    pub rating: Option<i8>,
    pub label: Option<String>,
    pub fuji: Option<FujiInfo>,
    /// Only filled when the user asked to see serial numbers (Q-P01-08).
    pub serials: Option<Serials>,
}

impl fmt::Debug for ImageMeta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageMeta")
            .field("format", &self.format)
            .field("make", &self.make)
            .field("model", &self.model)
            .field("dims", &self.dims)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LensInfo {
    pub make: Option<String>,
    pub model: Option<String>,
    pub min_focal_mm: Option<f32>,
    pub max_focal_mm: Option<f32>,
    pub max_aperture_at_min_focal: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExposureInfo {
    pub iso: Option<u32>,
    pub shutter: Option<Rational>,
    pub f_number: Option<f32>,
    pub focal_mm: Option<f32>,
    pub focal_35mm: Option<u32>,
    pub bias_ev: Option<f32>,
    /// Stable id, e.g. `matrix`.
    pub metering: Option<&'static str>,
    pub flash_fired: Option<bool>,
    /// `auto` or `manual`.
    pub wb_mode: Option<&'static str>,
}

/// Exposure time in seconds as a fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rational {
    pub num: u32,
    pub den: u32,
}

/// Camera wall-clock time; `tz_assumed` means "show in the machine's time zone" (REQ-P01-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureTime {
    /// `YYYY-MM-DDTHH:MM:SS[.ffffff]`.
    pub local: String,
    /// `+07:00`.
    pub offset: Option<String>,
    pub tz_assumed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpsInfo {
    pub lat: f64,
    pub lon: f64,
    pub alt_m: Option<f64>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dims {
    pub raw_width: u32,
    pub raw_height: u32,
    /// Active area as stored, before `orientation`.
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Serialize)]
pub struct IptcInfo {
    pub caption: Option<String>,
    pub keywords: Vec<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub creator: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FujiInfo {
    pub dynamic_range: Option<u16>,
    pub film_simulation: Option<&'static str>,
}

#[derive(Clone, Serialize)]
pub struct Serials {
    pub body: Option<String>,
    pub lens: Option<String>,
}

macro_rules! redacted_debug {
    ($($t:ident),*) => {$(
        impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($t)).finish_non_exhaustive()
            }
        }
    )*};
}
redacted_debug!(GpsInfo, IptcInfo, Serials);

/// Reads metadata without unpacking the mosaic. `show_serials` is the user's privacy setting.
///
/// # Errors
/// [`RawError`] when LibRaw cannot open the file or a resource limit is exceeded. Broken EXIF or
/// IPTC only leaves the affected fields empty.
pub fn metadata(
    src: &RawSource,
    limits: &DecodeLimits,
    show_serials: bool,
) -> Result<ImageMeta, RawError> {
    let bytes = src.as_bytes();
    check_header(bytes, limits)?;
    let mut handle = LibRawHandle::new(limits, CancellationToken::new())?;
    handle.open_source(src)?;
    let raw = handle.data();

    let detected = src.info().detected;
    // CR3/RAF/ORF/RW2 are not plain TIFF: LibRaw alone supplies their fields (plan §2.3).
    let exif = (detected == FileKind::TiffBasedRaw)
        .then(|| read_exif(&bytes[..bytes.len().min(EXIF_PREFIX_BYTES)]))
        .flatten();
    let exif = Tags(exif.as_ref());

    let sizes = &raw.sizes;
    check_sizes(sizes, limits)?;
    let dims = Dims {
        raw_width: u32::from(sizes.raw_width),
        raw_height: u32::from(sizes.raw_height),
        width: u32::from(sizes.width),
        height: u32::from(sizes.height),
    };

    let serials = show_serials
        .then(|| Serials {
            body: exif
                .text(Tag::BodySerialNumber, 64)
                .or_else(|| c_text(&raw.shootinginfo.BodySerial, 64)),
            lens: exif
                .text(Tag::LensSerialNumber, 64)
                .or_else(|| c_text(&raw.lens.LensSerial, 64)),
        })
        .filter(|s| s.body.is_some() || s.lens.is_some());

    Ok(ImageMeta {
        format: if raw.idata.dng_version != 0 {
            FileKind::Dng
        } else {
            detected
        },
        make: exif
            .text(Tag::Make, 64)
            .or_else(|| c_text(&raw.idata.make, 64))
            .unwrap_or_default(),
        model: exif
            .text(Tag::Model, 64)
            .or_else(|| c_text(&raw.idata.model, 64))
            .unwrap_or_default(),
        lens: lens(&exif, &raw.lens, || {
            (detected == FileKind::Rw2)
                .then(|| panasonic_lens(bytes, &raw.thumbs_list))
                .flatten()
        }),
        exposure: exposure(&exif, raw),
        captured_at: capture_time(&exif).or_else(|| libraw_time(raw.other.timestamp)),
        gps: exif_gps(&exif).or_else(|| libraw_gps(&raw.other.parsed_gps)),
        dims,
        orientation: flip_to_exif(sizes.flip).unwrap_or(1),
        artist: exif
            .text(Tag::Artist, 256)
            .or_else(|| c_text(&raw.other.artist, 256)),
        copyright: exif.text(Tag::Copyright, 512),
        iptc: iptc(&exif, limits.max_meta_bytes as usize),
        rating: None,
        label: None,
        fuji: fuji(&raw.makernotes.fuji),
        serials,
    })
}

#[allow(clippy::trivially_copy_pass_by_ref)] // signature fixed by `serialize_with`
fn format_id<S: Serializer>(kind: &FileKind, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(match kind {
        FileKind::TiffBasedRaw => "tiff_based_raw",
        FileKind::Raf => "raf",
        FileKind::Cr3 => "cr3",
        FileKind::Orf => "orf",
        FileKind::Rw2 => "rw2",
        FileKind::Dng => "dng",
        FileKind::Jpeg => "jpeg",
        FileKind::Png => "png",
        FileKind::Heif => "heif",
        FileKind::Webp => "webp",
        FileKind::Tiff => "tiff",
        FileKind::Unknown => "unknown",
    })
}

fn read_exif(data: &[u8]) -> Option<Exif> {
    Reader::new()
        .continue_on_error(true)
        .read_raw(data.to_vec())
        .or_else(|e| e.distill_partial_result(|_| {}))
        .ok()
}

/// Primary-image EXIF fields; empty when the file has none.
struct Tags<'a>(Option<&'a Exif>);

impl Tags<'_> {
    fn value(&self, tag: Tag) -> Option<&Value> {
        Some(&self.0?.get_field(tag, In::PRIMARY)?.value)
    }

    fn text(&self, tag: Tag, max_chars: usize) -> Option<String> {
        match self.value(tag)? {
            Value::Ascii(parts) => clean(parts.first()?, max_chars),
            _ => None,
        }
    }

    fn uint(&self, tag: Tag) -> Option<u32> {
        self.value(tag)?.get_uint(0)
    }

    fn number(&self, tag: Tag, index: usize) -> Option<f64> {
        let n = match self.value(tag)? {
            Value::Rational(v) => v.get(index)?.to_f64(),
            Value::SRational(v) => v.get(index)?.to_f64(),
            _ => return None,
        };
        n.is_finite().then_some(n)
    }

    #[allow(clippy::cast_possible_truncation)]
    fn float(&self, tag: Tag, index: usize) -> Option<f32> {
        self.number(tag, index).map(|n| n as f32)
    }
}

/// UTF-8 (else Latin-1), NFC, trimmed, cut to `max_chars`; `None` when empty.
fn clean(bytes: &[u8], max_chars: usize) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    cut(&decode(&bytes[..end], false), max_chars)
}

fn cut(s: &str, max_chars: usize) -> Option<String> {
    let out: String = s.trim().chars().take(max_chars).collect();
    (!out.is_empty()).then_some(out)
}

fn c_text(arr: &[c_char], max_chars: usize) -> Option<String> {
    let bytes: Vec<u8> = arr.iter().map(|&c| c.cast_unsigned()).collect();
    clean(&bytes, max_chars)
}

fn positive(v: f32) -> Option<f32> {
    (v.is_finite() && v > 0.0).then_some(v)
}

/// `other_name` is asked last, when neither EXIF nor LibRaw has the lens name.
fn lens(
    exif: &Tags,
    lr: &sys::libraw_lensinfo_t,
    other_name: impl FnOnce() -> Option<String>,
) -> Option<LensInfo> {
    // EXIF LensSpecification: min focal, max focal, f-number at min focal, at max focal.
    let spec = |i| exif.float(Tag::LensSpecification, i).and_then(positive);
    let info = LensInfo {
        make: exif
            .text(Tag::LensMake, 64)
            .or_else(|| c_text(&lr.LensMake, 64)),
        model: exif
            .text(Tag::LensModel, 128)
            .or_else(|| c_text(&lr.Lens, 128))
            // Bodies before EXIF 2.3 (Canon, Olympus) name the lens in the maker note only.
            .or_else(|| c_text(&lr.makernotes.Lens, 128))
            .or_else(other_name),
        min_focal_mm: spec(0).or_else(|| positive(lr.MinFocal)),
        max_focal_mm: spec(1).or_else(|| positive(lr.MaxFocal)),
        max_aperture_at_min_focal: spec(2).or_else(|| positive(lr.MaxAp4MinFocal)),
    };
    (info != LensInfo::default()).then_some(info)
}

/// An RW2 keeps its maker note in the EXIF of the embedded JPEG; LibRaw skips the name in it.
fn panasonic_lens(file: &[u8], thumbs: &sys::libraw_thumbnail_list_t) -> Option<String> {
    let count = usize::try_from(thumbs.thumbcount).unwrap_or(0);
    thumbs.thumblist.iter().take(count).find_map(|item| {
        let start = usize::try_from(item.toffset).ok()?;
        panasonic_jpeg_lens(file.get(start..start.checked_add(item.tlength as usize)?)?)
    })
}

/// Text of maker-note tag 0x0051 (`LensType`), e.g. `LUMIX G VARIO 14-140/F3.5-5.6`.
fn panasonic_jpeg_lens(jpeg: &[u8]) -> Option<String> {
    let exif = Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut Cursor::new(jpeg))
        .or_else(|e| e.distill_partial_result(|_| {}))
        .ok()?;
    let Value::Undefined(note, _) = &exif.get_field(Tag::MakerNote, In::PRIMARY)?.value else {
        return None;
    };
    let ifd = note.strip_prefix(b"Panasonic\0\0\0")?;
    let count = u16::from_le_bytes(ifd.get(..2)?.try_into().ok()?);
    let entry = ifd
        .get(2..)?
        .chunks_exact(12)
        .take(count.into())
        .find(|e| e.starts_with(&[0x51, 0, 2, 0]))?; // tag 0x0051, ASCII
    let u32_at = |i: usize| Some(u32::from_le_bytes(entry.get(i..i + 4)?.try_into().ok()?));
    // Offsets count from the TIFF header, not from the note.
    let (len, at) = (u32_at(4)? as usize, u32_at(8)? as usize);
    clean(exif.buf().get(at..at.checked_add(len)?)?, 128)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn exposure(exif: &Tags, raw: &sys::libraw_data_t) -> ExposureInfo {
    let other = &raw.other;
    let shutter = match exif.value(Tag::ExposureTime) {
        Some(Value::Rational(v)) => {
            v.first()
                .filter(|r| r.num > 0 && r.denom > 0)
                .map(|r| Rational {
                    num: r.num,
                    den: r.denom,
                })
        }
        _ => None,
    };
    ExposureInfo {
        iso: exif
            .uint(Tag::PhotographicSensitivity)
            .filter(|&v| v > 0)
            .or_else(|| positive(other.iso_speed).map(|v| v.round() as u32))
            .filter(|v| (1..=10_000_000).contains(v)),
        shutter: shutter.or_else(|| positive(other.shutter).and_then(seconds_to_rational)),
        f_number: exif
            .float(Tag::FNumber, 0)
            .and_then(positive)
            .or_else(|| positive(other.aperture))
            .filter(|&v| v <= 256.0),
        focal_mm: exif
            .float(Tag::FocalLength, 0)
            .and_then(positive)
            .or_else(|| positive(other.focal_len)),
        focal_35mm: exif
            .uint(Tag::FocalLengthIn35mmFilm)
            .or_else(|| Some(u32::from(raw.lens.FocalLengthIn35mmFormat)))
            .filter(|&v| v > 0),
        bias_ev: exif
            .float(Tag::ExposureBiasValue, 0)
            .filter(|v| (-15.0..=15.0).contains(v)),
        metering: exif.uint(Tag::MeteringMode).and_then(|v| match v {
            1 => Some("average"),
            2 => Some("center"),
            3 => Some("spot"),
            4 => Some("multi_spot"),
            5 => Some("matrix"),
            6 => Some("partial"),
            255 => Some("other"),
            _ => None,
        }),
        flash_fired: exif.uint(Tag::Flash).map(|v| v & 1 == 1),
        wb_mode: exif.uint(Tag::WhiteBalance).and_then(|v| match v {
            0 => Some("auto"),
            1 => Some("manual"),
            _ => None,
        }),
    }
}

/// `1/n` below one second, else tenths of a second.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seconds_to_rational(s: f32) -> Option<Rational> {
    let (num, den) = if s < 1.0 {
        (1, (1.0 / s).round() as u32)
    } else {
        ((s * 10.0).round() as u32, 10)
    };
    (den > 0).then_some(Rational { num, den })
}

/// EXIF `DateTimeOriginal` + `SubSecTimeOriginal` + `OffsetTime(Original)`.
fn capture_time(exif: &Tags) -> Option<CaptureTime> {
    let date = exif.text(Tag::DateTimeOriginal, 32)?;
    let parsed = exif::DateTime::from_ascii(date.as_bytes()).ok()?;
    let mut local = iso_local(
        u32::from(parsed.year),
        [
            parsed.month,
            parsed.day,
            parsed.hour,
            parsed.minute,
            parsed.second,
        ]
        .map(u32::from),
    )?;
    if let Some(sub) = exif.text(Tag::SubSecTimeOriginal, 6)
        && sub.bytes().all(|b| b.is_ascii_digit())
    {
        local.push('.');
        local.push_str(&sub);
    }
    let offset = exif
        .text(Tag::OffsetTimeOriginal, 8)
        .or_else(|| exif.text(Tag::OffsetTime, 8))
        .filter(|o| is_offset(o));
    Some(CaptureTime {
        local,
        tz_assumed: offset.is_none(),
        offset,
    })
}

/// `[month, day, hour, minute, second]`; `None` for the "unknown" placeholders cameras write.
fn iso_local(year: u32, [mo, d, h, mi, s]: [u32; 5]) -> Option<String> {
    let valid = (1..=9999).contains(&year)
        && (1..=12).contains(&mo)
        && (1..=31).contains(&d)
        && h < 24
        && mi < 60
        && s < 61;
    valid.then(|| format!("{year:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}"))
}

/// `±HH:MM`.
fn is_offset(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 6
        && matches!(b[0], b'+' | b'-')
        && b[3] == b':'
        && [1, 2, 4, 5].iter().all(|&i| b[i].is_ascii_digit())
}

/// LibRaw stores the camera wall clock through `mktime`, so `localtime` gives it back.
fn libraw_time(timestamp: sys::time_t) -> Option<CaptureTime> {
    if timestamp <= 0 {
        return None;
    }
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both pointers are valid for the call; `localtime_r` only writes `tm`.
    #[cfg(unix)]
    let ok = !unsafe { libc::localtime_r(&raw const timestamp, tm.as_mut_ptr()) }.is_null();
    // SAFETY: both pointers are valid for the call; `localtime_s` only writes `tm`.
    #[cfg(windows)]
    let ok = unsafe { libc::localtime_s(tm.as_mut_ptr(), &raw const timestamp) } == 0;
    if !ok {
        return None;
    }
    // SAFETY: zero is a valid `tm` and the call above succeeded.
    let tm = unsafe { tm.assume_init() };
    let field = |v: i32| u32::try_from(v).ok();
    let local = iso_local(
        field(tm.tm_year.checked_add(1900)?)?,
        [
            field(tm.tm_mon.checked_add(1)?)?,
            field(tm.tm_mday)?,
            field(tm.tm_hour)?,
            field(tm.tm_min)?,
            field(tm.tm_sec)?,
        ],
    )?;
    Some(CaptureTime {
        local,
        offset: None,
        tz_assumed: true,
    })
}

fn gps_info(lat: f64, lon: f64, alt_m: Option<f64>) -> Option<GpsInfo> {
    let valid = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
    valid.then_some(GpsInfo { lat, lon, alt_m })
}

fn exif_gps(exif: &Tags) -> Option<GpsInfo> {
    let degrees = |tag, ref_tag, negative: &str| {
        let v = exif.number(tag, 0)? + exif.number(tag, 1)? / 60.0 + exif.number(tag, 2)? / 3600.0;
        Some(if exif.text(ref_tag, 1)? == negative {
            -v
        } else {
            v
        })
    };
    let alt = exif.number(Tag::GPSAltitude, 0).map(|a| {
        if exif.uint(Tag::GPSAltitudeRef) == Some(1) {
            -a
        } else {
            a
        }
    });
    gps_info(
        degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef, "S")?,
        degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef, "W")?,
        alt,
    )
}

fn libraw_gps(gps: &sys::libraw_gps_info_t) -> Option<GpsInfo> {
    if gps.gpsparsed == 0 {
        return None;
    }
    let degrees = |[d, m, s]: [f32; 3], r: c_char, negative: u8| {
        let v = f64::from(d) + f64::from(m) / 60.0 + f64::from(s) / 3600.0;
        if r.cast_unsigned() == negative { -v } else { v }
    };
    let alt = f64::from(gps.altitude);
    let alt = if gps.altref == 1 { -alt } else { alt };
    gps_info(
        degrees(gps.latitude, gps.latref, b'S'),
        degrees(gps.longitude, gps.longref, b'W'),
        alt.is_finite().then_some(alt),
    )
}

/// IPTC IIM from tag 33723, else from the Photoshop resource block 0x0404.
fn iptc(exif: &Tags, max_bytes: usize) -> Option<IptcInfo> {
    let bytes = |tag| -> Option<Vec<u8>> {
        match exif.value(tag)? {
            Value::Byte(v) | Value::Undefined(v, _) => Some(v.clone()),
            // Many writers type IPTC-NAA as LONG: restore the file's byte order.
            Value::Long(v) => {
                let le = exif.0?.little_endian();
                Some(
                    v.iter()
                        .flat_map(|x| if le { x.to_le_bytes() } else { x.to_be_bytes() })
                        .collect(),
                )
            }
            _ => None,
        }
    };
    let naa = bytes(TAG_IPTC_NAA);
    let irb = bytes(TAG_PHOTOSHOP);
    let data = naa
        .as_deref()
        .or_else(|| irb.as_deref().and_then(iptc_from_irb))?;
    let f = parse_iim(&data[..data.len().min(max_bytes)]);
    if f == IptcFields::default() {
        return None;
    }
    let field = |v: Option<String>, max| v.and_then(|s| cut(&s, max));
    Some(IptcInfo {
        caption: field(f.caption, 2000),
        keywords: f.keywords.iter().filter_map(|k| cut(k, 64)).collect(),
        city: field(f.city, 32),
        country: field(f.country, 64),
        creator: field(f.creator, 32),
    })
}

/// Walks `8BIM` blocks (id, padded Pascal name, u32 size, padded data) to resource 0x0404.
fn iptc_from_irb(mut data: &[u8]) -> Option<&[u8]> {
    loop {
        let rest = data.strip_prefix(b"8BIM")?;
        let id = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?);
        let name = usize::from(*rest.get(2)?);
        let rest = rest.get(2 + (name + 1).next_multiple_of(2)..)?;
        let size = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let body = rest.get(4..4usize.checked_add(size)?)?;
        if id == 0x0404 {
            return Some(body);
        }
        data = rest.get(4 + size + size % 2..)?;
    }
}

/// LibRaw leaves `0xffff` in the maker-note fields a file does not have.
fn fuji(f: &sys::libraw_fuji_info_t) -> Option<FujiInfo> {
    let dynamic_range = [f.DevelopmentDynamicRange, f.AutoDynamicRange]
        .into_iter()
        .find(|v| matches!(v, 100 | 200 | 400 | 800));
    // shortcut: colour simulations only (maker-note tag 0x1401); monochrome ones live in the
    // saturation tag. Verify against real RAF samples in T-P01-13.
    let film_simulation = match f.FilmMode {
        0x000 => Some("Provia"),
        0x200 | 0x400 => Some("Velvia"),
        0x100 | 0x110 | 0x120 | 0x130 | 0x300 => Some("Astia"),
        0x500 => Some("Pro Neg. Std"),
        0x501 => Some("Pro Neg. Hi"),
        0x600 => Some("Classic Chrome"),
        0x700 => Some("Eterna"),
        0x800 => Some("Classic Neg"),
        0x900 => Some("Eterna Bleach Bypass"),
        0xa00 => Some("Nostalgic Neg"),
        0xb00 => Some("Reala Ace"),
        _ => None,
    };
    (dynamic_range.is_some() || film_simulation.is_some()).then_some(FujiInfo {
        dynamic_range,
        film_simulation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iptc_is_found_in_photoshop_resources() {
        let mut irb = b"8BIM\x04\x0c\0\0\0\0\0\x01x\0".to_vec(); // unrelated block, odd size
        irb.extend_from_slice(b"8BIM\x04\x04\0\0\0\0\0\x03abc");
        assert_eq!(iptc_from_irb(&irb), Some(&b"abc"[..]));
        assert_eq!(iptc_from_irb(b"8BIM\x04\x04\0\0\xff\xff\xff\xff"), None);
    }

    /// JPEG whose EXIF holds a Panasonic maker note with one entry, `tag` = `name`, at TIFF offset 74.
    fn panasonic_jpeg(tag: u8, name: &[u8], declared: u32) -> Vec<u8> {
        let mut tiff = b"II*\0\x08\0\0\0".to_vec();
        // IFD0 (8..26): the EXIF IFD is at 26; EXIF IFD (26..44): a 30-byte maker note at 44.
        tiff.extend_from_slice(&[1, 0, 0x69, 0x87, 4, 0, 1, 0, 0, 0, 26, 0, 0, 0, 0, 0, 0, 0]);
        tiff.extend_from_slice(&[1, 0, 0x7c, 0x92, 7, 0, 30, 0, 0, 0, 44, 0, 0, 0, 0, 0, 0, 0]);
        tiff.extend_from_slice(b"Panasonic\0\0\0\x01\0");
        tiff.extend_from_slice(&[tag, 0, 2, 0]);
        tiff.extend_from_slice(&declared.to_le_bytes());
        tiff.extend_from_slice(&[74, 0, 0, 0, 0, 0, 0, 0]); // value offset, next IFD
        tiff.extend_from_slice(name);
        let len = u16::try_from(tiff.len() + 8).unwrap_or(u16::MAX);
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&len.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    // TC-UNIT-RAW-003: the Panasonic lens name is only in the maker note of the embedded JPEG.
    #[test]
    fn panasonic_lens_name_is_read_from_the_maker_note() {
        let name = b"LUMIX G 25/F1.7   \0";
        let lens = |tag, len| panasonic_jpeg_lens(&panasonic_jpeg(tag, name, len));
        assert_eq!(lens(0x51, 19).as_deref(), Some("LUMIX G 25/F1.7"));
        assert_eq!(lens(0x52, 19), None, "another tag");
        assert_eq!(lens(0x51, u32::MAX), None, "length past the end");
        assert_eq!(panasonic_jpeg_lens(b"\xff\xd8\xff\xd9"), None);
    }
}
