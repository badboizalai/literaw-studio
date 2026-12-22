//! SPEC-P03 T-P03-10 / T-P03-12 — Markesteijn X-Trans: bảng `xtrans_tables` + M1/M3 CPU reference
//! (plan §3.4–3.5).
//! Clean-room: cài đặt chỉ từ plan §3.4–3.5 (Markesteijn 2012 ý tưởng; khung AHD Hirakawa & Parks 2005).

// Toạ độ ảnh/offset nhỏ (≤ 2^24) nên cast index ↔ i32/f32 chính xác; tên 1 ký tự theo ký hiệu plan §3.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use super::falsecolor::median_chroma_crop_cpu;
use super::normalize::NormMosaic;
use super::pad::Cfa;
use bytemuck::{Pod, Zeroable};
use thiserror::Error;

/// Số hướng tối đa trong bảng (M3 = 8) — stride cố định của `taps`.
pub const MAX_DIRS: usize = 8;
/// Số tap mỗi (pha, hướng).
pub const TAPS_PER_DIR: usize = 6;
/// Hướng cơ sở `(dx, dy)`: H, V, D1 (↘), D2 (↗).
pub const DIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
/// Halo M1 (plan §3.4, 02_PIPELINE §3.2).
pub const HALO_M1: u32 = 12;
/// Halo M3 (plan §3.4, 02_PIPELINE §3.2).
pub const HALO_M3: u32 = 24;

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

/// Trọng số nội suy đa thức Lagrange bậc 3 tại `t = 0` cho 4 điểm `xs`.
fn lagrange4_at_zero(xs: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| {
        let mut num = 1.0f32;
        let mut den = 1.0f32;
        for (j, &xj) in xs.iter().enumerate() {
            if i != j {
                num *= -xj;
                den *= xs[i] - xj;
            }
        }
        num / den
    })
}

/// Sinh bảng offset/trọng số cho 36 pha (plan §3.4 bước 2).
///
/// - `passes == 1`: 4 hướng `{H, V, D1, D2}` (tập mẫu gần + hiệu chỉnh bậc 2 `κ = ½`).
/// - `passes == 3`: 8 giả thuyết = 4 hướng gần (`0..4`) + 4 hướng rộng 4-tap Lagrange (`4..8`).
///
/// # Errors
/// `InvalidPattern` nếu ma trận không phải X-Trans hợp lệ; `UnsupportedPasses` nếu `passes ∉ {1, 3}`.
pub fn xtrans_tables(cfa: &[[u8; 6]; 6], passes: u8) -> Result<XtransTables, XtransError> {
    let halfsize_phase = halfsize_phase(cfa).ok_or(XtransError::InvalidPattern)?;
    let n_dirs = match passes {
        1 => DIRS.len(),
        3 => MAX_DIRS,
        _ => return Err(XtransError::UnsupportedPasses(passes)),
    };
    let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
    let mut taps = vec![XtransTap::zeroed(); 36 * MAX_DIRS * TAPS_PER_DIR];
    for (phase, phase_out) in taps.chunks_exact_mut(MAX_DIRS * TAPS_PER_DIR).enumerate() {
        let (x, y) = ((phase % 6) as i32, (phase / 6) as i32);
        let c = color(x, y);
        for (dir, out) in phase_out
            .chunks_exact_mut(TAPS_PER_DIR)
            .take(n_dirs)
            .enumerate()
        {
            let (ux, uy) = DIRS[dir % DIRS.len()];
            let tap = |k: i32, w: f32, s: i32| XtransTap {
                dx: k * ux,
                dy: k * uy,
                w,
                same_color_step: s,
            };
            if c == 1 {
                out[0] = tap(0, 1.0, 0);
                continue;
            }
            // Pattern tuần hoàn 6 → mọi tìm kiếm kết thúc trong 6 bước nếu CFA hợp lệ.
            let find = |lo: i32, ok: &dyn Fn(i32) -> bool| (lo..=6).find(|&k| ok(k));
            let a1 = find(1, &|k| color(x - k * ux, y - k * uy) == 1);
            let b1 = find(1, &|k| color(x + k * ux, y + k * uy) == 1);
            let s = find(1, &|k| {
                color(x + k * ux, y + k * uy) == c && color(x - k * ux, y - k * uy) == c
            });
            let (Some(a1), Some(b1), Some(s)) = (a1, b1, s) else {
                return Err(XtransError::InvalidPattern);
            };
            if dir < DIRS.len() {
                // Giả thuyết gần (M1 & M3 dir 0..4): tuyến tính + hiệu chỉnh bậc 2 κ = ½.
                let (af, bf) = (a1 as f32, b1 as f32);
                out[0] = tap(-a1, bf / (af + bf), s);
                out[1] = tap(b1, af / (af + bf), s);
                out[2] = tap(0, 2.0 * GREEN_KAPPA, s);
                out[3] = tap(-s, -GREEN_KAPPA, s);
                out[4] = tap(s, -GREEN_KAPPA, s);
            } else {
                // Giả thuyết xa/rộng (M3 dir 4..8): 4 mẫu green (-a2, -a1, +b1, +b2), Lagrange bậc 3.
                let a2 = find(a1 + 1, &|k| color(x - k * ux, y - k * uy) == 1);
                let b2 = find(b1 + 1, &|k| color(x + k * ux, y + k * uy) == 1);
                let (Some(a2), Some(b2)) = (a2, b2) else {
                    return Err(XtransError::InvalidPattern);
                };
                let ks = [-a2, -a1, b1, b2];
                let ws = lagrange4_at_zero(ks.map(|k| k as f32));
                for (slot, (k, w)) in out.iter_mut().zip(ks.into_iter().zip(ws)) {
                    *slot = tap(k, w, s);
                }
            }
        }
    }
    Ok(XtransTables {
        taps,
        n_dirs: n_dirs as u32,
        halfsize_phase,
    })
}

