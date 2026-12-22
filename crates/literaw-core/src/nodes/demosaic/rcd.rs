//! SPEC-P03 T-P03-07 — RCD (Ratio Corrected Demosaicing) Bayer CPU reference (REQ-P03-03, plan §3.2).
//! Clean-room: cài đặt chỉ từ plan §3.2 (ý tưởng L. Sanz Rodríguez 2017); không đọc mã GPL.

// Toạ độ ảnh ≤ 2^24 nên cast index ↔ i32 chính xác; tên 1 ký tự theo ký hiệu plan §3.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use super::normalize::NormMosaic;
use super::pad::Cfa;
use rayon::prelude::*;
use thiserror::Error;

/// Halo RCD (plan §3.2, REQ-P03-11). Bán kính phụ thuộc thật là 6 px: `d` 4 → G 4 → R/B chéo 5 → R/B tại G 6.
pub const HALO_RCD: u32 = 8;
/// `AlgoParams.eps` / `AlgoParams.green_clamp` (contracts/demosaic_uniforms.wgsl).
const EPS: f32 = 1e-5;
const GREEN_CLAMP: f32 = 0.25;

type Dir = (i32, i32);
const N: Dir = (0, -1);
const S: Dir = (0, 1);
const E: Dir = (1, 0);
const W: Dir = (-1, 0);
const NW: Dir = (-1, -1);
const SE: Dir = (1, 1);
const NE: Dir = (1, -1);
const SW: Dir = (-1, 1);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RcdError {
    #[error("cfa is not a valid Bayer 2x2 pattern")]
    UnsupportedCfa,
    #[error("mosaic buffer too small: expected at least {expected}, got {got}")]
    BufferTooSmall { expected: usize, got: usize },
}

/// Miền đệm `w × h`; toạ độ ra ngoài thì kẹp (chỉ chạm tới ngoài vùng phụ thuộc của lõi).
#[derive(Clone, Copy)]
struct Grid {
    w: i32,
    h: i32,
}

