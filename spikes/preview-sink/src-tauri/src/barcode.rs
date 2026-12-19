//! Deterministic `gen` barcode encoding/decoding and CPU reference frame generator.
//!
//! Layout follows `contracts/bench-scenarios.json`:
//! `barcode: { x: 0, y: 0, cell_px: 8, bits: 32 }` (each bit is an `8x8` black/white cell,
//! LSB-first, occupying `256x8` pixels at the top-left corner; note `plan.md` prose mentioned
//! `64x8`, whereas `bench-scenarios.json` specifies `cell_px=8, bits=32` = `256x8`).
//! A duplicate barcode is written along the bottom-left edge (`y = height - cell_px`) so
//! tearing across top and bottom halves of a frame is detectable in O(1).

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Barcode geometry in pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BarcodeConfig {
    /// Left X offset in pixels.
    pub x: u32,
    /// Top Y offset in pixels.
    pub y: u32,
    /// Width and height of each square bit cell in pixels.
    pub cell_px: u32,
    /// Number of bits encoded (up to 32).
    pub bits: u32,
}

impl Default for BarcodeConfig {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            cell_px: 8,
            bits: 32,
        }
    }
}

impl BarcodeConfig {
    /// Total pixel width of the barcode strip.
    #[must_use]
    pub const fn pixel_width(self) -> u32 {
        self.bits.saturating_mul(self.cell_px)
    }
}

/// Errors produced by barcode encoding or decoding.
#[derive(Debug, Error)]
pub enum BarcodeError {
    /// Invalid barcode configuration (`cell_px == 0` or `bits == 0` or `bits > 32`).
    #[error("invalid barcode config: cell_px={cell_px}, bits={bits}")]
    InvalidConfig { cell_px: u32, bits: u32 },
    /// Frame dimensions are too small to contain the configured barcode.
    #[error("barcode region ({req_w}x{req_h}) exceeds frame ({width}x{height})")]
    OutOfBounds {
        req_w: u32,
        req_h: u32,
        width: u32,
        height: u32,
    },
    /// Buffer stride or length is smaller than required for `(width, height)`.
    #[error(
        "buffer too small: len={len}, need={need} (stride={stride}, width={width}, height={height})"
    )]
    BufferTooSmall {
        len: usize,
        need: usize,
        stride: u32,
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Copy)]
struct ImageLayout {
    width: u32,
    height: u32,
    stride: u32,
}

fn validate_bounds(
    buf_len: usize,
    layout: ImageLayout,
    origin: (u32, u32),
    cfg: BarcodeConfig,
) -> Result<(), BarcodeError> {
    if cfg.cell_px == 0 || cfg.bits == 0 || cfg.bits > 32 {
        return Err(BarcodeError::InvalidConfig {
            cell_px: cfg.cell_px,
            bits: cfg.bits,
        });
    }
    let req_w = origin.0.saturating_add(cfg.pixel_width());
    let req_h = origin.1.saturating_add(cfg.cell_px);
    if req_w > layout.width || req_h > layout.height {
        return Err(BarcodeError::OutOfBounds {
            req_w,
            req_h,
            width: layout.width,
            height: layout.height,
        });
    }
    let min_stride = layout.width.saturating_mul(4);
    let need = usize::try_from(layout.stride)
        .unwrap_or(usize::MAX)
        .saturating_mul(usize::try_from(layout.height).unwrap_or(usize::MAX));
    if layout.stride < min_stride || buf_len < need {
        return Err(BarcodeError::BufferTooSmall {
            len: buf_len,
            need,
            stride: layout.stride,
            width: layout.width,
            height: layout.height,
        });
    }
    Ok(())
}

/// Encodes `frame_gen` into an RGBA8 buffer at `(cfg.x, cfg.y)`.
///
/// # Errors
/// Returns [`BarcodeError`] if the configuration or buffer dimensions are invalid.
pub fn encode_barcode_rgba(
    buf: &mut [u8],
    width: u32,
    height: u32,
    stride: u32,
    frame_gen: u32,
    cfg: BarcodeConfig,
) -> Result<(), BarcodeError> {
    encode_barcode_at(
        buf,
        ImageLayout {
            width,
            height,
            stride,
        },
        (cfg.x, cfg.y),
        frame_gen,
        cfg,
    )
}

fn encode_barcode_at(
    buf: &mut [u8],
    layout: ImageLayout,
    origin: (u32, u32),
    frame_gen: u32,
    cfg: BarcodeConfig,
) -> Result<(), BarcodeError> {
    validate_bounds(buf.len(), layout, origin, cfg)?;
    let stride_usize = layout.stride as usize;

    for bit_idx in 0..cfg.bits {
        let bit = (frame_gen >> bit_idx) & 1;
        let val = if bit != 0 { 255_u8 } else { 0_u8 };
        let cell_x0 = origin.0 + bit_idx * cfg.cell_px;
        for dy in 0..cfg.cell_px {
            let row_offset = (origin.1 + dy) as usize * stride_usize;
            for dx in 0..cfg.cell_px {
                let px_offset = row_offset + (cell_x0 + dx) as usize * 4;
                buf[px_offset] = val;
                buf[px_offset + 1] = val;
                buf[px_offset + 2] = val;
                buf[px_offset + 3] = 255;
            }
        }
    }
    Ok(())
}

