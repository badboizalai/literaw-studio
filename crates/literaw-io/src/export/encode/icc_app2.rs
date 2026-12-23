//! JPEG marker segments: APP1 EXIF/XMP and APP2 ICC (REQ-P12-08, metadata-mapping §3).

/// Payload limit of a segment: the 16-bit length counts itself.
const MAX_PAYLOAD: usize = 65_533;
const ICC_ID: &[u8] = b"ICC_PROFILE\0";
/// Profile bytes per APP2 segment, after the identifier and the two counters.
const ICC_CHUNK: usize = MAX_PAYLOAD - ICC_ID.len() - 2;
const EXIF_ID: &[u8] = b"Exif\0\0";
const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// APP1 Exif, APP1 XMP and APP2 ICC, in file order. `None` if the profile needs more than
/// 255 segments.
pub(super) fn app_segments(exif: Option<&[u8]>, xmp: Option<&[u8]>, icc: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for (id, data) in [(EXIF_ID, exif), (XMP_ID, xmp)] {
        // shortcut: a packet over one segment is left out (no ExtendedXMP); add it if real
        // source creator/rights strings ever get near 64 KB.
        if let Some(data) = data.filter(|d| id.len() + d.len() <= MAX_PAYLOAD) {
            push(&mut out, 0xE1, &[id, data]);
        }
    }
    let count = u8::try_from(icc.len().div_ceil(ICC_CHUNK)).ok()?;
    for (seq, chunk) in (1..=count).zip(icc.chunks(ICC_CHUNK)) {
        push(&mut out, 0xE2, &[ICC_ID, &[seq, count], chunk]);
    }
    Some(out)
}

/// Callers keep the parts within [`MAX_PAYLOAD`].
#[allow(clippy::cast_possible_truncation)]
fn push(out: &mut Vec<u8>, marker: u8, parts: &[&[u8]]) {
    let len = 2 + parts.iter().map(|p| p.len()).sum::<usize>();
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    for part in parts {
        out.extend_from_slice(part);
    }
}
