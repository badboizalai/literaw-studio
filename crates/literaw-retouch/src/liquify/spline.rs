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
/// Nghịch đảo bề rộng dải chuyển tiếp theo bán kính elip chuẩn hóa (CHG-0102).
const WINDOW_SCALE: f64 = 32.0;

/// Trường B-spline của một [`FieldGrid`], nội suy đúng nút trong lõi elip.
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

    /// Hệ số đã prefilter, thứ tự hàng với một ô viền ở mỗi phía.
    #[must_use]
    pub fn coefficients(&self) -> &[V2] {
        &self.coef
    }

    /// Số ô lưới trên mỗi px, theo x̂ và ŷ.
    fn per_px(&self) -> [f64; 2] {
        let cells = (self.n - 1) as f64;
        [
            cells / (2.0 * ELLIPSE.x * self.frame.w),
            cells / (2.0 * ELLIPSE.y * self.frame.h),
        ]
    }

    /// `[u, ∂b/∂x̂, ∂b/∂ŷ]` tại một điểm px; `u = 0` ngoài elip.
    fn sample(&self, v: V2) -> [V2; 3] {
        let last = (self.n - 1) as f64;
        let f = self.frame.to_face(v);
        let [x, y] = [f.x / ELLIPSE.x, f.y / ELLIPSE.y];
        let (weight, slope) = ellipse_window(x, y);
        if weight <= 0.0 {
            return [V2::default(), self.frame.x_hat, self.frame.y_hat];
        }
        let g = [x, y].map(|t| (t + 1.0) * 0.5 * last);
        let cell = g.map(|t| t.floor().min(last - 1.0));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // trong [0, n − 2]
        let [i, j] = cell.map(|t| t as usize);
        let [sx, sy] = self.per_px();
        let (wx, dx) = basis(g[0] - cell[0]);
        let (wy, dy) = basis(g[1] - cell[1]);
        let [mut u, mut ux, mut uy] = [V2::default(); 3];
        for b in 0..4 {
            let row = &self.coef[(j + b) * (self.n + 2) + i..][..4];
            for (a, &c) in row.iter().enumerate() {
                u = u + c * (wx[a] * wy[b]);
                ux = ux + c * (dx[a] * wy[b] * sx);
                uy = uy + c * (wx[a] * dy[b] * sy);
            }
        }
        [
            u * weight,
            self.frame.x_hat + ux * weight + u * (slope * x / (ELLIPSE.x * self.frame.w)),
            self.frame.y_hat + uy * weight + u * (slope * y / (ELLIPSE.y * self.frame.h)),
        ]
    }

    /// `u(v)` áp lên ảnh, px; 0 ngoài elip.
    #[must_use]
    pub fn displacement(&self, v: V2) -> V2 {
        self.sample(v)[0]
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

/// det J của trường có trọng số elip trên lưới mịn gấp 4 (257² với lưới 65²).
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
    let coord = move |k: usize| k as f64 * (2.0 / (fine - 1) as f64) - 1.0;
    let inv_x = 1.0 / (ELLIPSE.x * s.frame.w);
    let inv_y = 1.0 / (ELLIPSE.y * s.frame.h);
    (0..fine * fine).map(move |k| {
        let (i, j) = (k % fine, k / fine);
        let (x, y) = (coord(i), coord(j));
        let (weight, slope) = ellipse_window(x, y);
        if weight <= 0.0 {
            return 1.0;
        }
        let (w, d) = &weights[j % FINE];
        let from = j / FINE * fine + i;
        let radial = if slope < 0.0 {
            sum(&val[from..], fine, w) * slope
        } else {
            V2::default()
        };
        let dx = s.frame.x_hat + sum(&der[from..], fine, w) * weight + radial * (x * inv_x);
        let dy = s.frame.y_hat + sum(&val[from..], fine, d) * (sy * weight) + radial * (y * inv_y);
        cross(dx, dy) / unit
    })
}

/// Trọng số C² và `(dw/dr)/r`, dùng quy tắc đạo hàm tích ở cả hai đường lấy mẫu.
fn ellipse_window(x: f64, y: f64) -> (f64, f64) {
    let radius_sq = x * x + y * y;
    if !(0.0..1.0).contains(&radius_sq) {
        return (0.0, 0.0);
    }
    if radius_sq <= (1.0 - 1.0 / WINDOW_SCALE) * (1.0 - 1.0 / WINDOW_SCALE) {
        return (1.0, 0.0);
    }
    let r = radius_sq.sqrt();
    let t = (1.0 - r) * WINDOW_SCALE;
    let s = 1.0 - t;
    (
        t * t * t * (10.0 + t * (-15.0 + t * 6.0)),
        -30.0 * WINDOW_SCALE * t * t * s * s / r,
    )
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
