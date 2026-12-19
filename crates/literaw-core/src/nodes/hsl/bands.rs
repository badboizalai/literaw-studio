//! SPEC-P07 T-P07-02 — tâm 8 dải HSL, trọng số cos² và gate chroma (plan §2.2–§2.3).

use literaw_color::oklab::{lch_from_lab, oklab_from_linear_srgb};
use literaw_color::transfer::Transfer;

/// Hue HSV (S = V = 1) định nghĩa 8 dải: red … magenta.
pub const BAND_HSV_DEG: [f64; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 270.0, 300.0];

/// Hằng số provisional của HSL; đổi ⇒ tăng phiên bản `hsl-v1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HslConsts {
    pub hue_frac: f64,
    pub lum_ev: f64,
    pub gate_lo: f64,
    pub gate_hi: f64,
}

pub const HSL_CONSTS: HslConsts = HslConsts {
    hue_frac: 0.3,
    lum_ev: 1.0,
    gate_lo: 0.01,
    gate_hi: 0.04,
};

/// Tâm dải OkLCh (độ, [0, 360), tăng dần) và khoảng cách tới dải kế/trước.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandCenters {
    pub c: [f64; 8],
    pub gap_pos: [f64; 8],
    pub gap_neg: [f64; 8],
}

impl BandCenters {
    /// Tính từ màu sRGB HSV(H_k, 1, 1) (REQ-P07-02).
    #[must_use]
    pub fn compute() -> Self {
        let c = BAND_HSV_DEG.map(|hue| {
            // HSV với S = V = 1: mỗi kênh là hình thang theo hue.
            let rgb = [5.0, 3.0, 1.0].map(|n| {
                let k: f64 = (n + hue / 60.0) % 6.0;
                1.0 - k.min(4.0 - k).clamp(0.0, 1.0)
            });
            let lab = oklab_from_linear_srgb(rgb.map(|v| Transfer::Srgb.decode(v)));
            lch_from_lab(lab)[2].to_degrees().rem_euclid(360.0)
        });
        let gap_pos = std::array::from_fn(|k| (c[(k + 1) % 8] - c[k]).rem_euclid(360.0));
        let gap_neg = std::array::from_fn(|k| gap_pos[(k + 7) % 8]);
        Self {
            c,
            gap_pos,
            gap_neg,
        }
    }
}

/// Trọng số 8 dải (chưa nhân gate); Σ = 1 (REQ-P07-03). `hue_deg` phải hữu hạn.
#[must_use]
pub fn band_weights(centers: &BandCenters, hue_deg: f64) -> [f64; 8] {
    let hue = hue_deg.rem_euclid(360.0);
    // Tâm tăng dần: hue trước tâm đầu thuộc đoạn quấn vòng [c_7, c_0).
    let lo = centers.c.iter().rposition(|&c| c <= hue).unwrap_or(7);
    let t = (hue - centers.c[lo]).rem_euclid(360.0) / centers.gap_pos[lo];
    let mut weights = [0.0; 8];
    weights[lo] = (std::f64::consts::FRAC_PI_2 * t).cos().powi(2);
    weights[(lo + 1) % 8] = 1.0 - weights[lo];
    weights
}

