//! SPEC-P07 T-P07-01 — kiểu HSL 8 dải (N11) và layout uniform `HslParamsGpu`
//! khớp `literaw-gpu/shaders/color/hsl.wgsl` (test naga: TC-UNIT-HSL-006).
use bytemuck::{Pod, Zeroable};
use literaw_color::oklab::{OklabWork, lch_from_lab};
use literaw_color::primaries::Vec3;

use crate::params::Hsl;

pub mod bands;
pub mod node;
pub mod tat;

use bands::{BandCenters, HSL_CONSTS, band_weights, chroma_gate};

/// Δh (độ) chưa nhân gate tại `hue_deg`; `sliders` là hue 8 dải, −100…100 (REQ-P07-05).
#[must_use]
pub fn hue_shift(centers: &BandCenters, sliders: &[f64; 8], hue_deg: f64) -> f64 {
    let weights = band_weights(centers, hue_deg);
    (0..8)
        .map(|k| {
            let gap = if sliders[k] >= 0.0 {
                centers.gap_pos[k]
            } else {
                centers.gap_neg[k]
            };
            weights[k] * sliders[k] / 100.0 * HSL_CONSTS.hue_frac * gap
        })
        .sum()
}

/// HSL 8 dải trên một pixel Rec.2020 linear (plan §2.4, REQ-P07-05..07).
/// Pixel dưới ngưỡng gate trả về nguyên bit; NaN do node xử lý.
#[must_use]
pub fn hsl_apply(work: &OklabWork, centers: &BandCenters, p: &HslResolved, rgb: Vec3) -> Vec3 {
    let lab = work.from_work(rgb);
    let [l, c, h] = lch_from_lab(lab);
    let gate = chroma_gate(&HSL_CONSTS, c);
    if gate == 0.0 {
        return rgb;
    }
    let hue = h.to_degrees();
    let weights = band_weights(centers, hue);
    let mix = |v: &[f64; 8]| gate * weights.iter().zip(v).map(|(w, v)| w * v).sum::<f64>() / 100.0;
    let (sin, cos) = (hue + gate * hue_shift(centers, &p.h, hue))
        .to_radians()
        .sin_cos();
    let chroma = c * (1.0 + mix(&p.s)).max(0.0);
    let gain = (HSL_CONSTS.lum_ev * mix(&p.l)).exp2();
    work.to_work([l, chroma * cos, chroma * sin])
        .map(|v| v * gain)
}

/// Uniform HSL (N11) — `#[repr(C)]`, 224 byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HslParamsGpu {
    pub centers: [[f32; 4]; 2],
    pub gap_pos: [[f32; 4]; 2],
    pub gap_neg: [[f32; 4]; 2],
    pub hue: [[f32; 4]; 2],
    pub sat: [[f32; 4]; 2],
    pub lum: [[f32; 4]; 2],
    pub consts: [f32; 4],
    pub vibsat: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<HslParamsGpu>() == 224);

/// Tham số HSL đã giải mã theo thứ tự dải (red, orange, yellow, green, aqua, blue, purple, magenta).
/// Giá trị giữ nguyên thang người dùng (i16), chuyển đổi sang đơn vị GPU ở task sau.
#[derive(Debug, Clone, PartialEq)]
pub struct HslResolved {
    pub h: [f64; 8],
    pub s: [f64; 8],
    pub l: [f64; 8],
    pub vibrance: f64,
    pub saturation: f64,
}

impl HslResolved {
    #[must_use]
    pub fn from_params(hsl: &Hsl, vibrance: i16, saturation: i16) -> Self {
        let bands = [
            &hsl.red,
            &hsl.orange,
            &hsl.yellow,
            &hsl.green,
            &hsl.aqua,
            &hsl.blue,
            &hsl.purple,
            &hsl.magenta,
        ];
        Self {
            h: bands.map(|b| f64::from(b.h)),
            s: bands.map(|b| f64::from(b.s)),
            l: bands.map(|b| f64::from(b.l)),
            vibrance: f64::from(vibrance),
            saturation: f64::from(saturation),
        }
    }