/// Pha `(py, px)` ∈ {0,1,2}² mà mọi khối 3×3 có đúng 2R/5G/2B; `None` nếu không có.
pub(super) fn halfsize_phase(cfa: &[[u8; 6]; 6]) -> Option<(u8, u8)> {
    (0..9u8).map(|i| (i / 3, i % 3)).find(|&(py, px)| {
        [(0, 0), (0, 3), (3, 0), (3, 3)].iter().all(|&(by, bx)| {
            let mut n = [0u8; 3];
            for i in 0..9 {
                let y = (usize::from(py) + by + i / 3) % 6;
                let x = (usize::from(px) + bx + i % 3) % 6;
                if let Some(v) = n.get_mut(usize::from(cfa[y][x])) {
                    *v += 1;
                }
            }
            n == [2, 5, 2]
        })
    })
}

/// Bước 3 (`mk_rb_dirs`): nội suy chênh màu R/B theo hướng `(ux, uy)` từ mảng `green`.
fn interpolate_rb_dir(
    mos: &[f32],
    green: &[f32],
    cfa: &[[u8; 6]; 6],
    w: i32,
    h: i32,
    pad: i32,
    (ux, uy): (i32, i32),
) -> Vec<[f32; 3]> {
    let (pw, ph) = (w + 2 * pad, h + 2 * pad);
    let n = (pw * ph) as usize;
    let idx = |x: i32, y: i32| {
        ((y.clamp(-pad, h + pad - 1) + pad) * pw + x.clamp(-pad, w + pad - 1) + pad) as usize
    };
    let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
    let dir_norm = (ux * ux + uy * uy) as f32;

    (0..n as i32)
        .map(|i| {
            let (x, y) = (i % pw - pad, i / pw - pad);
            let ui = i as usize;
            let c = color(x, y);
            let mut out = [0.0, green[ui], 0.0];
            for cc in [0u8, 2] {
                if cc == c {
                    out[usize::from(cc)] = mos[ui];
                    continue;
                }
                // Chênh màu từ mẫu cc trong 5×5, trọng số ưu tiên gần đường hướng d.
                let (mut sum, mut wsum) = (0.0f32, 0.0f32);
                for oy in -2..=2i32 {
                    for ox in -2..=2i32 {
                        if color(x + ox, y + oy) != cc {
                            continue;
                        }
                        let along = (ox * ux + oy * uy).pow(2) as f32 / dir_norm;
                        let perp = (ox * ox + oy * oy) as f32 - along;
                        let wq = 1.0 / (along + 4.0 * perp);
                        let q = idx(x + ox, y + oy);
                        sum += wq * (mos[q] - green[q]);
                        wsum += wq;
                    }
                }
                out[usize::from(cc)] = green[ui] + sum / wsum;
            }
            out
        })
        .collect()
}

