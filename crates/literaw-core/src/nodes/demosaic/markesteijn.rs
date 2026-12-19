//! SPEC-P03 T-P03-10 — Markesteijn X-Trans: bảng `xtrans_tables` + M1 CPU reference (plan §3.4).
//! Clean-room: cài đặt chỉ từ plan §3.4 (Markesteijn 2012 ý tưởng; khung AHD Hirakawa & Parks 2005).

use super::normalize::NormMosaic;
use bytemuck::{Pod, Zeroable};
use thiserror::Error;

/// Số hướng tối đa trong bảng (M3 = 8) — stride cố định của `taps`.
pub const MAX_DIRS: usize = 8;
/// Số tap mỗi (pha, hướng).
pub const TAPS_PER_DIR: usize = 6;
/// Hướng M1 `(dx, dy)`: H, V, D1 (↘), D2 (↗).
pub const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
/// Halo M1 (plan §3.4, 02_PIPELINE §3.2).
pub const HALO_M1: u32 = 12;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum XtransError {
    #[error("cfa is not a valid X-Trans 6x6 pattern")]
    InvalidPattern,
    #[error("unsupported Markesteijn passes: {0}")]
    UnsupportedPasses(u8),
}

/// Một tap của giả thuyết green: `Ĝ_d(p) = Σ w · m(p + (dx, dy))` (khớp `XtransTap` WGSL, 16 B).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct XtransTap {
    pub dx: i32,
    pub dy: i32,
    pub w: f32,
    /// Bước `s_d` tới mẫu cùng màu gần nhất theo hướng (cả hai phía); 0 tại pixel green.
    pub same_color_step: i32,
}

/// Bảng X-Trans sinh từ ma trận CFA — `taps[(phase·MAX_DIRS + dir)·TAPS_PER_DIR + k]`,
/// `phase = (y mod 6)·6 + (x mod 6)`.
#[derive(Debug, Clone, PartialEq)]
pub struct XtransTables {
    pub taps: Vec<XtransTap>,
    pub n_dirs: u32,
    /// Pha `(py, px)` của khối 3×3 có đúng 5G/2R/2B (half-size, plan §3.6).
    pub halfsize_phase: (u8, u8),
}

impl XtransTables {
    /// Các tap của pha `(py, px)` (0..6) và hướng `dir`.
    #[must_use]
    pub fn dir_taps(&self, py: usize, px: usize, dir: usize) -> &[XtransTap] {
        let base = ((py * 6 + px) * MAX_DIRS + dir) * TAPS_PER_DIR;
        &self.taps[base..base + TAPS_PER_DIR]
    }
}

/// Sinh bảng offset/trọng số cho 36 pha (plan §3.4 bước 2).
///
/// # Errors
/// `InvalidPattern` nếu ma trận không phải X-Trans hợp lệ; `UnsupportedPasses` nếu `passes ≠ 1`.
pub fn xtrans_tables(_cfa: &[[u8; 6]; 6], passes: u8) -> Result<XtransTables, XtransError> {
    Err(XtransError::UnsupportedPasses(passes))
}

