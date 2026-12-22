//! Resource limits checked before LibRaw allocates (SPEC-P01 T-P01-06, REQ-P01-10).
//!
//! Call [`check_header`] on the file bytes, then [`check_dimensions`] on the sizes reported by
//! `open_buffer` and before `unpack`. The time limit lives in `LibRawHandle`'s progress callback.

use crate::source::{DecodeLimits, RawError};

/// Fixed decoder overhead in the memory estimate (plan §2.6).
const OVERHEAD_BYTES: u64 = 64 << 20;

/// IFDs visited per file; also ends `next IFD` loops.
const MAX_IFDS: usize = 64;

impl DecodeLimits {
    /// Default limits with the memory budget `min(2 GiB, 0.4 · RAM)`.
    #[must_use]
    pub fn for_total_ram(ram_bytes: u64) -> Self {
        let d = Self::default();
        let share_mb = (ram_bytes >> 20).saturating_mul(2) / 5;
        Self {
            max_mem_mb: u32::try_from(share_mb).map_or(d.max_mem_mb, |mb| mb.min(d.max_mem_mb)),
            ..d
        }
    }
}

/// Checks the raw and active `(width, height)` against the pixel, edge and memory limits.
/// The estimate is LibRaw's mosaic + the active-area copy (2 bytes per pixel each) + 64 MiB.
///
/// # Errors
/// `Limit{pixels|edge|memory}`.
pub fn check_dimensions(
    raw: (u32, u32),
    active: (u32, u32),
    limits: &DecodeLimits,
) -> Result<(), RawError> {
    let pixels = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    let kind = if pixels(raw).max(pixels(active)) > limits.max_pixels {
        "pixels"
    } else if [raw.0, raw.1, active.0, active.1]
        .into_iter()
        .any(|e| e > limits.max_edge)
    {
        "edge"
    } else if pixels(raw)
        .saturating_add(pixels(active))
        .saturating_mul(2)
        .saturating_add(OVERHEAD_BYTES)
        > u64::from(limits.max_mem_mb) << 20
    {
        "memory"
    } else {
        return Ok(());
    };
    Err(RawError::Limit { kind })
}

/// Applies [`check_dimensions`] to the sizes declared in a TIFF-based file (DNG, ARW, NEF, ...).
/// LibRaw keeps sizes in `u16`, so a 100 000 px file never reaches it as such. Other containers
/// and damaged headers pass: the decoder rejects those itself.
///
/// # Errors
/// `Limit{pixels|edge|memory}`.
pub fn check_header(buf: &[u8], limits: &DecodeLimits) -> Result<(), RawError> {
    let big = match buf.get(..4) {
        Some(b"II*\0") => false,
        Some(b"MM\0*") => true,
        _ => return Ok(()),
    };
    let tiff = Tiff { buf, big };
    let mut pending: Vec<usize> = tiff.u32(4).into_iter().collect();
    // Breadth-first, so a looping `next IFD` cannot starve the SubIFDs.
    for visit in 0..MAX_IFDS {
        let Some(&ifd) = pending.get(visit) else {
            break;
        };
        let Some(count) = tiff.u16(ifd) else { continue };
        let (mut width, mut height) = (0, 0);
        for i in 0..usize::from(count) {
            let at = ifd.saturating_add(2 + i * 12);
            let (Some(tag), Some(ty), Some(n)) = (
                tiff.u16(at),
                tiff.u16(at.saturating_add(2)),
                tiff.u32(at.saturating_add(4)),
            ) else {
                break;
            };
            let value_at = at.saturating_add(8);
            // SHORT is left-aligned in the value field, everything else here is LONG.
            let value = if ty == 3 {
                tiff.u16(value_at).map(usize::from)
            } else {
                tiff.u32(value_at)
            };
            let Some(value) = value else { break };
            match tag {
                256 => width = u32::try_from(value).unwrap_or(u32::MAX),
                257 => height = u32::try_from(value).unwrap_or(u32::MAX),
                // SubIFDs: one offset inline, several behind a pointer.
                330 if pending.len() >= MAX_IFDS => {}
                330 if n == 1 => pending.push(value),
                330 => pending.extend(
                    (0..n.min(MAX_IFDS)).filter_map(|k| tiff.u32(value.saturating_add(k * 4))),
                ),
                _ => {}
            }
        }
        check_dimensions((width, height), (width, height), limits)?;
        let next_at = ifd.saturating_add(2 + usize::from(count) * 12);
        pending.extend(tiff.u32(next_at).filter(|&next| next != 0));
    }
    Ok(())
}

/// Bounds-checked reads of a TIFF byte buffer.
struct Tiff<'a> {
    buf: &'a [u8],
    big: bool,
}

impl Tiff<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.buf.get(at..)?.first_chunk().copied()
    }

    fn u16(&self, at: usize) -> Option<u16> {
        let read = if self.big {
            u16::from_be_bytes
        } else {
            u16::from_le_bytes
        };
        self.bytes(at).map(read)
    }

    fn u32(&self, at: usize) -> Option<usize> {
        let read = if self.big {
            u32::from_be_bytes
        } else {
            u32::from_le_bytes
        };
        usize::try_from(self.bytes(at).map(read)?).ok()
    }
}