impl Grid {
    fn idx(self, x: i32, y: i32) -> usize {
        (y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize
    }

    /// Một pass: tính `f(x, y)` cho mọi pixel (thứ tự đầu ra cố định → tất định).
    fn pass<T: Send>(self, f: impl Fn(i32, i32) -> T + Sync) -> Vec<T> {
        (0..self.w * self.h)
            .into_par_iter()
            .map(|i| f(i % self.w, i / self.w))
            .collect()
    }
}

/// RCD CPU reference trên toàn `m` (đầu ra RGB cùng miền `×wb_ref` với `m`, ≥ 0, không kẹp trên).
///
/// # Errors
/// `UnsupportedCfa` nếu `m.cfa` không phải Bayer hợp lệ; `BufferTooSmall` nếu `m.data` rỗng hoặc ngắn
/// hơn `width · height`.
pub fn rcd_cpu(m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, RcdError> {
    let Cfa::Bayer([[a, b], [c, d]]) = *m.cfa else {
        return Err(RcdError::UnsupportedCfa);
    };
    if !matches!(
        (a, b, c, d),
        (0 | 2, 1, 1, 0 | 2) | (1, 0 | 2, 0 | 2, 1) if a + b + c + d == 4
    ) {
        return Err(RcdError::UnsupportedCfa);
    }
    let expected = (m.width as usize * m.height as usize).max(1);
    if m.data.len() < expected {
        return Err(RcdError::BufferTooSmall {
            expected,
            got: m.data.len(),
        });
    }

    let pad = HALO_RCD as i32;
    let grid = Grid {
        w: m.width as i32 + 2 * pad,
        h: m.height as i32 + 2 * pad,
    };
    let color = |x: i32, y: i32| m.cfa.color_at_signed(y - pad, x - pad);
    let mos = grid.pass(|x, y| m.sample(x - pad, y - pad));
    let at = |x: i32, y: i32| mos[grid.idx(x, y)];

    // Bước 1: d = V/(V+H+ε); 1 = biến thiên dọc mạnh → nội suy ngang.
    let vh = refine_at_rb(
        grid,
        &grid.pass(|x, y| directional_ratio(&at, x, y, S, E)),
        color,
        [N, S, E, W],
    );
    // Bước 2: L = lọc thông thấp trộn kênh.
    let low = grid.pass(|x, y| {
        let sum = |dirs: [Dir; 4]| dirs.iter().map(|k| at(x + k.0, y + k.1)).sum::<f32>();
        (4.0 * at(x, y) + 2.0 * sum([N, S, E, W]) + sum([NW, NE, SW, SE])) / 16.0
    });
    // Bước 3: green tại R/B.
    let green = grid.pass(|x, y| {
        if color(x, y) == 1 {
            return at(x, y);
        }
        let l = low[grid.idx(x, y)];
        let est = |k: Dir| {
            let l2 = low[grid.idx(x + 2 * k.0, y + 2 * k.1)];
            at(x + k.0, y + k.1) * 2.0 * l / (l + l2 + EPS)
        };
        let axis = |k0, k1| weighted_pair(&at, x, y, [k0, k1], est);
        let dir = vh[grid.idx(x, y)];
        let g = (1.0 - dir) * axis(N, S) + dir * axis(E, W);
        let near = [N, S, E, W].map(|k| at(x + k.0, y + k.1));
        let lo = near.into_iter().fold(f32::INFINITY, f32::min);
        let hi = near.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let margin = GREEN_CLAMP * (hi - lo);
        g.clamp(lo - margin, hi + margin)
    });
    // Bước 4: q = P/(P+Q+ε) tại R/B; 1 = biến thiên NW–SE mạnh → nội suy theo NE–SW.
    let pq = refine_at_rb(
        grid,
        &grid.pass(|x, y| directional_ratio(&at, x, y, SE, SW)),
        color,
        [NW, SE, NE, SW],
    );
    // Bước 5: màu còn lại tại R/B, nội suy chênh màu G − C theo hai đường chéo.
    let rb = grid.pass(|x, y| {
        let i = grid.idx(x, y);
        let c = color(x, y);
        let mut out = [0.0, green[i], 0.0];
        if c == 1 {
            return out;
        }
        let diff = |k: Dir| {
            let j = grid.idx(x + k.0, y + k.1);
            green[j] - mos[j]
        };
        let axis = |k0, k1| weighted_pair(&at, x, y, [k0, k1], diff);
        out[usize::from(c)] = mos[i];
        out[usize::from(2 - c)] = green[i] - ((1.0 - pq[i]) * axis(NW, SE) + pq[i] * axis(NE, SW));
        out
    });
    // Bước 6: R/B tại G, trung bình chênh màu theo trục; kẹp âm; cắt lại lõi.
    let core = Grid {
        w: m.width as i32,
        h: m.height as i32,
    };
    Ok(core.pass(|cx, cy| {
        let (x, y) = (cx + pad, cy + pad);
        let mut out = rb[grid.idx(x, y)];
        if color(x, y) == 1 {
            let dir = [N, S, E, W].map(|k| vh[grid.idx(x + k.0, y + k.1)]);
            let dir = dir.iter().sum::<f32>() / 4.0;
            for c in [0, 2] {
                let diff = |k: Dir| {
                    let p = rb[grid.idx(x + k.0, y + k.1)];
                    p[1] - p[c]
                };
                out[c] = out[1]
                    - ((1.0 - dir) * 0.5 * (diff(N) + diff(S)) + dir * 0.5 * (diff(E) + diff(W)));
            }
        }
        out.map(|v| v.max(0.0))
    }))
}

/// `A/(A+B+ε)` với `A`, `B` = tổng 3 mẫu gradient bình phương dọc theo hướng `a`, `b` (plan §3.2 bước 1).
fn directional_ratio(at: &impl Fn(i32, i32) -> f32, x: i32, y: i32, a: Dir, b: Dir) -> f32 {
    let energy = |(dx, dy): Dir| -> f32 {
        (-1..=1)
            .map(|k| {
                let t = |s: i32| at(x + (k + s) * dx, y + (k + s) * dy);
                let first = t(-1) - t(1);
                let second = 2.0 * t(0) - t(-2) - t(2);
                first * first + 0.25 * second * second
            })
            .sum()
    };
    let (ea, eb) = (energy(a), energy(b));
    ea / (ea + eb + EPS)
}

/// Tại R/B: thay `v(p)` bằng trung bình 4 lân cận `dirs` nếu trung bình đó dứt khoát hơn (xa ½ hơn).
/// Lân cận luôn đọc giá trị trước tinh chỉnh.
fn refine_at_rb(
    grid: Grid,
    v: &[f32],
    color: impl Fn(i32, i32) -> u8 + Sync,
    dirs: [Dir; 4],
) -> Vec<f32> {
    grid.pass(|x, y| {
        let own = v[grid.idx(x, y)];
        if color(x, y) == 1 {
            return own;
        }
        let near = dirs.map(|k| v[grid.idx(x + k.0, y + k.1)]);
        let mean = near.iter().sum::<f32>() / 4.0;
        if (mean - 0.5).abs() > (own - 0.5).abs() {
            mean
        } else {
            own
        }
    })
}

/// Trung bình `est(δ)` của hai phía đối nhau với `w_δ = 1/(ε + |m(p) − m(p+2δ)| + |m(p+δ) − m(p−δ)|)`.
fn weighted_pair(
    at: &impl Fn(i32, i32) -> f32,
    x: i32,
    y: i32,
    dirs: [Dir; 2],
    est: impl Fn(Dir) -> f32,
) -> f32 {
    let weight = |(dx, dy): Dir| {
        1.0 / (EPS
            + (at(x, y) - at(x + 2 * dx, y + 2 * dy)).abs()
            + (at(x + dx, y + dy) - at(x - dx, y - dy)).abs())
    };
    let [w0, w1] = dirs.map(weight);
    (w0 * est(dirs[0]) + w1 * est(dirs[1])) / (w0 + w1)
}
