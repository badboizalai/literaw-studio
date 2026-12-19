//! SPEC-P05 T-P05-13 — N08 LLF CPU tham chiếu (Fast Local Laplacian — Paris, Hasinoff, Kautz 2011;
//! Aubry et al. 2014), plan §4.5, REQ-P05-12.
//!
//! Đầu vào/ra là log-luminance: `ℓ → ℓ1` (bước Δ_hs); `ℓ2, ℓ3` vẫn dùng `ToneResolved::pointwise`.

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
    todo!()
}

/// ℓ1 toàn ảnh (tham chiếu).
#[must_use]
pub fn llf(l: &Plane, t: &ToneResolved, k: &ToneConsts, c: &LlfConsts) -> Plane {
    todo!()
}

/// Phần thô toàn ảnh (mức `≥ tile_coarse_level`) đã ghép về mức đó — dùng chung cho mọi tile.
#[must_use]
pub fn llf_coarse(l: &Plane, t: &ToneResolved, k: &ToneConsts, c: &LlfConsts) -> Plane {
    todo!()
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
    todo!()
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
