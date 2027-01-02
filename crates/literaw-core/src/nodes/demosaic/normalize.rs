//! SPEC-P03 T-P03-04 — N01 CPU normalize (REQ-P03-01, AC-P03-01, plan §3.1).

use super::pad::{Cfa, reflect_cfa};
use super::tile::{Roi, TileRect};
use rayon::prelude::*;
use thiserror::Error;

/// Lỗi đầu vào N01 CPU.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NormalizeError {
    #[error("unsupported cfa for mosaic normalize")]
    UnsupportedCfa,
    #[error("mosaic buffer too small: expected at least {expected}, got {got}")]
    BufferTooSmall { expected: usize, got: usize },
    #[error("invalid black_per_cfa length: expected {expected}, got {got}")]
    InvalidBlackLen { expected: usize, got: usize },
    #[error("roi out of image bounds")]
    RoiOutOfBounds,
}

/// shortcut: bản gọn của `RawImage` cho N01 CPU tới khi SPEC-P01 merge vào `literaw-core`.
#[derive(Debug, Clone, Copy)]
pub struct RawMosaic<'a> {
    pub mosaic: &'a [u16],
    pub width: u32,
    pub height: u32,
    pub cfa: &'a Cfa,
    /// Black theo vị trí CFA: len = period² (4 cho Bayer, 36 cho X-Trans).
    pub black_per_cfa: &'a [f32],
    pub white: f32,
    /// WB as-shot `[R, G, B]` chuẩn hóa G = 1.
    pub wb_ref: [f32; 3],
}

/// Mosaic đã chuẩn hóa (N01) — f32, stride = width; pad ảo qua `sample()`.
#[derive(Debug, Clone, Copy)]
pub struct NormMosaic<'a> {
    pub data: &'a [f32],
    pub width: u32,
    pub height: u32,
    pub cfa: &'a Cfa,
    pub wb_ref: [f32; 3],
}

impl NormMosaic<'_> {
    /// Đọc với phản xạ bảo toàn pha CFA (REQ-P03-10).
    #[must_use]
    pub fn sample(&self, x: i32, y: i32) -> f32 {
        let period = self.cfa.period_u32();
        let rx = reflect_cfa(x, self.width, period) as usize;
        let ry = reflect_cfa(y, self.height, period) as usize;
        self.data[ry * self.width as usize + rx]
    }
}

fn validate_and_ranges(raw: &RawMosaic<'_>) -> Result<(usize, [f32; 36]), NormalizeError> {
    if matches!(raw.cfa, Cfa::None) {
        return Err(NormalizeError::UnsupportedCfa);
    }
    let expected_px = (raw.width as usize).saturating_mul(raw.height as usize);
    if raw.mosaic.len() < expected_px {
        return Err(NormalizeError::BufferTooSmall {
            expected: expected_px,
            got: raw.mosaic.len(),
        });
    }
    let p = raw.cfa.period();
    let expected_black = p * p;
    if raw.black_per_cfa.len() != expected_black {
        return Err(NormalizeError::InvalidBlackLen {
            expected: expected_black,
            got: raw.black_per_cfa.len(),
        });
    }
    let mut ranges = [0.0f32; 36];
    for (dst, &b) in ranges.iter_mut().zip(raw.black_per_cfa.iter()) {
        let range = raw.white - b;
        *dst = if range > 0.0 && range.is_finite() {
            range
        } else {
            0.0
        };
    }
    Ok((p, ranges))
}

#[inline]
fn normalize_pixel(
    raw: &RawMosaic<'_>,
    period: usize,
    ranges: &[f32; 36],
    col: u32,
    row: u32,
) -> f32 {
    let val = raw.mosaic[(row as usize) * (raw.width as usize) + (col as usize)];
    let bi = ((row as usize) % period) * period + ((col as usize) % period);
    let range = ranges[bi];
    let norm = if range > 0.0 {
        ((f32::from(val) - raw.black_per_cfa[bi]) / range).max(0.0)
    } else {
        0.0
    };
    let chan = usize::from(raw.cfa.color_at(row, col));
    norm * raw.wb_ref[chan]
}

