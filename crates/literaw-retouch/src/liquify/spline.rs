//! Trường B-spline lập phương trên lưới, det J và ánh xạ thuận (`warp-math.md` §2–4).
#![allow(
    clippy::cast_precision_loss, // chỉ số lưới 257²
    clippy::many_single_char_names // ký hiệu theo contract
)]
use super::field::ELLIPSE;
use super::{FaceFrame, FieldGrid, V2};

/// Số mẫu det J trong mỗi ô lưới, mỗi chiều: 65² nút → 257² điểm kiểm.
const FINE: usize = 4;
/// Newton dừng khi sai số dưới mức này, px.
const TOLERANCE: f64 = 1e-6;

/// Trường nội suy đúng giá trị nút của một [`FieldGrid`].
#[derive(Debug, Clone)]
pub struct FieldSpline {
    frame: FaceFrame,
    n: usize,
    /// Hệ số `(n+2)²`: lưới cộng một viền ngoài mỗi phía.
    coef: Vec<V2>,
}

impl FieldSpline {
    #[must_use]
    pub fn new(grid: &FieldGrid) -> Self {
        let n = usize::from(grid.n);
        let side = n + 2;
        let mut coef = vec![V2::default(); side * side];
        for (row, u) in coef[side..].chunks_exact_mut(side).zip(grid.u.chunks(n)) {
            for (c, &[x, y]) in row[1..].iter_mut().zip(u) {
                *c = V2::new(x.into(), y.into());
            }
        }
        for j in 1..=n {
            prefilter(&mut coef, j * side, 1, n);
        }
        for i in 0..side {
            prefilter(&mut coef, i, side, n);
        }
        Self {
            frame: grid.frame,
            n,
            coef,
        }
    }

    /// Số ô lưới trên mỗi px, theo x̂ và ŷ.
    fn per_px(&self) -> [f64; 2] {
        let cells = (self.n - 1) as f64;
        [
            cells / (2.0 * ELLIPSE.x * self.frame.w),
            cells / (2.0 * ELLIPSE.y * self.frame.h),
        ]
    }

    /// `[u, ∂b/∂x̂, ∂b/∂ŷ]` tại một điểm px; `u = 0` ngoài hộp lưới.
    fn sample(&self, v: V2) -> [V2; 3] {
        let mut out = [V2::default(), self.frame.x_hat, self.frame.y_hat];
        let last = (self.n - 1) as f64;
        let f = self.frame.to_face(v);
        let g = [f.x / ELLIPSE.x, f.y / ELLIPSE.y].map(|t| (t + 1.0) * 0.5 * last);
        if !g.iter().all(|t| (0.0..=last).contains(t)) {
            return out;
        }
        let cell = g.map(|t| t.floor().min(last - 1.0));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // trong [0, n − 2]
        let [i, j] = cell.map(|t| t as usize);
        let [sx, sy] = self.per_px();
        let (wx, dx) = basis(g[0] - cell[0]);
        let (wy, dy) = basis(g[1] - cell[1]);
        for b in 0..4 {
            let row = &self.coef[(j + b) * (self.n + 2) + i..][..4];
            for (a, &c) in row.iter().enumerate() {
                out[0] = out[0] + c * (wx[a] * wy[b]);
                out[1] = out[1] + c * (dx[a] * wy[b] * sx);
                out[2] = out[2] + c * (wx[a] * dy[b] * sy);
            }
        }
        out
    }

    /// Ánh xạ ngược áp lên ảnh, đích → nguồn: `b(v) = v + u(v)`.
    #[must_use]
    pub fn inverse(&self, v: V2) -> V2 {
        v + self.sample(v)[0]
    }

