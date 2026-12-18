//! SPEC-P03 T-P03-04 — N01 CPU normalize (REQ-P03-01, AC-P03-01, plan §3.1).

use super::pad::{Cfa, reflect_cfa};
use super::tile::{Roi, TileRect};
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
        let p = self.cfa.period() as u32;
        let rx = reflect_cfa(x, self.width, p) as usize;
        let ry = reflect_cfa(y, self.height, p) as usize;
        self.data[ry * self.width as usize + rx]
    }
}

/// N01 CPU (REQ-P03-01, plan §3.1):
/// `m(x, y) = max(0, (v(x, y) - black[i]) * inv_range[i]) * wb_ref[c]`
/// với `i = (y % P) * P + (x % P)`, `inv_range[i] = 1 / (white - black[i])`. Không clip trên.
pub fn normalize_cpu(raw: &RawMosaic<'_>, roi: Roi) -> Result<Vec<f32>, NormalizeError> {
    let _ = (raw, roi);
    todo!("T-P03-04: normalize_cpu")
}

/// N01 CPU cho một `TileRect` đầy đủ kích thước `padded_extent()` (gồm cả pad ảo phản xạ CFA).
pub fn normalize_tile_cpu(
    raw: &RawMosaic<'_>,
    tile: &TileRect,
) -> Result<Vec<f32>, NormalizeError> {
    let _ = (raw, tile);
    todo!("T-P03-04: normalize_tile_cpu")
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
        if a == b {
            return 0;
        }
        assert!(a.is_finite() && b.is_finite() && a.is_sign_positive() == b.is_sign_positive());
        a.to_bits().abs_diff(b.to_bits())
    }

    // TC-UNIT-DEMOS-001: 64×64 Bayer (4 mức black) + X-Trans (36 mức black), white=16383,
    // sai số <= 1 ulp f32, v < black -> 0, v == white -> wb_ref[c], v > white không kẹp trên.
    #[test]
    fn normalize_bayer_and_xtrans_64x64() {
        let w = 64u32;
        let h = 64u32;
        let white = 16383.0f32;
        let wb_ref = [2.15f32, 1.0, 1.62];

        // Tạo mosaic phủ đủ trường hợp: v < black, v == black, giá trị giữa, v == white, v > white
        let mut mosaic = vec![0u16; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                mosaic[idx] = match idx % 7 {
                    0 => 0,
                    1 => 500,
                    2 => 1024,
                    3 => 8192,
                    4 => 16383,
                    5 => 20000, // > white: không clip trên
                    _ => ((x * 257 + y * 131) % 16384) as u16,
                };
            }
        }

        // 1) Bayer: 4 mức black khác nhau
        let black_bayer = [512.0f32, 520.0, 528.0, 536.0];
        let raw_bayer = RawMosaic {
            mosaic: &mosaic,
            width: w,
            height: h,
            cfa: &RGGB,
            black_per_cfa: &black_bayer,
            white,
            wb_ref,
        };
        let out_bayer = normalize_cpu(&raw_bayer, Roi { x: 0, y: 0, w, h }).unwrap();
        assert_eq!(out_bayer.len(), (w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let v = f32::from(mosaic[idx]);
                let bi = ((y % 2) * 2 + (x % 2)) as usize;
                let b = black_bayer[bi];
                let c = usize::from(RGGB.color_at(y, x));
                let expected = ((v - b) / (white - b)).max(0.0) * wb_ref[c];
                let got = out_bayer[idx];
                if v < b {
                    assert_eq!(got, 0.0, "v<black must clamp to 0 at ({x},{y})");
                } else {
                    assert!(
                        ulp_diff(got, expected) <= 1,
                        "Bayer mismatch at ({x},{y}): got={got} expected={expected} ulp={}",
                        ulp_diff(got, expected)
                    );
                }
                if mosaic[idx] == 16383 {
                    assert!(ulp_diff(got, wb_ref[c]) <= 1);
                }
                if mosaic[idx] > 16383 {
                    assert!(got > wb_ref[c], "values > white must not be upper-clipped");
                }
            }
        }

        // 2) X-Trans: 36 mức black khác nhau
        let black_xtrans: Vec<f32> = (0..36).map(|i| 1000.0 + (i as f32) * 3.5).collect();
        let raw_xtrans = RawMosaic {
            mosaic: &mosaic,
            width: w,
            height: h,
            cfa: &XTRANS,
            black_per_cfa: &black_xtrans,
            white,
            wb_ref,
        };
        let out_xtrans = normalize_cpu(&raw_xtrans, Roi { x: 0, y: 0, w, h }).unwrap();
        assert_eq!(out_xtrans.len(), (w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let v = f32::from(mosaic[idx]);
                let bi = ((y % 6) * 6 + (x % 6)) as usize;
                let b = black_xtrans[bi];
                let c = usize::from(XTRANS.color_at(y, x));
                let expected = ((v - b) / (white - b)).max(0.0) * wb_ref[c];
                let got = out_xtrans[idx];
                if v < b {
                    assert_eq!(got, 0.0, "v<black must clamp to 0 at ({x},{y})");
                } else {
                    assert!(
                        ulp_diff(got, expected) <= 1,
                        "X-Trans mismatch at ({x},{y}): got={got} expected={expected}"
                    );
                }
            }
        }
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
        assert!(out.iter().all(|v| v.is_finite() && *v == 0.0));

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
                    h: 4
                }
            ),
            Err(NormalizeError::UnsupportedCfa)
        );
    }

    // TC-UNIT-DEMOS-001 + TC-UNIT-DEMOS-003: normalize_tile_cpu khớp NormMosaic::sample tại biên ảo
    #[test]
    fn normalize_tile_matches_norm_mosaic_sample() {
        let w = 24u32;
        let h = 24u32;
        let mosaic: Vec<u16> = (0..(w * h)).map(|i| (1000 + i * 17) as u16).collect();
        let black: Vec<f32> = (0..36).map(|i| 500.0 + i as f32).collect();
        let raw = RawMosaic {
            mosaic: &mosaic,
            width: w,
            height: h,
            cfa: &XTRANS,
            black_per_cfa: &black,
            white: 16383.0,
            wb_ref: [1.9, 1.0, 1.4],
        };
        let full = normalize_cpu(&raw, Roi { x: 0, y: 0, w, h }).unwrap();
        let nm = NormMosaic {
            data: &full,
            width: w,
            height: h,
            cfa: &XTRANS,
            wb_ref: raw.wb_ref,
        };
        let plan = TilePlan::new(w, h, Roi { x: 0, y: 0, w, h }, 12, 6, &XTRANS);
        for t in &plan.tiles {
            let tile_buf = normalize_tile_cpu(&raw, t).unwrap();
            let [tw, th] = t.padded_extent();
            let [ox, oy] = t.tile_origin();
            assert_eq!(tile_buf.len(), (tw * th) as usize);
            for ty in 0..th {
                for tx in 0..tw {
                    let gx = ox + tx as i32;
                    let gy = oy + ty as i32;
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
