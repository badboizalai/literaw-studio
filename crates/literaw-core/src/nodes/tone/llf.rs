//! SPEC-P05 T-P05-13 — N08 LLF CPU tham chiếu (Fast Local Laplacian — Paris, Hasinoff, Kautz 2011;
//! Aubry et al. 2014), plan §4.5, REQ-P05-12.
//!
//! Đầu vào/ra là log-luminance: `ℓ → ℓ1` (bước Δ_hs); `ℓ2, ℓ3` vẫn dùng `ToneResolved::pointwise`.
// Tên một chữ cái theo ký hiệu plan §4.5 (ℓ, G, γ, k, …).
#![allow(clippy::many_single_char_names)]

use super::{ToneConsts, ToneResolved};
use crate::ops::pyramid::{Plane, collapse, gaussian_pyramid, laplacian};

/// Hằng số hình học LLF (plan §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LlfConsts {
    /// `J = ⌊log2(min(W, H) / min_top)⌋`.
    pub min_top: usize,
    /// Mức `j ≥` giá trị này tính toàn ảnh khi chạy theo tile (1/8).
    pub tile_coarse_level: usize,
    /// Halo tile ở L0 (px).
    pub tile_halo: usize,
}

pub const LLF_CONSTS_V1: LlfConsts = LlfConsts {
    min_top: 16,
    tile_coarse_level: 3,
    tile_halo: 48,
};

/// Số mức Laplacian `J` cho ảnh `w × h`.
#[must_use]
pub fn levels(w: usize, h: usize, c: &LlfConsts) -> usize {
    let q = w.min(h) / c.min_top;
    if q == 0 { 0 } else { q.ilog2() as usize }
}

/// Mức tham chiếu `γ_k` đều trên `llf_range` (plan §4.5).
#[allow(clippy::cast_precision_loss)]
fn gamma(kk: u32, k: &ToneConsts) -> f32 {
    let (lo, hi) = k.llf_range;
    lo + kk as f32 * (hi - lo) / (k.llf_k - 1) as f32
}

/// Trọng số nội suy tuyến tính (hat) của `γ_kk` tại `g`; `g` kẹp vào `llf_range` để Σ_k = 1.
#[allow(clippy::cast_precision_loss)]
fn hat(g: f32, kk: u32, k: &ToneConsts) -> f32 {
    let (lo, hi) = k.llf_range;
    let u = (g.clamp(lo, hi) - lo) / (hi - lo) * (k.llf_k - 1) as f32;
    (1.0 - (u - kk as f32).abs()).max(0.0)
}

/// `r(i; γ)`: gần γ nhận offset của nền Δ_hs(γ), xa γ nhận Δ_hs(i) của chính nó.
fn remap(i: f32, gamma: f32, t: &ToneResolved, k: &ToneConsts) -> f32 {
    let d = i - gamma;
    let wgt = (-(d * d) / (2.0 * k.llf_sigma_r * k.llf_sigma_r)).exp();
    i + t.delta_hs(gamma, k) * wgt + t.delta_hs(i, k) * (1.0 - wgt)
}

/// `L_out_j = Σ_k hat_k(G_j(ℓ)) · Lap_j(r(ℓ; γ_k))` cho `j ∈ [lo, g.len() − 1)`.
fn remapped_laplacians(
    l: &Plane,
    g: &[Plane],
    lo: usize,
    t: &ToneResolved,
    k: &ToneConsts,
) -> Vec<Plane> {
    let n = g.len() - 1;
    let mut out: Vec<Plane> = g[lo..n].iter().map(|p| Plane::new(p.w, p.h, 0.0)).collect();
    for kk in 0..k.llf_k {
        let gm = gamma(kk, k);
        let gr = gaussian_pyramid(&l.map(|i| remap(i, gm, t, k)), n);
        for (j, acc) in (lo..n).zip(out.iter_mut()) {
            let lap = laplacian(&gr, j);
            for ((a, &d), &gj) in acc.data.iter_mut().zip(&lap.data).zip(&g[j].data) {
                *a += hat(gj, kk, k) * d;
            }
        }
    }
    out
}