/// Bước 4 (`mk_green_refine`): tính lại green tại pixel không-green dùng chênh màu `G - C`
/// của lượt trước tại 2 mẫu green gần nhất dọc hướng `dir % 4` (bán kính ≤ 2 px, giữ tổng
/// bán kính phụ thuộc M3 = 21 ≤ `HALO_M3` = 24), kẹp `[g_min, g_max]`.
#[allow(clippy::too_many_arguments)]
fn refine_green_dir(
    mos: &[f32],
    prev_rgb: &[[f32; 3]],
    bounds: &[(f32, f32)],
    tables: &XtransTables,
    cfa: &[[u8; 6]; 6],
    w: i32,
    h: i32,
    pad: i32,
    dir: usize,
) -> Vec<f32> {
    let (pw, ph) = (w + 2 * pad, h + 2 * pad);
    let n = (pw * ph) as usize;
    let idx = |x: i32, y: i32| {
        ((y.clamp(-pad, h + pad - 1) + pad) * pw + x.clamp(-pad, w + pad - 1) + pad) as usize
    };
    let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
    let base_dir = dir % DIRS.len();

    (0..n as i32)
        .map(|i| {
            let (x, y) = (i % pw - pad, i / pw - pad);
            let ui = i as usize;
            let c = color(x, y);
            if c == 1 {
                return mos[ui];
            }
            // `taps[0..2]` của `base_dir` luôn là 2 mẫu green gần nhất (−a1, +b1) với w0 + w1 = 1.
            let taps =
                tables.dir_taps(y.rem_euclid(6) as usize, x.rem_euclid(6) as usize, base_dir);
            let ci = usize::from(c);
            let q0 = idx(x + taps[0].dx, y + taps[0].dy);
            let q1 = idx(x + taps[1].dx, y + taps[1].dy);
            let diff =
                taps[0].w * (mos[q0] - prev_rgb[q0][ci]) + taps[1].w * (mos[q1] - prev_rgb[q1][ci]);
            (mos[ui] + diff).clamp(bounds[ui].0, bounds[ui].1)
        })
        .collect()
}

