//! SPEC-P06 — PCHIP (REQ-P06-03, plan §2.4) và `check_points` (REQ-P06-04).

use super::MAX_POINTS;
use crate::params::CurvePoints;

/// Hermite bậc 3 từng đoạn, hệ số góc Fritsch–Butland; hằng ngoài `[x_0, x_n]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Pchip {
    xs: Vec<f64>,
    ys: Vec<f64>,
    ds: Vec<f64>,
}

impl Pchip {
    /// `pts` đã qua validate P02 (x tăng nghiêm ngặt, 2..=16 điểm, trong [0,1]).
    /// Rỗng ⇒ `None` (đồng nhất).
    #[must_use]
    pub fn new(pts: &CurvePoints) -> Option<Self> {
        if pts.is_empty() {
            return None;
        }
        let xs: Vec<f64> = pts.iter().map(|p| f64::from(p[0])).collect();
        let ys: Vec<f64> = pts.iter().map(|p| f64::from(p[1])).collect();
        Some(Self::from_knots(xs, ys))
    }

    /// Nút f64 (x tăng nghiêm ngặt, ≥ 2): parametric cần, f32 làm trùng nút ở vùng rất hẹp.
    pub(super) fn from_knots(xs: Vec<f64>, ys: Vec<f64>) -> Self {
        let ds = slopes(&xs, &ys);
        Self { xs, ys, ds }
    }

    /// NaN → NaN.
    #[must_use]
    #[allow(clippy::many_single_char_names)] // ký hiệu theo plan §2.4
    pub fn eval(&self, x: f64) -> f64 {
        let n = self.xs.len() - 1;
        if x.is_nan() {
            return x;
        }
        if x <= self.xs[0] {
            return self.ys[0];
        }
        if x >= self.xs[n] {
            return self.ys[n];
        }
        let k = self.xs.partition_point(|&v| v <= x) - 1;
        let h = self.xs[k + 1] - self.xs[k];
        let t = (x - self.xs[k]) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * self.ys[k]
            + (t3 - 2.0 * t2 + t) * h * self.ds[k]
            + (-2.0 * t3 + 3.0 * t2) * self.ys[k + 1]
            + (t3 - t2) * h * self.ds[k + 1]
    }

    #[must_use]
    pub fn is_non_decreasing_data(&self) -> bool {
        self.ys.windows(2).all(|w| w[1] >= w[0])
    }
}

fn slopes(xs: &[f64], ys: &[f64]) -> Vec<f64> {
    let h: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let delta: Vec<f64> = ys
        .windows(2)
        .zip(&h)
        .map(|(w, h)| (w[1] - w[0]) / h)
        .collect();
    let n = h.len();
    match n {
        0 => return vec![0.0],
        1 => return vec![delta[0]; 2],
        _ => {}
    }
    let mut d = vec![0.0; n + 1];
    for k in 1..n {
        if delta[k - 1] * delta[k] > 0.0 {
            let w1 = 2.0 * h[k] + h[k - 1];
            let w2 = h[k] + 2.0 * h[k - 1];
            d[k] = (w1 + w2) / (w1 / delta[k - 1] + w2 / delta[k]);
        }
    }
    d[0] = end_slope(h[0], h[1], delta[0], delta[1]);
    d[n] = end_slope(h[n - 1], h[n - 2], delta[n - 1], delta[n - 2]);
    d
}

/// Công thức 3 điểm bảo toàn hình dạng; `h0`/`d0` thuộc đoạn sát đầu mút.
fn end_slope(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    // `f64::signum(0.0)` = 1 nên cần dấu ba giá trị.
    let sign = |v: f64| i8::from(v > 0.0) - i8::from(v < 0.0);
    let d = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if sign(d) != sign(d0) {
        0.0
    } else if sign(d0) != sign(d1) && d.abs() > 3.0 * d0.abs() {
        3.0 * d0
    } else {
        d
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CurveError {
    #[error("max_items")]
    TooManyPoints,
    #[error("single_point")]
    SinglePoint,
    #[error("strictly_increasing")]
    NotStrictlyIncreasing,
    #[error("out_of_range")]
    OutOfRange,
    #[error("non_finite")]
    NonFinite,
}

/// Kiểm tra `curve.<kênh>` (REQ-P06-04); không từ chối y giảm (Q-P06-02).
///
/// # Errors
/// (index điểm lỗi đầu tiên, lỗi); lỗi cả mảng dùng index 0 (`SinglePoint`) hoặc 16
/// (`TooManyPoints`).
pub fn check_points(pts: &CurvePoints) -> Result<(), (usize, CurveError)> {
    if pts.len() > MAX_POINTS {
        return Err((MAX_POINTS, CurveError::TooManyPoints));
    }
    for (i, p) in pts.iter().enumerate() {
        for v in p {
            if !v.is_finite() {
                return Err((i, CurveError::NonFinite));
            }
            if !(0.0..=1.0).contains(v) {
                return Err((i, CurveError::OutOfRange));
            }
        }
    }
    if pts.len() == 1 {
        return Err((0, CurveError::SinglePoint));
    }
    if let Some(i) = pts.windows(2).position(|w| w[1][0] <= w[0][0]) {
        return Err((i + 1, CurveError::NotStrictlyIncreasing));
    }
    Ok(())
}