    /// `true` nếu có ít nhất một slider h/s/l khác 0 (không tính vibrance/saturation).
    #[must_use]
    pub fn has_bands(&self) -> bool {
        self.h
            .iter()
            .chain(&self.s)
            .chain(&self.l)
            .any(|v| *v != 0.0)
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.h
            .iter()
            .chain(&self.s)
            .chain(&self.l)
            .all(|v| *v == 0.0)
            && self.vibrance == 0.0
            && self.saturation == 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use literaw_color::primaries::{REC2020, mat_vec};
    use proptest::prelude::*;

    // TC-UNIT-HSL-006: is_identity đúng cho params mặc định
    #[test]
    fn default_hsl_is_identity() {
        assert!(HslResolved::from_params(&Hsl::default(), 0, 0).is_identity());
        let moved = Hsl {
            red: crate::params::HslBand {
                h: 10,
                ..Default::default()
            },
            ..Hsl::default()
        };
        assert!(!HslResolved::from_params(&moved, 0, 0).is_identity());
    }

    // TC-UNIT-HSL-006: GPU uniform 224 B
    #[test]
    fn gpu_uniform_is_224_bytes() {
        assert_eq!(bytemuck::bytes_of(&HslParamsGpu::zeroed()).len(), 224);
    }

    fn patch(work: &OklabWork, hue_deg: f64, c: f64) -> Vec3 {
        let (s, co) = hue_deg.to_radians().sin_cos();
        work.to_work([0.7, c * co, c * s])
    }

    fn orange(h: i16, s: i16, l: i16) -> HslResolved {
        let hsl = Hsl {
            orange: crate::params::HslBand { h, s, l },
            ..Hsl::default()
        };
        HslResolved::from_params(&hsl, 0, 0)
    }

    fn xyz(rgb: Vec3) -> Vec3 {
        mat_vec(&REC2020.rgb_to_xyz().unwrap(), rgb)
    }

    // TC-UNIT-HSL-002: xám và C thấp không đổi (bit) dù mọi slider ±100
    #[test]
    fn neutrals_are_bit_identical() {
        let (work, centers) = (OklabWork::new().unwrap(), BandCenters::compute());
        for v in [-100.0, 100.0] {
            let p = HslResolved {
                h: [v; 8],
                s: [v; 8],
                l: [v; 8],
                vibrance: 0.0,
                saturation: 0.0,
            };
            let mut patches = vec![[0.0; 3], [0.18; 3], [1.0; 3], [8.0; 3]];
            patches.extend((0..36).map(|i| patch(&work, f64::from(i) * 10.0, 0.005)));
            for rgb in patches {
                let out = hsl_apply(&work, &centers, &p, rgb);
                assert_eq!(out.map(f64::to_bits), rgb.map(f64::to_bits), "{rgb:?}");
            }
        }
    }

    // TC-UNIT-HSL-002: tâm Cam — S −100/+100 ⇒ C' = 0/2C; L −100 ⇒ Y/2, giữ xy
    #[test]
    fn orange_center_saturation_and_luminance() {
        let (work, centers) = (OklabWork::new().unwrap(), BandCenters::compute());
        let rgb = patch(&work, centers.c[1], 0.1);
        let before = work.lch_from_work(rgb);
        for (s, want_c) in [(-100, 0.0), (100, 2.0 * before[1])] {
            let out = hsl_apply(&work, &centers, &orange(0, s, 0), rgb);
            let after = work.lch_from_work(out);
            assert!((after[1] - want_c).abs() < 1e-4, "s={s}: {after:?}");
            assert!((after[0] - before[0]).abs() < 1e-4, "s={s}: {after:?}");
        }
        let a = xyz(rgb);
        let z = xyz(hsl_apply(&work, &centers, &orange(0, 0, -100), rgb));
        assert!((z[1] - 0.5 * a[1]).abs() < 1e-4);
        for i in 0..2 {
            let (xa, xz) = (a[i] / a.iter().sum::<f64>(), z[i] / z.iter().sum::<f64>());
            assert!((xa - xz).abs() < 1e-5);
        }
    }

    // TC-UNIT-HSL-003: Cam +100 dịch tâm Cam +17,1° (0,3 × 57,0°), giữ L và C
    #[test]
    fn orange_plus_100_moves_toward_yellow() {
        let (work, centers) = (OklabWork::new().unwrap(), BandCenters::compute());
        let rgb = patch(&work, centers.c[1], 0.1);
        let out = hsl_apply(&work, &centers, &orange(100, 0, 0), rgb);
        let (a, z) = (work.lch_from_work(rgb), work.lch_from_work(out));
        assert!(((z[2] - a[2]).to_degrees() - 17.1).abs() <= 0.1);
        assert!((z[0] - a[0]).abs() < 1e-4 && (z[1] - a[1]).abs() < 1e-4);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        // TC-UNIT-HSL-003: h ↦ h + Δh tăng nghiêm ngặt (đạo hàm số ≥ 0,05)
        #[test]
        fn hue_map_never_folds(sliders in proptest::array::uniform8(-100_i16..=100)) {
            let centers = BandCenters::compute();
            let h = sliders.map(f64::from);
            let map = |x: f64| x + hue_shift(&centers, &h, x);
            let mut prev = map(0.0);
            for i in 1..=7200 {
                let next = map(f64::from(i) * 0.05);
                prop_assert!((next - prev) / 0.05 >= 0.05, "h={}", f64::from(i) * 0.05);
                prev = next;
            }
        }
    }
}
