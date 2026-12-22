//! Embedded JPEG preview: pick from LibRaw `thumbs_list` and copy the original bytes, without
//! decoding the mosaic (SPEC-P01 T-P01-08, REQ-P01-04/05, plan §2.4).

use std::cmp::Reverse;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use crate::handle::LibRawHandle;
use crate::orientation::flip_to_exif;
use crate::source::{DecodeLimits, RawError, RawSource};

/// A camera-made preview (`contracts/raw_types.rs`).
#[derive(Debug, Clone)]
pub struct EmbeddedPreview {
    /// Original JPEG bytes.
    pub jpeg: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    /// EXIF orientation to apply on display.
    pub orientation: u8,
    pub reencoded: bool,
}

/// The largest JPEG preview whose long edge is `<= max_edge`, else the largest one.
/// `Ok(None)` when the file has no usable JPEG preview.
///
/// shortcut: bitmap previews give `None` until T-P01-09 encodes them.
/// shortcut: no per-brand orientation exceptions; add them once real portrait samples exist.
///
/// # Errors
/// [`RawError`] when the file itself cannot be opened by LibRaw, on time limit or OOM.
pub fn embedded_preview(
    src: &RawSource,
    max_edge: u32,
    limits: &DecodeLimits,
) -> Result<Option<EmbeddedPreview>, RawError> {
    let bytes = src.as_bytes();
    let mut handle = LibRawHandle::new(limits, CancellationToken::new())?;
    handle.open_buffer(bytes)?;
    let orientation = flip_to_exif(handle.data().sizes.flip).unwrap_or(1);

    // Dimensions come from each JPEG's own header: `thumbs_list` has 0×0 for some formats (CR3).
    let list = &handle.data().thumbs_list;
    let count = usize::try_from(list.thumbcount).unwrap_or(0);
    let mut candidates: Vec<(i32, u32, u32)> = (0i32..)
        .zip(list.thumblist.iter().take(count))
        .filter_map(|(idx, item)| {
            let start = usize::try_from(item.toffset).ok()?;
            let jpeg = bytes.get(start..start.checked_add(item.tlength as usize)?)?;
            let (w, h) = jpeg_size(jpeg)?;
            Some((idx, w, h))
        })
        .collect();
    candidates.sort_by_key(|&(_, w, h)| {
        let long = w.max(h);
        Reverse((long <= max_edge, long))
    });

    for (idx, width, height) in candidates {
        match handle.unpack_thumb(idx) {
            Ok(Some(jpeg)) => {
                return Ok(Some(EmbeddedPreview {
                    jpeg: Arc::from(jpeg),
                    width,
                    height,
                    orientation,
                    reencoded: false,
                }));
            }
            Ok(None) | Err(RawError::Corrupt { .. } | RawError::Truncated) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

/// `(width, height)` of a complete displayable JPEG (baseline/extended/progressive). The first
/// two bytes are not checked: some cameras damage them and LibRaw restores them.
fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    let mut pos = 2;
    loop {
        let &[0xFF, marker, hi, lo] = data.get(pos..pos + 4)? else {
            return None;
        };
        match marker {
            0xFF => pos += 1, // fill byte
            0xC0..=0xC2 => break,
            0xDA | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            _ => pos += 2 + usize::from(u16::from_be_bytes([hi, lo])),
        }
    }
    let s = data.get(pos + 5..pos + 9)?;
    let h = u32::from(u16::from_be_bytes([s[0], s[1]]));
    let w = u32::from(u16::from_be_bytes([s[2], s[3]]));
    // A truncated file has no end marker; search backwards since cameras may pad after it.
    let complete = data.windows(2).rev().any(|m| m == [0xFF, 0xD9]);
    (w > 0 && h > 0 && complete).then_some((w, h))
}