/// N01 CPU (REQ-P03-01, plan §3.1):
/// `m(x, y) = max(0, (v(x, y) - black[i]) / (white - black[i])) * wb_ref[c]`
/// với `i = (y % P) * P + (x % P)`. Không clip trên.
///
/// # Errors
/// Trả về `NormalizeError` nếu `cfa == Cfa::None`, buffer mosaic quá nhỏ,
/// độ dài `black_per_cfa` không khớp `period²`, hoặc `roi` vượt kích thước ảnh.
pub fn normalize_cpu(raw: &RawMosaic<'_>, roi: Roi) -> Result<Vec<f32>, NormalizeError> {
    let (period, ranges) = validate_and_ranges(raw)?;
    let x_end = roi
        .x
        .checked_add(roi.w)
        .ok_or(NormalizeError::RoiOutOfBounds)?;
    let y_end = roi
        .y
        .checked_add(roi.h)
        .ok_or(NormalizeError::RoiOutOfBounds)?;
    if x_end > raw.width || y_end > raw.height {
        return Err(NormalizeError::RoiOutOfBounds);
    }

    let w = roi.w as usize;
    let h = roi.h as usize;
    let mut out = vec![0.0_f32; w.saturating_mul(h)];
    if w > 0 {
        out.par_chunks_mut(w).enumerate().for_each(|(dy, dst)| {
            let row = roi.y + u32::try_from(dy).unwrap_or(0);
            for (dx, slot) in dst.iter_mut().enumerate() {
                let col = roi.x + u32::try_from(dx).unwrap_or(0);
                *slot = normalize_pixel(raw, period, &ranges, col, row);
            }
        });
    }
    Ok(out)
}

