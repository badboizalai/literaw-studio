//! SPEC-P07 T-P07-01 — kiểu Color grading 3-way (N12) và layout uniform `GradingParamsGpu`
//! khớp `literaw-gpu/shaders/color/grading.wgsl` (test naga: TC-UNIT-HSL-006).
use bytemuck::{Pod, Zeroable};
use literaw_color::curvespace::perceptual_luma;
use literaw_color::drt::DRT_V1;
use literaw_color::oklab::OklabWork;
use literaw_color::primaries::Vec3;

use crate::params::Grading;
use masks::{GradingConsts, wheel_dir, zone_masks};

pub mod lerp;
pub mod masks;
pub mod node;

/// Uniform Color grading (N12) — `#[repr(C)]`, 96 byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GradingParamsGpu {
    pub tint_sm: [f32; 4],
    pub tint_hg: [f32; 4],
    pub lum: [f32; 4],
    pub masks: [f32; 4],
    pub lp: [f32; 4],
    pub pad: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<GradingParamsGpu>() == 96);

/// Bánh xe màu đã giải mã theo thứ tự (shadows, mids, highlights, global).
#[derive(Debug, Clone, PartialEq)]
pub struct GradingResolved {
    /// `(s/100)·dir(h)` trong Oklab (a, b), chưa nhân κ.
    pub tint: [[f64; 2]; 4],
    /// `l/100`, chưa nhân λ_L.
    pub lum: [f64; 4],
    pub blending: i16,
    pub balance: i16,
}

impl GradingResolved {
    #[must_use]
    pub fn from_params(g: &Grading) -> Self {
        let wheels = [&g.shadows, &g.mids, &g.highlights, &g.global];
        Self {
            tint: wheels.map(|w| {
                let s = f64::from(w.s) / 100.0;
                wheel_dir(f64::from(w.h)).map(|v| v * s)
            }),
            lum: wheels.map(|w| f64::from(w.l) / 100.0),
            blending: g.blending,
            balance: g.balance,
        }
    }

    /// Bánh xe không đổi màu/sáng ⇒ không tác động, bất kể blending/balance.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.tint
            .iter()
            .flatten()
            .chain(&self.lum)
            .all(|v| *v == 0.0)
    }

    /// N12 CPU tham chiếu cho một pixel Rec.2020 linear (plan §2.8–§2.10).
    /// Không tint ⇒ không qua Oklab; NaN do node xử lý.
    #[must_use]
    pub fn apply(&self, work: &OklabWork, k: &GradingConsts, rgb: Vec3) -> Vec3 {
        // mặt nạ tính từ pixel đầu vào, trước khi đổi sáng (plan §2.10)
        #[allow(clippy::cast_possible_truncation)]
        let lp = f64::from(perceptual_luma(&DRT_V1, rgb.map(|v| v as f32)));
        let [shadows, mids, highlights] = zone_masks(lp, self.blending, self.balance, k);
        let weights = [shadows, mids, highlights, 1.0];
        let mix = |v: [f64; 4]| weights.iter().zip(v).map(|(w, v)| w * v).sum::<f64>();
        let ta = mix(self.tint.map(|t| t[0]));
        let tb = mix(self.tint.map(|t| t[1]));
        let tinted = if ta == 0.0 && tb == 0.0 {
            rgb
        } else {
            let [l, a, b] = work.from_work(rgb);
            work.to_work([l, a + l * k.kappa * ta, b + l * k.kappa * tb])
        };
        let gain = (k.lum_ev * mix(self.lum)).exp2();
        tinted.map(|v| v * gain)
    }
}

#[cfg(test)]
mod tests {
    use super::masks::GRADING_CONSTS;
    use super::*;
    use crate::params::Wheel;
    use literaw_color::oklab::oklab_from_linear_srgb;
    use proptest::prelude::*;

    // TC-UNIT-HSL-006: is_identity đúng cho params mặc định
    #[test]
    fn default_grading_is_identity() {
        assert!(GradingResolved::from_params(&Grading::default()).is_identity());
        let mut g = Grading::default();
        g.mids.s = 20;
        assert!(!GradingResolved::from_params(&g).is_identity());
    }

    // TC-UNIT-HSL-006: GPU uniform 96 B
    #[test]
    fn gpu_uniform_is_96_bytes() {
        assert_eq!(bytemuck::bytes_of(&GradingParamsGpu::zeroed()).len(), 96);
    }

    fn wheel(h: i16, s: i16, l: i16) -> Wheel {
        Wheel { h, s, l }
    }

    fn run(g: &Grading, work: &OklabWork, rgb: Vec3) -> Vec3 {
        GradingResolved::from_params(g).apply(work, &GRADING_CONSTS, rgb)
    }

