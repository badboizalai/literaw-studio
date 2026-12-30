//! MLS similarity/rigid, f64 (`warp-math.md` §2; Schaefer, McPhail & Warren 2006).
#![allow(clippy::many_single_char_names)] // ký hiệu theo contract
use super::{ControlSet, V2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MlsMode {
    Similarity,
    Rigid,
}

/// `M(v) − v` của phép MLS `from → to`.
///
/// Dạng số phức tương đương contract: `M(v) = t* + a·(v − f*)`, `a = Σw·conj(f̂)·t̂ / Σw·|f̂|²`
/// (rigid: `a/|a|`). Toạ độ lấy quanh `v` nên không mất chữ số khi một trọng số áp đảo, và
/// `from = to` cho đúng 0.
pub(super) fn mls_offset(from: &[V2], to: &[V2], v: V2, eps: f64, mode: MlsMode) -> V2 {
    let (mut sum, mut f, mut t) = (0.0, V2::default(), V2::default());
    let (mut ff, mut re, mut im) = (0.0, 0.0, 0.0);
    for (&a, &b) in from.iter().zip(to) {
        let (a, b) = (a - v, b - v);
        let r2 = a.dot(a);
        let w = 1.0 / (r2 + eps);
        sum += w;
        f = f + a * w;
        t = t + b * w;
        ff += w * r2;
        re += w * a.dot(b);
        im += w * (a.x * b.y - a.y * b.x);
    }
    if sum == 0.0 {
        return V2::default(); // không có điểm điều khiển
    }
    let k = 1.0 / sum;
    let (f, t) = (f * k, t * k);
    let (re, im) = (re * k - f.dot(t), im * k - (f.x * t.y - f.y * t.x));
    let s = match mode {
        MlsMode::Similarity => ff * k - f.dot(f),
        MlsMode::Rigid => re.hypot(im),
    };
    // mọi điểm trùng nhau (hoặc ‖f⃗‖ ≈ 0) ⇒ tịnh tiến
    let (re, im) = if s < 1e-9 {
        (1.0, 0.0)
    } else {
        (re / s, im / s)
    };
    t - V2::new(re * f.x - im * f.y, re * f.y + im * f.x)
}

/// Ánh xạ ngược `b(v)`, đích → nguồn, MLS similarity.
#[must_use]
pub fn mls_similarity_inverse(c: &ControlSet, v: V2, eps: f64) -> V2 {
    v + mls_offset(&c.q, &c.p, v, eps, MlsMode::Similarity)
}

/// Ánh xạ ngược `b(v)`, đích → nguồn, MLS rigid.
#[must_use]
pub fn mls_rigid_inverse(c: &ControlSet, v: V2, eps: f64) -> V2 {
    v + mls_offset(&c.q, &c.p, v, eps, MlsMode::Rigid)
}

/// Ánh xạ thuận `f(v)`, nguồn → đích, cho 478 landmark và mẫu đường thẳng.
///
/// Nội suy độc lập với `b`, không phải nghịch đảo của nó (số đo ở CHG-0093).
#[must_use]
pub fn mls_forward(c: &ControlSet, points: &[V2], eps: f64, mode: MlsMode) -> Vec<V2> {
    points
        .iter()
        .map(|&v| v + mls_offset(&c.p, &c.q, v, eps, mode))
        .collect()
}