/// N01 CPU cho một `TileRect` đầy đủ kích thước `padded_extent()` (gồm cả pad ảo phản xạ CFA).
///
/// # Errors
/// Trả về `NormalizeError` nếu đầu vào không hợp lệ hoặc ảnh có kích thước bằng 0.
pub fn normalize_tile_cpu(
    raw: &RawMosaic<'_>,
    tile: &TileRect,
) -> Result<Vec<f32>, NormalizeError> {
    let (period, ranges) = validate_and_ranges(raw)?;
    if raw.width == 0 || raw.height == 0 {
        return Err(NormalizeError::RoiOutOfBounds);
    }
    let [tw, th] = tile.padded_extent();
    let [ox, oy] = tile.tile_origin();
    let period_u32 = raw.cfa.period_u32();
    let rx_lut: Vec<u32> = (0..tw)
        .map(|tx| reflect_cfa(ox + tx.cast_signed(), raw.width, period_u32))
        .collect();

    let mut out = Vec::with_capacity((tw as usize).saturating_mul(th as usize));
    for ty in 0..th {
        let ry = reflect_cfa(oy + ty.cast_signed(), raw.height, period_u32);
        for &rx in &rx_lut {
            out.push(normalize_pixel(raw, period, &ranges, rx, ry));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::demosaic::tile::TilePlan;

    const RGGB: Cfa = Cfa::Bayer([[0, 1], [1, 2]]);
    const XTRANS: Cfa = Cfa::XTrans([
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ]);

    fn ulp_diff(a: f32, b: f32) -> u32 {
        if a.to_bits() == b.to_bits() {
            return 0;
        }
        assert!(a.is_finite() && b.is_finite() && a.is_sign_positive() == b.is_sign_positive());
        a.to_bits().abs_diff(b.to_bits())
    }

    fn verify_normalize_64x64(mosaic: &[u16], cfa: &Cfa, black_per_cfa: &[f32]) {
        let width = 64u32;
        let height = 64u32;
        let white = 16383.0f32;
        let wb_ref = [2.15f32, 1.0, 1.62];
        let period = cfa.period_u32();
        let raw = RawMosaic {
            mosaic,
            width,
            height,
            cfa,
            black_per_cfa,
            white,
            wb_ref,
        };
        let out = normalize_cpu(
            &raw,
            Roi {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
        )
        .unwrap();
        assert_eq!(out.len(), (width * height) as usize);
        for row in 0..height {
            for col in 0..width {
                let idx = (row * width + col) as usize;
                let val = f32::from(mosaic[idx]);
                let bi = ((row % period) * period + (col % period)) as usize;
                let blk = black_per_cfa[bi];
                let chan = usize::from(cfa.color_at(row, col));
                let expected = ((val - blk) / (white - blk)).max(0.0) * wb_ref[chan];
                let got = out[idx];
                if val < blk {
                    assert_eq!(
                        got.to_bits(),
                        0.0f32.to_bits(),
                        "v<black must clamp to 0 at ({col},{row})"
                    );
                } else {
                    assert!(
                        ulp_diff(got, expected) <= 1,
                        "mismatch at ({col},{row}): got={got} expected={expected} ulp={}",
                        ulp_diff(got, expected)
                    );
                }
                if mosaic[idx] == 16383 {
                    assert!(ulp_diff(got, wb_ref[chan]) <= 1);
                }
                if mosaic[idx] > 16383 {
                    assert!(
                        got > wb_ref[chan],
                        "values > white must not be upper-clipped"
                    );
                }
            }
        }
    }

    // TC-UNIT-DEMOS-001: 64×64 Bayer (4 mức black) + X-Trans (36 mức black), white=16383,
    // sai số <= 1 ulp f32, v < black -> 0, v == white -> wb_ref[c], v > white không kẹp trên.
    #[test]
    fn normalize_bayer_and_xtrans_64x64() {
        let mut mosaic = vec![0u16; 64 * 64];
        for row in 0..64u32 {
            for col in 0..64u32 {
                let idx = (row * 64 + col) as usize;
                mosaic[idx] = match idx % 7 {
                    0 => 0,
                    1 => 500,
                    2 => 1024,
                    3 => 8192,
                    4 => 16383,
                    5 => 20000, // > white: không clip trên
                    _ => u16::try_from((col * 257 + row * 131) % 16384).unwrap(),
                };
            }
        }

        let black_bayer = [512.0f32, 520.0, 528.0, 536.0];
        verify_normalize_64x64(&mosaic, &RGGB, &black_bayer);

        let black_xtrans: Vec<f32> = (0u16..36).map(|i| 1000.0 + f32::from(i) * 3.5).collect();
        verify_normalize_64x64(&mosaic, &XTRANS, &black_xtrans);
    }

    // TC-UNIT-DEMOS-001: không sinh NaN/Inf khi white <= black và kiểm lỗi đầu vào
    #[test]
    fn normalize_guards_and_errors() {
        let mosaic = [1000u16; 16];
        let raw_degenerate = RawMosaic {
            mosaic: &mosaic,
            width: 4,
            height: 4,
            cfa: &RGGB,
            black_per_cfa: &[1000.0, 1200.0, 1000.0, 1000.0],
            white: 1000.0,
            wb_ref: [2.0, 1.0, 1.5],
        };
        let out = normalize_cpu(
            &raw_degenerate,
            Roi {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
        )
        .unwrap();
        assert!(
            out.iter()
                .all(|v| v.is_finite() && v.to_bits() == 0.0f32.to_bits())
        );

        let raw_none = RawMosaic {
            cfa: &Cfa::None,
            ..raw_degenerate
        };
        assert_eq!(
            normalize_cpu(
                &raw_none,
                Roi {
                    x: 0,
                    y: 0,
                    w: 4,
                    h: 4,
                },
            ),
            Err(NormalizeError::UnsupportedCfa)
        );
    }

    // TC-UNIT-DEMOS-001 + TC-UNIT-DEMOS-003: normalize_tile_cpu khớp NormMosaic::sample tại biên ảo
    #[test]
    fn normalize_tile_matches_norm_mosaic_sample() {
        let width = 24u32;
        let height = 24u32;
        let mosaic: Vec<u16> = (0..(width * height))
            .map(|i| u16::try_from(1000 + i * 17).unwrap())
            .collect();
        let black: Vec<f32> = (0u16..36).map(|i| 500.0 + f32::from(i)).collect();
        let raw = RawMosaic {
            mosaic: &mosaic,
            width,
            height,
            cfa: &XTRANS,
            black_per_cfa: &black,
            white: 16383.0,
            wb_ref: [1.9, 1.0, 1.4],
        };
        let full = normalize_cpu(
            &raw,
            Roi {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
        )
        .unwrap();
        let nm = NormMosaic {
            data: &full,
            width,
            height,
            cfa: &XTRANS,
            wb_ref: raw.wb_ref,
        };
        let plan = TilePlan::new(
            width,
            height,
            Roi {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
            12,
            6,
            &XTRANS,
        );
        for t in &plan.tiles {
            let tile_buf = normalize_tile_cpu(&raw, t).unwrap();
            let [tw, th] = t.padded_extent();
            let [ox, oy] = t.tile_origin();
            assert_eq!(tile_buf.len(), (tw * th) as usize);
            for ty in 0..th {
                for tx in 0..tw {
                    let gx = ox + tx.cast_signed();
                    let gy = oy + ty.cast_signed();
                    assert_eq!(
                        tile_buf[(ty * tw + tx) as usize].to_bits(),
                        nm.sample(gx, gy).to_bits(),
                        "tile mismatch at global ({gx},{gy})"
                    );
                }
            }
        }
    }
}