/// Decodes `frame_gen` from the top-left barcode at `(cfg.x, cfg.y)` in an RGBA8 buffer.
///
/// Uses mean cell luminance (`>= 128`) so decoding works for both bit-exact sinks (B/C1/C3)
/// and lossy JPEG (C2).
///
/// # Errors
/// Returns [`BarcodeError`] if the configuration or buffer dimensions are invalid.
pub fn decode_barcode_rgba(
    buf: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    cfg: BarcodeConfig,
) -> Result<u32, BarcodeError> {
    decode_barcode_at(
        buf,
        ImageLayout {
            width,
            height,
            stride,
        },
        (cfg.x, cfg.y),
        cfg,
    )
}

/// Decodes the duplicate bottom-left tear-detection barcode at `(cfg.x, height - cfg.cell_px)`.
///
/// # Errors
/// Returns [`BarcodeError`] if the frame is too small for a bottom barcode.
pub fn decode_barcode_bottom_rgba(
    buf: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    cfg: BarcodeConfig,
) -> Result<u32, BarcodeError> {
    let origin_y = height
        .checked_sub(cfg.cell_px)
        .ok_or(BarcodeError::OutOfBounds {
            req_w: cfg.x.saturating_add(cfg.pixel_width()),
            req_h: cfg.cell_px,
            width,
            height,
        })?;
    decode_barcode_at(
        buf,
        ImageLayout {
            width,
            height,
            stride,
        },
        (cfg.x, origin_y),
        cfg,
    )
}

fn decode_barcode_at(
    buf: &[u8],
    layout: ImageLayout,
    origin: (u32, u32),
    cfg: BarcodeConfig,
) -> Result<u32, BarcodeError> {
    validate_bounds(buf.len(), layout, origin, cfg)?;
    let stride_usize = layout.stride as usize;
    let cell_pixels = u64::from(cfg.cell_px) * u64::from(cfg.cell_px);
    let threshold = cell_pixels * 128 * 3;
    let mut result = 0_u32;

    for bit_idx in 0..cfg.bits {
        let cell_x0 = origin.0 + bit_idx * cfg.cell_px;
        let mut rgb_sum = 0_u64;
        for dy in 0..cfg.cell_px {
            let row_offset = (origin.1 + dy) as usize * stride_usize;
            for dx in 0..cfg.cell_px {
                let px_offset = row_offset + (cell_x0 + dx) as usize * 4;
                rgb_sum += u64::from(buf[px_offset])
                    + u64::from(buf[px_offset + 1])
                    + u64::from(buf[px_offset + 2]);
            }
        }
        if rgb_sum >= threshold {
            result |= 1_u32 << bit_idx;
        }
    }
    Ok(result)
}

/// Computes one RGBA8 pixel of the synthetic pattern, matching `shaders/pattern.wgsl` bit-for-bit.
#[must_use]
pub fn pattern_pixel(
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    frame_gen: u32,
    cfg: BarcodeConfig,
) -> [u8; 4] {
    let cell = cfg.cell_px.max(1);
    let bx_end = cfg.x.saturating_add(cfg.bits.saturating_mul(cell));
    let in_top = x >= cfg.x && x < bx_end && y >= cfg.y && y < cfg.y.saturating_add(cell);
    let has_bottom = height >= cell.saturating_mul(2);
    let in_bottom = has_bottom && x >= cfg.x && x < bx_end && y >= height - cell && y < height;

    if in_top || in_bottom {
        let bit_idx = (x - cfg.x) / cell;
        let bit = (frame_gen >> (bit_idx & 31)) & 1;
        let v = if bit != 0 { 255 } else { 0 };
        return [v, v, v, 255];
    }

    if x.wrapping_add(frame_gen & 63).is_multiple_of(64) || y.is_multiple_of(64) {
        return [224, 224, 224, 255];
    }

    let w_safe = width.max(1);
    let h_safe = height.max(1);
    let red = (x.wrapping_mul(255) / w_safe).wrapping_add(frame_gen.wrapping_mul(3)) & 255;
    let green = (y.wrapping_mul(255) / h_safe).wrapping_add(frame_gen.wrapping_mul(5)) & 255;
    let blue = (x ^ y).wrapping_add(frame_gen.wrapping_mul(7)) & 255;
    #[allow(clippy::cast_possible_truncation)]
    [red as u8, green as u8, blue as u8, 255]
}

/// Generates a tightly-packed RGBA8 CPU reference frame identical to the GPU shader output.
#[must_use]
pub fn render_reference_pattern_cpu(
    width: u32,
    height: u32,
    frame_gen: u32,
    cfg: BarcodeConfig,
) -> Vec<u8> {
    let mut out = vec![0_u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        let row_start = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let px = pattern_pixel(x, y, width, height, frame_gen, cfg);
            let off = row_start + (x as usize) * 4;
            out[off..off + 4].copy_from_slice(&px);
        }
    }
    out
}

/// Computes a deterministic 64-bit FNV-1a checksum over the top-left `(region_w x region_h)` pixels.
#[must_use]
pub fn checksum_region_fnv1a(buf: &[u8], stride: u32, region_w: u32, region_h: u32) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = FNV_OFFSET;
    let row_bytes = (region_w as usize) * 4;
    let stride_usize = stride as usize;
    for y in 0..region_h as usize {
        let start = y * stride_usize;
        let end = start + row_bytes;
        if let Some(slice) = buf.get(start..end) {
            for &byte in slice {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(FNV_PRIME);
            }
        }
    }
    hash
}