/// `L_out_J = G_J + Δ_hs(G_J)`.
fn top(g_top: &Plane, t: &ToneResolved, k: &ToneConsts) -> Plane {
    g_top.map(|v| v + t.delta_hs(v, k))
}

/// ℓ1 toàn ảnh (tham chiếu).
#[must_use]
pub fn llf(l: &Plane, t: &ToneResolved, k: &ToneConsts, c: &LlfConsts) -> Plane {
    let g = gaussian_pyramid(l, levels(l.w, l.h, c));
    let laps = remapped_laplacians(l, &g, 0, t, k);
    collapse(&laps, top(&g[g.len() - 1], t, k))
}

/// Phần thô toàn ảnh (mức `≥ tile_coarse_level`) đã ghép về mức đó — dùng chung cho mọi tile.
#[must_use]
pub fn llf_coarse(l: &Plane, t: &ToneResolved, k: &ToneConsts, c: &LlfConsts) -> Plane {
    let n = levels(l.w, l.h, c);
    let g = gaussian_pyramid(l, n);
    let laps = remapped_laplacians(l, &g, c.tile_coarse_level.min(n), t, k);
    collapse(&laps, top(&g[n], t, k))
}

/// ℓ1 cho tile `[x0, x0+w) × [y0, y0+h)`: mức mịn tính trên tile + halo, mức thô lấy từ `coarse`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn llf_tile(
    l: &Plane,
    coarse: &Plane,
    (x0, y0, w, h): (usize, usize, usize, usize),
    t: &ToneResolved,
    k: &ToneConsts,
    c: &LlfConsts,
) -> Plane {
    let lc = c.tile_coarse_level.min(levels(l.w, l.h, c));
    let a = 1 << lc;
    // Gốc vùng chia hết cho 2^lc ⇒ lưới mọi mức của vùng trùng lưới toàn ảnh.
    let rx0 = x0.saturating_sub(c.tile_halo) / a * a;
    let ry0 = y0.saturating_sub(c.tile_halo) / a * a;
    let rx1 = (x0 + w + c.tile_halo).min(l.w);
    let ry1 = (y0 + h + c.tile_halo).min(l.h);
    let region = l.crop(rx0, ry0, rx1 - rx0, ry1 - ry0);
    let g = gaussian_pyramid(&region, lc);
    let laps = remapped_laplacians(&region, &g, 0, t, k);
    let base = coarse.crop(rx0 / a, ry0 / a, g[lc].w, g[lc].h);
    collapse(&laps, base).crop(x0 - rx0, y0 - ry0, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::tone::{GREY, TONE_CONSTS_V1};
    use crate::params::Tone;

    const K: &ToneConsts = &TONE_CONSTS_V1;
    const C: &LlfConsts = &LLF_CONSTS_V1;

    fn resolve(highlights: i16, shadows: i16, whites: i16, blacks: i16) -> ToneResolved {
        ToneResolved::from_params(
            &Tone {
                highlights,
                shadows,
                whites,
                blacks,
                ..Tone::default()
            },
            K,
        )
    }

    /// Ảnh log-luminance có biên lớn + texture nhỏ.
    #[allow(clippy::cast_precision_loss)]
    fn scene(w: usize, h: usize) -> Plane {
        Plane::from_fn(w, h, |x, y| {
            let (xf, yf) = (x as f32, y as f32);
            let base = if x * 3 > w { 2.0 } else { -4.0 } + if y * 2 > h { -3.0 } else { 0.0 };
            base + 0.3 * (xf * 0.9).sin() * (yf * 0.7).cos()
        })
    }

    fn max_abs_diff(a: &Plane, b: &Plane) -> f32 {
        assert_eq!((a.w, a.h), (b.w, b.h));
        a.data
            .iter()
            .zip(&b.data)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn levels_formula() {
        assert_eq!(levels(512, 384, C), 4);
        assert_eq!(levels(256, 256, C), 4);
        assert_eq!(levels(20, 40, C), 0);
        assert_eq!(levels(8, 8, C), 0);
    }

    // T-P05-13: Δ_hs = 0 (whites/blacks khác 0 vẫn không đụng ℓ1) ⇒ identity ≤ 1e-5 EV
    #[test]
    fn delta_zero_is_identity() {
        let l = scene(200, 150);
        let out = llf(&l, &resolve(0, 0, 60, -40), K, C);
        let d = max_abs_diff(&out, &l);
        assert!(d <= 1e-5, "max {d} EV");
    }

    // T-P05-13: ảnh phẳng ⇒ LLF + pointwise = guided pointwise (B = ℓ)
    #[test]
    fn flat_image_matches_guided_pointwise() {
        let t = resolve(-100, 100, 30, -20);
        for c in [-14.0, -6.0, -1.5, 0.0, 2.5, 8.0] {
            let out = llf(&Plane::new(64, 48, c), &t, K, C);
            let want = t.map_log_lum(c, c, K);
            for &v in &out.data {
                let got = t.pointwise(v, K);
                assert!((got - want).abs() <= 1e-5, "c {c}: {got} vs {want}");
            }
        }
    }

    // T-P05-13: tile (mức ≥ 3 toàn ảnh) vs full — tile 128 + halo 48
    #[test]
    fn tile_matches_full() {
        let (w, h) = (300, 280);
        let l = scene(w, h);
        let t = resolve(-80, 90, 0, 0);
        assert!(levels(w, h, C) > C.tile_coarse_level);
        let full = llf(&l, &t, K, C);
        let coarse = llf_coarse(&l, &t, K, C);
        let mut tiled = Plane::new(w, h, f32::NAN);
        for y0 in (0..h).step_by(128) {
            for x0 in (0..w).step_by(128) {
                let (tw, th) = ((w - x0).min(128), (h - y0).min(128));
                let tile = llf_tile(&l, &coarse, (x0, y0, tw, th), &t, K, C);
                for y in 0..th {
                    for x in 0..tw {
                        tiled.data[(y0 + y) * w + x0 + x] = tile.at(x, y);
                    }
                }
            }
        }
        let d = max_abs_diff(&tiled, &full);
        assert!(d <= 1e-5, "max {d} EV");
    }

    /// CIE L* từ Y tương đối (trắng = 1).
    fn lstar(y: f32) -> f32 {
        let f = if y > 0.008_856 {
            y.cbrt()
        } else {
            7.787 * y + 16.0 / 116.0
        };
        116.0 * f - 16.0
    }

    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }

    // TC-GOLD-TONE-003 (llf, CPU — proxy L* tuyến tính, chưa qua DRT/MT-1): biên −4/+2 EV,
    // H −100 / S +100 ⇒ halo = max_{d∈[2,64]} |L*(d) − plateau| ≤ 3 mỗi phía (plan §4.4)
    #[test]
    fn tc_gold_tone_003_llf_cpu_halo() {
        let n = 384;
        let edge = n / 2;
        let l = Plane::from_fn(n, n, |x, _| if x < edge { -4.0 } else { 2.0 });
        let t = resolve(-100, 100, 0, 0);
        let out = llf(&l, &t, K, C);
        let row = n / 2;
        let lum = |x: usize| lstar(GREY * t.pointwise(out.at(x, row), K).exp2());
        let (p0, p1) = (n / 10, n * 15 / 100);
        for side in [0, 1] {
            let px = |d: usize| if side == 0 { edge - 1 - d } else { edge + d };
            let plateau = median((p0..=p1).map(|d| lum(px(d))).collect());
            let halo = (2..=64)
                .map(|d| (lum(px(d)) - plateau).abs())
                .fold(0.0, f32::max);
            assert!(halo <= 3.0, "side {side}: halo {halo} L*");
        }
    }
}
