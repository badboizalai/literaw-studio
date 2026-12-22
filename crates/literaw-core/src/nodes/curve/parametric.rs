//! SPEC-P06 — Parametric curve 9 nút (REQ-P06-05, plan §2.5).

use super::CurveConsts;
use super::pchip::Pchip;

#[derive(Debug, Clone, PartialEq)]
pub struct ParametricCurve {
    /// `None` khi mọi a = 0 (đồng nhất).
    inner: Option<Pchip>,
}

impl ParametricCurve {
    /// Nhận `i16`/splits khớp `literaw_core::params::Parametric` đã validate:
    /// -100..=100, splits tăng nghiêm ngặt trong (0, 1).
    #[must_use]
    #[allow(clippy::many_single_char_names)] // ký hiệu theo plan §2.5
    pub fn new(
        highlights: i16,
        lights: i16,
        darks: i16,
        shadows: i16,
        splits: [f32; 3],
        k: &CurveConsts,
    ) -> Self {
        let a = [shadows, darks, lights, highlights];
        if a == [0; 4] {
            return Self { inner: None };
        }
        let [s1, s2, s3] = splits.map(f64::from);
        let edge = [0.0, s1, s2, s3, 1.0];
        let w: [f64; 4] = std::array::from_fn(|r| edge[r + 1] - edge[r]);
        let delta: [f64; 4] = std::array::from_fn(|r| k.lambda * (f64::from(a[r]) / 100.0) * w[r]);

        let mut xs = vec![0.0];
        let mut ys = vec![0.0];
        for r in 0..4 {
            let c = 0.5 * (edge[r] + edge[r + 1]);
            xs.push(c);
            ys.push(c + delta[r]);
            if r < 3 {
                // Kẹp theo vùng hẹp hơn để nút vẫn tăng nghiêm ngặt.
                let m = k.lambda * w[r].min(w[r + 1]);
                let d = f64::midpoint(delta[r], delta[r + 1]).clamp(-m, m);
                xs.push(edge[r + 1]);
                ys.push(edge[r + 1] + d);
            }
        }
        xs.push(1.0);
        ys.push(1.0);
        Self {
            inner: Some(Pchip::from_knots(xs, ys)),
        }
    }

    /// Ngoài [0, 1]: hằng như PCHIP, trừ khi đồng nhất (trả `q`).
    #[must_use]
    pub fn eval(&self, q: f64) -> f64 {
        self.inner.as_ref().map_or(q, |p| p.eval(q))
    }
}