/// Markesteijn 1-pass CPU reference trên toàn `m` (đầu ra RGB cùng miền `×wb_ref` với `m`).
///
/// # Errors
/// `InvalidPattern` nếu `m.cfa` không phải X-Trans hợp lệ.
pub fn markesteijn1_cpu(_m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, XtransError> {
    Err(XtransError::InvalidPattern)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::demosaic::pad::Cfa;

    const FUJI: [[u8; 6]; 6] = [
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ];

    fn shifts() -> impl Iterator<Item = [[u8; 6]; 6]> {
        (0..36u32).map(|s| match Cfa::XTrans(FUJI).shifted(s / 6, s % 6) {
            Cfa::XTrans(m) => m,
            _ => unreachable!(),
        })
    }

    // TC-UNIT-DEMOS-009: mọi tap trỏ đúng màu kỳ vọng cho 36 pha; same_color_step đúng.
    #[test]
    fn tables_taps_point_to_expected_colors() {
        for cfa in shifts() {
            let t = xtrans_tables(&cfa, 1).expect("X-Trans hợp lệ");
            assert_eq!(t.n_dirs, 4);
            assert_eq!(t.taps.len(), 36 * MAX_DIRS * TAPS_PER_DIR);
            let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
            for py in 0..6 {
                for px in 0..6 {
                    let (x, y) = (px as i32, py as i32);
                    let c = color(x, y);
                    for (dir, &(ux, uy)) in DIRS.iter().enumerate() {
                        let taps = t.dir_taps(py, px, dir);
                        let sum: f32 = taps.iter().map(|k| k.w).sum();
                        assert!((sum - 1.0).abs() < 1e-6, "Σw = {sum} @({py},{px}) d{dir}");
                        if c == 1 {
                            assert_eq!(
                                taps[0],
                                XtransTap {
                                    dx: 0,
                                    dy: 0,
                                    w: 1.0,
                                    same_color_step: 0
                                }
                            );
                            continue;
                        }
                        let s = taps[0].same_color_step;
                        assert!(taps.iter().all(|k| k.same_color_step == s));
                        // s = bước nhỏ nhất có cùng màu ở cả hai phía theo hướng.
                        let both = |k: i32| {
                            color(x + k * ux, y + k * uy) == c && color(x - k * ux, y - k * uy) == c
                        };
                        assert!(s >= 1 && both(s) && (1..s).all(|k| !both(k)), "s={s}");
                        let (mut greens, mut sides) = (0, 0);
                        for k in taps.iter().filter(|k| k.w != 0.0) {
                            // Mọi tap thẳng hàng với hướng.
                            assert_eq!(k.dx * uy, k.dy * ux, "tap lệch hướng d{dir}");
                            if k.w > 0.0 && (k.dx, k.dy) != (0, 0) {
                                assert_eq!(color(x + k.dx, y + k.dy), 1, "tap green sai màu");
                                greens += 1;
                                sides += (k.dx * ux + k.dy * uy).signum();
                            } else if (k.dx, k.dy) != (0, 0) {
                                assert_eq!(color(x + k.dx, y + k.dy), c, "tap hiệu chỉnh sai màu");
                                assert_eq!(k.dx.abs().max(k.dy.abs()), s);
                            }
                        }
                        assert_eq!((greens, sides), (2, 0), "cần 1 green mỗi phía");
                    }
                    for dir in DIRS.len()..MAX_DIRS {
                        assert!(
                            t.dir_taps(py, px, dir)
                                .iter()
                                .all(|k| *k == XtransTap::zeroed())
                        );
                    }
                }
            }
            // Pha half-size: mọi khối 3×3 có đúng 2R/5G/2B.
            let (hy, hx) = (
                usize::from(t.halfsize_phase.0),
                usize::from(t.halfsize_phase.1),
            );
            for by in [0, 3] {
                for bx in [0, 3] {
                    let mut n = [0; 3];
                    for i in 0..9 {
                        n[usize::from(cfa[(hy + by + i / 3) % 6][(hx + bx + i % 3) % 6])] += 1;
                    }
                    assert_eq!(n, [2, 5, 2]);
                }
            }
        }
    }

    // TC-UNIT-DEMOS-009: pattern sai / số lượt chưa hỗ trợ → Err.
    #[test]
    fn tables_reject_invalid() {
        let mut bayer6 = [[0u8; 6]; 6];
        for (y, row) in bayer6.iter_mut().enumerate() {
            for (x, v) in row.iter_mut().enumerate() {
                *v = [[0, 1], [1, 2]][y % 2][x % 2];
            }
        }
        assert_eq!(xtrans_tables(&bayer6, 1), Err(XtransError::InvalidPattern));
        assert_eq!(
            xtrans_tables(&[[1; 6]; 6], 1),
            Err(XtransError::InvalidPattern)
        );
        assert_eq!(
            xtrans_tables(&FUJI, 2),
            Err(XtransError::UnsupportedPasses(2))
        );
        let wrong = NormMosaic {
            data: &[0.0; 144],
            width: 12,
            height: 12,
            cfa: &Cfa::Bayer([[0, 1], [1, 2]]),
            wb_ref: [1.0; 3],
        };
        assert_eq!(markesteijn1_cpu(&wrong), Err(XtransError::InvalidPattern));
    }

    // M1 trên ảnh hằng số (mọi kênh = v) trả lại đúng v, không NaN.
    #[test]
    fn m1_flat_is_exact() {
        let cfa = Cfa::XTrans(FUJI);
        let (w, h) = (30u32, 24u32);
        let data: Vec<f32> = (0..w * h)
            .map(|i| [0.3, 0.5, 0.7][usize::from(cfa.color_at(i / w, i % w))])
            .collect();
        let m = NormMosaic {
            data: &data,
            width: w,
            height: h,
            cfa: &cfa,
            wb_ref: [1.0; 3],
        };
        let out = markesteijn1_cpu(&m).expect("M1");
        assert_eq!(out.len(), (w * h) as usize);
        for p in out {
            for (v, want) in p.iter().zip([0.3, 0.5, 0.7]) {
                assert!((v - want).abs() < 1e-5, "{p:?}");
            }
        }
    }
}