    // TC-UNIT-CG-001: Shadows 210°/100 trên xám ⇒ Δ(a,b) = L·κ·m_s·dir; bất biến phơi sáng
    #[test]
    fn apply_tints_along_wheel_direction() {
        let work = OklabWork::new().unwrap();
        let g = Grading {
            shadows: wheel(210, 100, 0),
            ..Grading::default()
        };
        // hue Oklab của HSV(210°) = linear sRGB (0, 0.214, 1)
        let azure = oklab_from_linear_srgb([0.0, 0.214_041_140_482, 1.0]);
        let want = azure[2].atan2(azure[1]).to_degrees();
        let mut checked = 0;
        for lightness in [0.2_f64, 0.5, 0.8] {
            for exposure in [1.0, 4.0] {
                let grey = [lightness.powi(3) * exposure; 3];
                #[allow(clippy::cast_possible_truncation)]
                let lp = f64::from(perceptual_luma(&DRT_V1, grey.map(|v| v as f32)));
                let ms = zone_masks(lp, g.blending, g.balance, &GRADING_CONSTS)[0];
                if ms == 0.0 {
                    continue;
                }
                checked += 1;
                let [l, a, b] = work.from_work(grey);
                let [_, a2, b2] = work.from_work(run(&g, &work, grey));
                let (da, db) = (a2 - a, b2 - b);
                assert!((db.atan2(da).to_degrees() - want).abs() <= 0.5);
                assert!((da.hypot(db) / l - 0.15 * ms).abs() < 1e-4);
            }
        }
        assert!(checked >= 2);
    }

    // TC-UNIT-CG-001: Global cộng đều mọi L
    #[test]
    fn global_tint_is_uniform_over_lightness() {
        let work = OklabWork::new().unwrap();
        let g = Grading {
            global: wheel(30, 50, 0),
            ..Grading::default()
        };
        for lightness in [0.2_f64, 0.5, 0.8, 1.5] {
            let grey = [lightness.powi(3); 3];
            let [l, a, b] = work.from_work(grey);
            let [_, a2, b2] = work.from_work(run(&g, &work, grey));
            assert!(((a2 - a).hypot(b2 - b) / l - 0.075).abs() < 1e-4);
        }
    }

    // TC-UNIT-CG-002: lum +100 toàn cục = +0,5 EV; mặc định giữ nguyên bit
    #[test]
    fn lum_is_half_stop_and_default_is_bit_identical() {
        let work = OklabWork::new().unwrap();
        let rgb = [0.3, 0.2, 0.1];
        let same = run(&Grading::default(), &work, rgb);
        assert_eq!(same.map(f64::to_bits), rgb.map(f64::to_bits));
        let g = Grading {
            global: wheel(0, 0, 100),
            ..Grading::default()
        };
        for (out, v) in run(&g, &work, rgb).iter().zip(rgb) {
            assert!((out - v * 2f64.sqrt()).abs() < 1e-12);
        }
    }

    /// Độ dốc log-log nhỏ nhất của ramp xám 2⁻¹²…2⁸ qua N12 (bước 1/32 EV).
    fn min_slope(g: &Grading, work: &OklabWork) -> f64 {
        let resolved = GradingResolved::from_params(g);
        let luma = |i: i32| {
            let x = (f64::from(i) / 32.0).exp2();
            let [red, green, blue] = resolved.apply(work, &GRADING_CONSTS, [x; 3]);
            (0.2627 * red + 0.6780 * green + 0.0593 * blue).log2()
        };
        let mut prev = luma(-12 * 32);
        let mut min = f64::INFINITY;
        for i in -12 * 32 + 1..=8 * 32 {
            let next = luma(i);
            min = min.min((next - prev) * 32.0);
            prev = next;
        }
        min
    }

    fn lum_grading([s, m, h, global]: [i16; 4], blending: i16, balance: i16) -> Grading {
        Grading {
            shadows: wheel(0, 0, s),
            mids: wheel(0, 0, m),
            highlights: wheel(0, 0, h),
            global: wheel(0, 0, global),
            blending,
            balance,
        }
    }

    // TC-UNIT-CG-002: trường hợp xấu nhất — mọi góc l = ±100, blending 0 (dốc nhất), mọi balance
    #[test]
    fn ramp_slope_holds_at_extremes() {
        let work = OklabWork::new().unwrap();
        let mut worst = f64::INFINITY;
        for corner in 0..8 {
            let l = [1, 2, 4].map(|bit| if corner & bit == 0 { -100 } else { 100 });
            for balance in -100..=100 {
                let g = lum_grading([l[0], l[1], l[2], 0], 0, balance);
                worst = worst.min(min_slope(&g, &work));
            }
        }
        println!("worst slope {worst}");
        assert!(worst >= 0.25, "{worst}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        // TC-UNIT-CG-002: độ dốc log-log ≥ 0,25 với tổ hợp lum/blending/balance ngẫu nhiên
        #[test]
        fn ramp_slope_is_at_least_a_quarter(
            l in proptest::array::uniform4(-100_i16..=100),
            blending in 0_i16..=100,
            balance in -100_i16..=100,
        ) {
            let work = OklabWork::new().unwrap();
            let slope = min_slope(&lum_grading(l, blending, balance), &work);
            prop_assert!(slope >= 0.25, "{}", slope);
        }
    }
}