/// Lõi Markesteijn CPU chung cho M1 (`passes = 1`) và M3 (`passes = 3`) theo plan §3.4–3.5.
// Một hàm theo đúng thứ tự pass của kernel (plan §4) để đối chiếu parity GPU.
#[allow(clippy::too_many_lines)]
fn markesteijn_cpu(
    m: &NormMosaic<'_>,
    passes: u8,
    halo: u32,
) -> Result<Vec<[f32; 3]>, XtransError> {
    let Cfa::XTrans(cfa) = m.cfa else {
        return Err(XtransError::InvalidPattern);
    };
    let t = xtrans_tables(cfa, passes)?;
    let n_dirs = t.n_dirs as usize;
    let pad = halo as i32;
    let (w, h) = (m.width as i32, m.height as i32);
    let (pw, ph) = (w + 2 * pad, h + 2 * pad);
    let n = (pw * ph) as usize;
    // Chỉ số trong miền đệm; ra ngoài thì kẹp (chỉ ảnh hưởng vùng ngoài phụ thuộc của lõi).
    let idx = |x: i32, y: i32| {
        ((y.clamp(-pad, h + pad - 1) + pad) * pw + x.clamp(-pad, w + pad - 1) + pad) as usize
    };
    let coords = (0..n as i32).map(|i| (i % pw - pad, i / pw - pad));
    let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
    let mos: Vec<f32> = coords.clone().map(|(x, y)| m.sample(x, y)).collect();

    // Bước 1: giới hạn green từ các green trong 8-lân cận.
    let bounds: Vec<(f32, f32)> = coords
        .clone()
        .map(|(x, y)| {
            let mut b = (f32::INFINITY, f32::NEG_INFINITY);
            for (dx, dy) in NEIGH8 {
                if color(x + dx, y + dy) == 1 {
                    let v = mos[idx(x + dx, y + dy)];
                    b = (b.0.min(v), b.1.max(v));
                }
            }
            b
        })
        .collect();

    // Bước 2–4: giả thuyết green + R/B theo từng hướng, lặp tinh chỉnh (passes - 1) lượt cho M3.
    let mut rgb_dirs: Vec<Vec<[f32; 3]>> = Vec::with_capacity(n_dirs);
    for dir in 0..n_dirs {
        let dir_vec = DIRS[dir % DIRS.len()];
        let green: Vec<f32> = coords
            .clone()
            .enumerate()
            .map(|(i, (x, y))| {
                if color(x, y) == 1 {
                    return mos[i];
                }
                let taps = t.dir_taps(y.rem_euclid(6) as usize, x.rem_euclid(6) as usize, dir);
                let g: f32 = taps
                    .iter()
                    .map(|k| k.w * mos[idx(x + k.dx, y + k.dy)])
                    .sum();
                g.clamp(bounds[i].0, bounds[i].1)
            })
            .collect();
        let mut rgb = interpolate_rb_dir(&mos, &green, cfa, w, h, pad, dir_vec);
        for _ in 1..passes {
            let g_ref = refine_green_dir(&mos, &rgb, &bounds, &t, cfa, w, h, pad, dir);
            rgb = interpolate_rb_dir(&mos, &g_ref, cfa, w, h, pad, dir_vec);
        }
        rgb_dirs.push(rgb);
    }

    // Bước 5: đạo hàm trong không gian gần cảm nhận, rồi đếm đồng nhất 3×3.
    let deriv: Vec<Vec<f32>> = rgb_dirs
        .iter()
        .map(|rgb| {
            let lab: Vec<[f32; 3]> = rgb
                .iter()
                .map(|&[r, g, b]| {
                    let (cr, cg, cb) = (r.cbrt(), g.cbrt(), b.cbrt());
                    [(0.25 * r + 0.5 * g + 0.25 * b).cbrt(), cr - cg, cb - cg]
                })
                .collect();
            coords
                .clone()
                .map(|(x, y)| {
                    let (e, wv, s, nv) = (
                        lab[idx(x + 1, y)],
                        lab[idx(x - 1, y)],
                        lab[idx(x, y + 1)],
                        lab[idx(x, y - 1)],
                    );
                    (0..3)
                        .map(|k| (0.5 * (e[k] - wv[k])).powi(2) + (0.5 * (s[k] - nv[k])).powi(2))
                        .sum()
                })
                .collect()
        })
        .collect();
    let dmin: Vec<f32> = (0..n)
        .map(|i| deriv.iter().map(|d| d[i]).fold(f32::INFINITY, f32::min))
        .collect();
    let homog: Vec<Vec<u8>> = deriv
        .iter()
        .map(|d| {
            coords
                .clone()
                .map(|(x, y)| {
                    let mut c = 0u8;
                    for (dx, dy) in NEIGH8.iter().chain(&[(0, 0)]) {
                        let q = idx(x + dx, y + dy);
                        c += u8::from(d[q] <= HOMOG_K * dmin[q]);
                    }
                    c
                })
                .collect()
        })
        .collect();

    // Bước 6: tổng 5×5, chọn các hướng ≥ ⅞·max, trung bình trên miền đệm 1 px cho bước 7.
    let (sw, sh) = (m.width + 2, m.height + 2);
    let mut selected = Vec::with_capacity((sw as usize).saturating_mul(sh as usize));
    for y in -1..=h {
        for x in -1..=w {
            let hs: Vec<u32> = homog
                .iter()
                .map(|hd| {
                    let mut s = 0u32;
                    for oy in -2..=2 {
                        for ox in -2..=2 {
                            s += u32::from(hd[idx(x + ox, y + oy)]);
                        }
                    }
                    s
                })
                .collect();
            let max = hs.iter().copied().max().unwrap_or(0) as f32;
            let i = idx(x, y);
            let (mut acc, mut cnt) = ([0.0f32; 3], 0.0f32);
            for (rgb, &s) in rgb_dirs.iter().zip(&hs) {
                if s as f32 >= SELECT_FRAC * max {
                    for (a, v) in acc.iter_mut().zip(rgb[i]) {
                        *a += v;
                    }
                    cnt += 1.0;
                }
            }
            selected.push(acc.map(|a| a / cnt));
        }
    }

    // Bước 7: median chênh màu 3×3 (§3.5), cắt lại vùng lõi `w × h`.
    Ok(median_chroma_crop_cpu(
        &selected, sw, sh, 1, 1, m.width, m.height,
    ))
}