/// Gate `ss(gate_lo, gate_hi, C)`: màu gần trung tính không bị đổi (REQ-P07-04).
#[must_use]
pub fn chroma_gate(k: &HslConsts, chroma: f64) -> f64 {
    let u = ((chroma - k.gate_lo) / (k.gate_hi - k.gate_lo)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // so bằng tuyệt đối là chủ đích: 0, 1 và cùng một phép tính
mod tests {
    use super::*;
    use literaw_color::cat::bradford_xy;
    use literaw_color::oklab::{lch_from_lab, oklab_from_linear_srgb};
    use literaw_color::primaries::{D50_XY, D65_XY, SRGB, mat_vec};

    const RED: usize = 0;
    const ORANGE: usize = 1;
    const YELLOW: usize = 2;

    // TC-UNIT-HSL-001
    #[test]
    fn centers_match_table() {
        let want = [29.23, 52.80, 109.77, 142.50, 194.77, 264.05, 293.82, 328.36];
        let b = BandCenters::compute();
        for (k, want) in want.into_iter().enumerate() {
            assert!((b.c[k] - want).abs() <= 0.1, "band {k}: {}", b.c[k]);
            assert_eq!(b.gap_neg[(k + 1) % 8], b.gap_pos[k]);
        }
        assert!((b.gap_pos.iter().sum::<f64>() - 360.0).abs() < 1e-9);
    }

    // TC-UNIT-CURVE-008: phân hoạch đơn vị; dải k chỉ khác 0 trong (c_k−1, c_k+1)
    #[test]
    fn weights_partition_unity_with_local_support() {
        let b = BandCenters::compute();
        for i in 0..36_000 {
            let h = f64::from(i) * 0.01;
            let w = band_weights(&b, h);
            assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-6, "h={h}");
            for (k, &wk) in w.iter().enumerate() {
                let from_prev = (h - b.c[(k + 7) % 8]).rem_euclid(360.0);
                let inside = from_prev < b.gap_neg[k] + b.gap_pos[k];
                assert!((0.0..=1.0).contains(&wk) && (inside || wk == 0.0), "h={h}");
            }
        }
        for k in 0..8 {
            assert!((band_weights(&b, b.c[k])[k] - 1.0).abs() < 1e-12);
        }
    }

    // TC-UNIT-CURVE-009: liên tục theo hue, kể cả chỗ quấn vòng
    #[test]
    fn weights_are_continuous() {
        let b = BandCenters::compute();
        for i in 0..36_000 {
            let h = f64::from(i) * 0.01;
            let (a, z) = (band_weights(&b, h), band_weights(&b, h + 0.1));
            assert!(a.iter().zip(z).all(|(a, z)| (a - z).abs() < 0.01), "h={h}");
        }
        assert_eq!(band_weights(&b, -10.0), band_weights(&b, 350.0));
    }

    /// Hue Oklab (độ) của màu CIELAB D50 (L*, C*, h_ab).
    fn oklab_hue_of_lab(l: f64, c: f64, h_ab: f64) -> f64 {
        let (s, co) = h_ab.to_radians().sin_cos();
        let fy = (l + 16.0) / 116.0;
        let f = [fy + c * co / 500.0, fy, fy - c * s / 200.0];
        let white = D50_XY.to_xyz().unwrap();
        // L* ≥ 50, C* ≤ 28 ⇒ mọi f đều trên đoạn lập phương của CIELAB.
        let xyz = std::array::from_fn(|i| white[i] * f[i].powi(3));
        let d65 = mat_vec(&bradford_xy(D50_XY, D65_XY).unwrap(), xyz);
        let rgb = mat_vec(&SRGB.xyz_to_rgb().unwrap(), d65);
        lch_from_lab(oklab_from_linear_srgb(rgb))[2].to_degrees()
    }

    // TC-UNIT-CURVE-010 (DEC-037): da 42–55° chỉ thuộc Đỏ + Cam, w_Cam(48°) ≥ 0,55
    #[test]
    fn skin_target_is_mostly_orange() {
        let b = BandCenters::compute();
        for l in [50.0, 65.0, 80.0] {
            for c in [18.0, 23.0, 28.0] {
                let w = band_weights(&b, oklab_hue_of_lab(l, c, 48.0));
                assert!(w[ORANGE] >= 0.55, "L={l} C={c}: {}", w[ORANGE]);
                for h_ab in [42.0, 48.0, 55.0] {
                    let w = band_weights(&b, oklab_hue_of_lab(l, c, h_ab));
                    assert!((w[RED] + w[ORANGE] - 1.0).abs() < 1e-9, "h_ab={h_ab}");
                }
            }
        }
        // Từ tâm Vàng trở đi (lục, lam) dải Cam không tác động.
        let mut h = b.c[YELLOW];
        while h < 360.0 {
            assert_eq!(band_weights(&b, h)[ORANGE], 0.0, "h={h}");
            h += 0.1;
        }
    }

    // REQ-P07-04: gate 0 với xám, 1 với màu rõ, smoothstep ở giữa
    #[test]
    fn chroma_gate_is_hermite() {
        let g = |c| chroma_gate(&HSL_CONSTS, c);
        assert_eq!((g(0.0), g(0.01), g(0.04), g(0.3)), (0.0, 0.0, 1.0, 1.0));
        assert!((g(0.025) - 0.5).abs() < 1e-12);
        assert!((g(0.0175) - 0.156_25).abs() < 1e-12);
    }
}
