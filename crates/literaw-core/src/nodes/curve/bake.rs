//! SPEC-P06 — Fade, hợp thành, bake 3×4096 và tra LUT (REQ-P06-06/-07/-10, plan §2.6–2.7).

use super::parametric::ParametricCurve;
use super::pchip::Pchip;
use super::{CURVE_CONSTS, CurveConsts, CurveSamples, LUT_SIZE};
use crate::params::Curve;

#[derive(Debug, Clone, PartialEq)]
pub struct CurveResolved {
    pub parametric: ParametricCurve,
    pub rgb: Option<Pchip>,
    pub ch: [Option<Pchip>; 3],
    pub fade_b: f64,
}

impl CurveResolved {
    /// `c` đã qua validate P02.
    #[must_use]
    pub fn from_params(c: &Curve, k: &CurveConsts) -> Self {
        let p = &c.parametric;
        Self {
            parametric: ParametricCurve::new(
                p.highlights,
                p.lights,
                p.darks,
                p.shadows,
                p.splits,
                k,
            ),
            rgb: Pchip::new(&c.rgb),
            ch: [&c.r, &c.g, &c.b].map(Pchip::new),
            fade_b: k.fade_k * f64::from(c.lift_blacks) / 100.0,
        }
    }

    /// true ⇒ node N09 bị bỏ qua (REQ-P06-10).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        let neutral = ParametricCurve::new(0, 0, 0, 0, [0.25, 0.5, 0.75], &CURVE_CONSTS);
        self.parametric == neutral
            && self.rgb.is_none()
            && self.ch.iter().all(Option::is_none)
            && self.fade_b == 0.0
    }

    /// F ∘ `C_rgb` ∘ P, phần chung của 3 kênh.
    fn shared(&self, q: f64) -> f64 {
        let v = self.parametric.eval(q);
        let v = self.rgb.as_ref().map_or(v, |p| p.eval(v));
        self.fade_b + (1.0 - self.fade_b) * v
    }

    fn channel(&self, c: usize, v: f64) -> f64 {
        self.ch[c].as_ref().map_or(v, |p| p.eval(v))
    }

    /// `L_c(q)` = `C_c(F(C_rgb(P(q))))` — f64 tham chiếu; `c` ∈ 0..3.
    #[must_use]
    pub fn eval_channel(&self, c: usize, q: f64) -> f64 {
        self.channel(c, self.shared(q))
    }

    /// 3 × 4096 f32, thứ tự [R..., G..., B...].
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    #[allow(clippy::large_stack_arrays)] // 48 KiB tạm trên stack là chấp nhận được
    pub fn bake(&self) -> Box<[f32; 3 * LUT_SIZE]> {
        let mut lut = Box::new([0.0; 3 * LUT_SIZE]);
        for i in 0..LUT_SIZE {
            let v = self.shared(i as f64 / (LUT_SIZE - 1) as f64);
            for c in 0..3 {
                lut[c * LUT_SIZE + i] = self.channel(c, v) as f32;
            }
        }
        lut
    }
}

impl CurveResolved {
    /// 257 mẫu tại i/256 cho UI (REQ-P06-12): cùng `shared`/`channel` với `bake`, không nội suy lại.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn sample_257(&self) -> CurveSamples {
        let at = |f: &dyn Fn(f64) -> f64| -> Vec<f32> {
            (0..=256).map(|i| f(f64::from(i) / 256.0) as f32).collect()
        };
        CurveSamples {
            rgb: at(&|q| self.shared(q)),
            r: at(&|q| self.eval_channel(0, q)),
            g: at(&|q| self.eval_channel(1, q)),
            b: at(&|q| self.eval_channel(2, q)),
        }
    }
}

/// Tra LUT với nội suy/ngoại suy tuyến tính (plan §2.7) — CPU reference cho WGSL.
/// `lut` là kết quả `bake`; `channel` ∈ 0..3.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn lut_lookup(lut: &[f32], channel: usize, q: f32) -> f32 {
    let l = &lut[channel * LUT_SIZE..][..LUT_SIZE];
    let last = LUT_SIZE - 1;
    let scale = last as f32;
    if q <= 0.0 {
        l[0] + q * (l[1] - l[0]) * scale
    } else if q >= 1.0 {
        l[last] + (q - 1.0) * (l[last] - l[last - 1]) * scale
    } else {
        let t = q * scale;
        let i = (t as usize).min(last - 1);
        l[i] + (t - i as f32) * (l[i + 1] - l[i])
    }
}