/// Markesteijn 1-pass CPU reference trên toàn `m` (đầu ra RGB cùng miền `×wb_ref` với `m`).
///
/// Các bước plan §3.4–3.5: 1 giới hạn green, 2 giả thuyết green 4 hướng, 3 R/B theo hướng,
/// 5 đồng nhất, 6 chọn hướng, 7 median chênh màu 3×3.
///
/// # Errors
/// `InvalidPattern` nếu `m.cfa` không phải X-Trans hợp lệ.
pub fn markesteijn1_cpu(m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, XtransError> {
    markesteijn_cpu(m, 1, HALO_M1)
}

/// Markesteijn 3-pass CPU reference trên toàn `m` (đầu ra RGB cùng miền `×wb_ref` với `m`).
///
/// Các bước plan §3.4–3.5: 1 giới hạn green, 2 giả thuyết green 8 hướng (4 hướng × 2 tập mẫu),
/// 3 R/B theo hướng, 4 tinh chỉnh green lượt 2–3 + R/B lại, 5 đồng nhất, 6 chọn hướng,
/// 7 median chênh màu 3×3.
///
/// # Errors
/// `InvalidPattern` nếu `m.cfa` không phải X-Trans hợp lệ.
pub fn markesteijn3_cpu(m: &NormMosaic<'_>) -> Result<Vec<[f32; 3]>, XtransError> {
    markesteijn_cpu(m, 3, HALO_M3)
}

/// Hằng số AlgoParams (contracts/demosaic_uniforms.wgsl): `homog_k`, `select_frac`.
const HOMOG_K: f32 = 8.0;
const SELECT_FRAC: f32 = 0.875;
/// Hệ số hiệu chỉnh bậc 2 của giả thuyết green gần (plan §3.4 bước 2).
const GREEN_KAPPA: f32 = 0.5;
const NEIGH8: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

#[cfg(test)]
mod tests {
    use super::*;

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
                        assert!(
                            taps.iter()
                                .all(|k| k.same_color_step == s || *k == XtransTap::zeroed())
                        );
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
        assert_eq!(markesteijn3_cpu(&wrong), Err(XtransError::InvalidPattern));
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

    // TC-UNIT-DEMOS-009 (M3): 8 giả thuyết (4 hướng × 2 tập mẫu) trỏ đúng màu kỳ vọng cho 36 pha.
    #[test]
    fn tables_m3_taps_point_to_expected_colors() {
        for cfa in shifts() {
            let t = xtrans_tables(&cfa, 3).expect("X-Trans M3 hợp lệ");
            assert_eq!(t.n_dirs, 8);
            assert_eq!(t.taps.len(), 36 * MAX_DIRS * TAPS_PER_DIR);
            let color = |x: i32, y: i32| cfa[y.rem_euclid(6) as usize][x.rem_euclid(6) as usize];
            for py in 0..6 {
                for px in 0..6 {
                    let (x, y) = (px as i32, py as i32);
                    let c = color(x, y);
                    for dir in 0..MAX_DIRS {
                        let (ux, uy) = DIRS[dir % DIRS.len()];
                        let taps = t.dir_taps(py, px, dir);
                        let sum: f32 = taps.iter().map(|k| k.w).sum();
                        assert!((sum - 1.0).abs() < 1e-5, "Σw = {sum} @({py},{px}) d{dir}");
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
                        assert!(s >= 1, "s={s}");
                        for k in taps.iter().filter(|k| k.w != 0.0) {
                            assert_eq!(k.dx * uy, k.dy * ux, "tap lệch hướng d{dir}");
                            if (k.dx, k.dy) != (0, 0) {
                                let col = color(x + k.dx, y + k.dy);
                                assert!(
                                    col == 1 || col == c,
                                    "tap màu không hợp lệ ({col}) @({py},{px}) d{dir}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // M3 trên ảnh hằng số (mọi kênh = v) trả lại đúng v, không NaN.
    #[test]
    fn m3_flat_is_exact() {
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
        let out = markesteijn3_cpu(&m).expect("M3");
        assert_eq!(out.len(), (w * h) as usize);
        for p in out {
            for (v, want) in p.iter().zip([0.3, 0.5, 0.7]) {
                assert!((v - want).abs() < 1e-5, "{p:?}");
            }
        }
    }
}
