//! TPS làm trơn của ánh xạ ngược `q → p`, f64 (`warp-math.md` §2; Bookstein 1989, Wahba 1990).
#![allow(clippy::many_single_char_names)] // ký hiệu theo contract
use super::field::{ELLIPSE, falloff};
use super::{ControlSet, FaceFrame, V2};

/// Hệ số làm trơn cộng vào đường chéo của hệ, đơn vị W² (CHG-0093).
const SMOOTH: f64 = 1e-4;

/// `b(v) − v` của một tập điều khiển, theo toạ độ `(v − c)/W`; hệ số theo px.
#[derive(Debug, Clone)]
pub struct Tps {
    frame: FaceFrame,
    from: Vec<V2>,
    /// Một hệ số cho mỗi điểm điều khiển, rồi phần affine `1, x, y`.
    coef: Vec<V2>,
}

impl Tps {
    #[must_use]
    pub fn new(frame: &FaceFrame, c: &ControlSet) -> Self {
        let from: Vec<V2> = c.q.iter().map(|&q| unit(frame, q)).collect();
        let d: Vec<V2> = c.p.iter().zip(&c.q).map(|(&p, &q)| p - q).collect();
        Self {
            frame: *frame,
            coef: solve_system(&from, &d),
            from,
        }
    }

    /// `u(v) = (b(v) − v)·φ(r)` tại một điểm px bất kỳ; 0 khi r ≥ 1.
    #[must_use]
    pub fn displacement(&self, v: V2) -> V2 {
        let f = self.frame.to_face(v);
        let phi = falloff((f.x / ELLIPSE.x).hypot(f.y / ELLIPSE.y));
        if phi == 0.0 {
            return V2::default();
        }
        let v = unit(&self.frame, v);
        let (bumps, affine) = self.coef.split_at(self.from.len());
        let mut u = affine[0] + affine[1] * v.x + affine[2] * v.y;
        for (&p, &k) in self.from.iter().zip(bumps) {
            u = u + k * kernel(p - v);
        }
        u * phi
    }
}

fn unit(frame: &FaceFrame, v: V2) -> V2 {
    (v - frame.c) * (1.0 / frame.w)
}

/// `r² ln r`.
fn kernel(d: V2) -> f64 {
    let r2 = d.dot(d);
    if r2 > 0.0 { 0.5 * r2 * r2.ln() } else { 0.0 }
}

/// Hệ đặc `[K + SMOOTH·I, P; Pᵀ, 0]·coef = [d; 0]`, khử Gauss có chọn trụ.
///
/// 24 neo elip không thẳng hàng nên hệ luôn khả nghịch.
fn solve_system(from: &[V2], d: &[V2]) -> Vec<V2> {
    let n = from.len();
    let m = n + 3;
    let cols = m + 2;
    let mut a = vec![0.0; m * cols];
    for (i, (&f, d)) in from.iter().zip(d).enumerate() {
        for (j, &g) in from.iter().enumerate() {
            a[i * cols + j] = kernel(f - g);
        }
        a[i * cols + i] = SMOOTH;
        for (k, t) in [1.0, f.x, f.y].into_iter().enumerate() {
            a[i * cols + n + k] = t;
            a[(n + k) * cols + i] = t;
        }
        a[i * cols + m] = d.x;
        a[i * cols + m + 1] = d.y;
    }
    for c in 0..m {
        let size = |r: usize| a[r * cols + c].abs();
        let pivot = (c..m)
            .max_by(|&i, &j| size(i).total_cmp(&size(j)))
            .unwrap_or(c);
        if pivot != c {
            let (top, low) = a.split_at_mut(pivot * cols);
            top[c * cols..(c + 1) * cols].swap_with_slice(&mut low[..cols]);
        }
        let (top, low) = a.split_at_mut((c + 1) * cols);
        let row = &top[c * cols + c..];
        for r in low.chunks_exact_mut(cols) {
            let r = &mut r[c..];
            let f = r[0] / row[0];
            for (x, y) in r.iter_mut().zip(row) {
                *x -= f * y;
            }
        }
    }
    let mut x = vec![V2::default(); m];
    for i in (0..m).rev() {
        let row = &a[i * cols..(i + 1) * cols];
        let rest = (i + 1..m).fold(V2::default(), |s, j| s + x[j] * row[j]);
        x[i] = (V2::new(row[m], row[m + 1]) - rest) * (1.0 / row[i]);
    }
    x
}