    /// Ánh xạ thuận `f`, nguồn → đích: nghiệm `v` của `b(v) = p` (Newton).
    ///
    /// Chỉ có nghĩa khi trường không gập ([`super::jacobian_ok`]).
    #[must_use]
    pub fn forward(&self, p: V2) -> V2 {
        let mut v = p;
        for _ in 0..30 {
            let [u, x, y] = self.sample(v);
            let e = v + u - p;
            let det = cross(x, y);
            if e.norm() < TOLERANCE || det == 0.0 {
                break;
            }
            let step = self.frame.x_hat * cross(e, y) + self.frame.y_hat * cross(x, e);
            v = v - step * (1.0 / det);
        }
        v
    }
}

/// det J của `b(v) = v + u(v)` từ đạo hàm B-spline trên lưới mịn gấp 4 (257² với lưới 65²).
pub fn jacobians(grid: &FieldGrid) -> impl Iterator<Item = f64> {
    let s = FieldSpline::new(grid);
    let side = s.n + 2;
    let fine = (s.n - 1) * FINE + 1;
    let [sx, sy] = s.per_px();
    let weights: [_; FINE] = std::array::from_fn(|k| basis(k as f64 / FINE as f64));
    // Mẫu cuối mỗi chiều chỉ còn ba hệ số; trọng số thứ tư ở đó bằng 0.
    let sum = |c: &[V2], step: usize, w: &[f64; 4]| {
        let taps = c.iter().step_by(step).zip(w);
        taps.fold(V2::default(), |m, (&c, &w)| m + c * w)
    };
    // Tách được: theo hàng một lần, rồi theo cột cho từng điểm.
    let (mut val, mut der) = (Vec::new(), Vec::new());
    for row in s.coef.chunks_exact(side) {
        for i in 0..fine {
            let (w, d) = &weights[i % FINE];
            let taps = &row[i / FINE..side.min(i / FINE + 4)];
            val.push(sum(taps, 1, w));
            der.push(sum(taps, 1, d) * sx);
        }
    }
    let unit = cross(s.frame.x_hat, s.frame.y_hat);
    (0..fine * fine).map(move |k| {
        let (i, j) = (k % fine, k / fine);
        let (w, d) = &weights[j % FINE];
        let from = j / FINE * fine + i;
        let x = s.frame.x_hat + sum(&der[from..], fine, w);
        let y = s.frame.y_hat + sum(&val[from..], fine, d) * sy;
        cross(x, y) / unit
    })
}

fn cross(a: V2, b: V2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Trọng số B-spline lập phương đều và đạo hàm theo ô.
fn basis(t: f64) -> ([f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    (
        [
            s * s * s / 6.0,
            (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
            (3.0 * s * s * s - 6.0 * s * s + 4.0) / 6.0,
            t * t * t / 6.0,
        ],
        [
            -s * s / 2.0,
            (3.0 * t * t - 4.0 * t) / 2.0,
            (4.0 * s - 3.0 * s * s) / 2.0,
            t * t / 2.0,
        ],
    )
}

/// Giải `(c₋₁ + 4c₀ + c₁)/6 = u` trên một hàng hay cột (Thomas), biên tự nhiên `c″ = 0`:
/// `c₀ = u₀` và hệ số viền bằng `2c₀ − c₁`. `c[start]` là ô viền đầu tiên.
fn prefilter(c: &mut [V2], start: usize, step: usize, n: usize) {
    let at = |i: usize| start + i * step;
    let mut gain = vec![0.0; n + 1];
    for i in 2..n {
        gain[i] = 1.0 / (4.0 - gain[i - 1]);
        // c₀ = u₀ đã biết nên vế phải của hàng đầu trừ thẳng nó
        c[at(i)] = (c[at(i)] * 6.0 - c[at(i - 1)]) * gain[i];
    }
    for i in (2..n).rev() {
        // hàng cuối: hệ số kế tiếp là c_{n−1} = u_{n−1} đã biết
        c[at(i)] = c[at(i)] - c[at(i + 1)] * gain[i];
    }
    c[at(0)] = c[at(1)] * 2.0 - c[at(2)];
    c[at(n + 1)] = c[at(n)] * 2.0 - c[at(n - 1)];
}
