//! Lightroom `xmp:Rating` / `xmp:Label`, read-only (REQ-U02-14).
//!
//! Sidecar `<stem>.xmp` wins over the XMP packet embedded in the image. Nothing is
//! ever written. A DOCTYPE or malformed XML drops the whole packet (no DTD loading).

use std::fs;
use std::io;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::sidecar::ColorLabel;

const PACKET_START: &[u8] = b"<x:xmpmeta";
const PACKET_END: &[u8] = b"</x:xmpmeta>";
const DOCTYPE: &[u8] = b"<!DOCTYPE";

/// Rating and label from Lightroom; `rating` is -1 (reject) or 0..=5.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XmpMeta {
    pub rating: Option<i8>,
    pub label: Option<ColorLabel>,
}

#[derive(Debug, thiserror::Error)]
pub enum XmpMetaError {
    #[error("không đọc được ảnh hoặc sidecar XMP: {0}")]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy)]
enum Field {
    Rating,
    Label,
}

impl Field {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "Rating" => Some(Self::Rating),
            "Label" => Some(Self::Label),
            _ => None,
        }
    }
}

/// Reads `<stem>.xmp` beside the image if present, else the packet embedded in the image.
///
/// # Errors
/// I/O failure reading the image or an existing sidecar (a missing sidecar is not an error).
pub fn read_xmp_meta(image: &Path) -> Result<XmpMeta, XmpMetaError> {
    match fs::read(image.with_extension("xmp")) {
        Ok(sidecar) => return Ok(parse_xmp(&sidecar)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    // shortcut: reads the whole image to find the embedded packet, upgrade to a streaming scan for large RAWs.
    Ok(parse_xmp(&fs::read(image)?))
}

/// Parses an XMP packet, or the one embedded in `data`. Never fails; bad input gives the default.
#[must_use]
pub fn parse_xmp(data: &[u8]) -> XmpMeta {
    // DOCTYPE may sit outside the packet slice, so check the whole input.
    if data.windows(DOCTYPE.len()).any(|w| w == DOCTYPE) {
        return XmpMeta::default();
    }
    let packet = find_packet(data).unwrap_or(data);
    scan(packet).unwrap_or_default()
}

fn find_packet(data: &[u8]) -> Option<&[u8]> {
    let start = data
        .windows(PACKET_START.len())
        .position(|w| w == PACKET_START)?;
    let end = data[start..]
        .windows(PACKET_END.len())
        .position(|w| w == PACKET_END)?;
    Some(&data[start..start + end + PACKET_END.len()])
}

/// `None` = drop everything (DOCTYPE, bad XML, not UTF-8).
fn scan(data: &[u8]) -> Option<XmpMeta> {
    let mut reader = Reader::from_str(std::str::from_utf8(data).ok()?);
    let mut out = XmpMeta::default();
    let mut target: Option<Field> = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => {
                take_attrs(&e, &mut out)?;
                target = Field::from_name(local(e.name().into_inner()));
            }
            Event::Empty(e) => take_attrs(&e, &mut out)?,
            Event::Text(t) => {
                if let Some(f) = target {
                    put(&mut out, f, &t);
                }
            }
            Event::End(_) => target = None,
            Event::DocType(_) => return None,
            Event::Eof => break,
            Event::Decl(_)
            | Event::PI(_)
            | Event::Comment(_)
            | Event::CData(_)
            | Event::GeneralRef(_) => {}
        }
    }
    Some(out)
}

/// Drops the `xmp:` prefix: `xmp:Rating` → `Rating`.
fn local(qname: &str) -> &str {
    qname.rsplit(':').next().unwrap_or(qname)
}

/// `xmp:Rating="4"` attributes on the RDF description element.
fn take_attrs(e: &BytesStart<'_>, out: &mut XmpMeta) -> Option<()> {
    for a in e.attributes() {
        let a = a.ok()?;
        if let Some(f) = Field::from_name(local(a.key.into_inner())) {
            let value = quick_xml::escape::unescape(&a.value).ok()?;
            put(out, f, &value);
        }
    }
    Some(())
}

/// First valid value wins.
fn put(out: &mut XmpMeta, field: Field, raw: &str) {
    let v = raw.trim();
    match field {
        Field::Rating => {
            if out.rating.is_none() {
                out.rating = v.parse::<i8>().ok().filter(|r| (-1..=5).contains(r));
            }
        }
        Field::Label => {
            if out.label.is_none() {
                out.label = label_of(v);
            }
        }
    }
}

/// Lightroom's five colour names; anything else is no label.
fn label_of(name: &str) -> Option<ColorLabel> {
    match name.to_ascii_lowercase().as_str() {
        "red" => Some(ColorLabel::Red),
        "yellow" => Some(ColorLabel::Yellow),
        "green" => Some(ColorLabel::Green),
        "blue" => Some(ColorLabel::Blue),
        "purple" => Some(ColorLabel::Purple),
        _ => None,
    }
}
