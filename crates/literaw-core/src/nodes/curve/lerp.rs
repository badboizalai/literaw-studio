//! SPEC-P06 — Amount `lerp_points` (REQ-P06-11, plan §2.8) cho SPEC-L01.

use super::MAX_POINTS;
use super::pchip::Pchip;
use crate::params::CurvePoints;

/// `C(x)` của một đường cong; `None` (rỗng) ⇒ đồng nhất.
fn eval(p: Option<&Pchip>, x: f64) -> f64 {
    p.map_or(x, |p| p.eval(x))
}

fn non_decreasing(pts: &CurvePoints) -> bool {
    pts.windows(2).all(|w| w[1][1] >= w[0][1])
}

/// `lerp(A, B, t)`; `[]` khi kết quả đồng nhất. Đầu vào đã qua validate P02.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn lerp_points(a: &CurvePoints, b: &CurvePoints, t: f64) -> CurvePoints {
    let (pa, pb) = (Pchip::new(a), Pchip::new(b));
    let mut xs: Vec<f64> = a
        .iter()
        .chain(b.iter())
        .map(|p| f64::from(p[0]))
        .chain([0.0, 1.0])
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    if xs.len() > MAX_POINTS {
        xs = (0..MAX_POINTS)
            .map(|i| i as f64 / (MAX_POINTS - 1) as f64)
            .collect();
    }
    let mut ys: Vec<f64> = xs
        .iter()
        .map(|&x| (1.0 - t) * eval(pa.as_ref(), x) + t * eval(pb.as_ref(), x))
        .collect();
    if t > 1.0 {
        for y in &mut ys {
            *y = y.clamp(0.0, 1.0);
        }
        if non_decreasing(a) && non_decreasing(b) {
            for i in 1..ys.len() {
                ys[i] = ys[i].max(ys[i - 1]);
            }
        }
    }
    if xs.iter().zip(&ys).all(|(x, y)| (y - x).abs() <= 1e-6) {
        return vec![];
    }
    xs.iter()
        .zip(&ys)
        .map(|(&x, &y)| [x as f32, y as f32])
        .collect()
}
