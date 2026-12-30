//! MLS similarity/rigid, TPS, lưới N×N với falloff và nội suy B-spline lập phương.
use crate::{P2, face::Control, smoothstep};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Similarity,
    /// Similarity với trọng số `w²` (1/r⁴): phương án ngoài contract.
    SimilarityW2,
    Rigid,
    Tps,
}

/// Ánh xạ nội suy `from → to`. Ánh xạ ngược của contract: `from = q`, `to = p`.
pub struct Map {
    method: Method,
    eps: f64,
    from: [Vec<f64>; 2],
    to: [Vec<f64>; 2],
    /// TPS: n hệ số + phần affine (1, x, y) của `to − from`.
    tps: Vec<P2>,
}

impl Map {
    /// `eps` = ε (đơn vị W²); với TPS là hệ số làm trơn cộng vào đường chéo (0 = nội suy đúng).
    pub fn new(method: Method, eps: f64, pairs: &[(P2, P2)]) -> Self {
        Self {
            method,
            eps,
            from: [0, 1].map(|k| pairs.iter().map(|c| c.0[k]).collect()),
            to: [0, 1].map(|k| pairs.iter().map(|c| c.1[k]).collect()),
            tps: if method == Method::Tps {
                solve_tps(pairs, eps)
            } else {
                Vec::new()
            },
        }
    }

    pub fn inverse(method: Method, eps: f64, c: &[Control]) -> Self {
        let pairs: Vec<_> = c.iter().map(|c| (c.q, c.p)).collect();
        Self::new(method, eps, &pairs)
    }

    pub fn forward(method: Method, eps: f64, c: &[Control]) -> Self {
        let pairs: Vec<_> = c.iter().map(|c| (c.p, c.q)).collect();
        Self::new(method, eps, &pairs)
    }

    pub fn at(&self, v: P2) -> P2 {
        if self.method == Method::Tps {
            self.tps_at(v)
        } else {
            self.mls_at(v)
        }
    }

    /// Dạng số phức tương đương contract §2: `b = p* + a·(v − q*)`, `a = Σw·conj(q̂)·p̂ / Σw|q̂|²`.
    /// Tổng lấy quanh `v` nên không mất chữ số khi một trọng số áp đảo.
    fn mls_at(&self, v: P2) -> P2 {
        let square = self.method == Method::SimilarityW2;
        let mut acc = [0.0; 8];
        let from = self.from[0].iter().zip(&self.from[1]);
        let to = self.to[0].iter().zip(&self.to[1]);
        for ((fx, fy), (tx, ty)) in from.zip(to) {
            let (qx, qy, px, py) = (fx - v[0], fy - v[1], tx - v[0], ty - v[1]);
            let r2 = qx * qx + qy * qy;
            let mut w = 1.0 / (r2 + self.eps);
            if square {
                w *= w;
            }
            acc[0] += w;
            acc[1] += w * qx;
            acc[2] += w * qy;
            acc[3] += w * px;
            acc[4] += w * py;
            acc[5] += w * r2;
            acc[6] += w * (qx * px + qy * py);
            acc[7] += w * (qx * py - qy * px);
        }
        let [_, qx, qy, px, py, qq, re, im] = acc.map(|a| a / acc[0]);
        let a = [re - (qx * px + qy * py), im - (qx * py - qy * px)];
        let s = if self.method == Method::Rigid {
            a[0].hypot(a[1])
        } else {
            qq - (qx * qx + qy * qy)
        };
        let a = if s < 1e-18 {
            [1.0, 0.0]
        } else {
            a.map(|t| t / s)
        };
        [
            v[0] + px - (a[0] * qx - a[1] * qy),
            v[1] + py - (a[0] * qy + a[1] * qx),
        ]
    }

    fn tps_at(&self, v: P2) -> P2 {
        let n = self.from[0].len();
        let (c, x, y) = (self.tps[n], self.tps[n + 1], self.tps[n + 2]);
        let mut u = [0, 1].map(|k| c[k] + x[k] * v[0] + y[k] * v[1]);
        for ((fx, fy), c) in self.from[0].iter().zip(&self.from[1]).zip(&self.tps) {
            let g = kernel((v[0] - fx).powi(2) + (v[1] - fy).powi(2));
            u[0] += c[0] * g;
            u[1] += c[1] * g;
        }
        [v[0] + u[0], v[1] + u[1]]
    }
}

/// `r² ln r`.
fn kernel(r2: f64) -> f64 {
    if r2 > 0.0 { 0.5 * r2 * r2.ln() } else { 0.0 }
}

/// Hệ đặc (n+3)², khử Gauss có chọn trụ.
fn solve_tps(pairs: &[(P2, P2)], smooth: f64) -> Vec<P2> {
    let n = pairs.len();
    let m = n + 3;
    let mut a = vec![vec![0.0; m + 2]; m];
    for (i, (f, to)) in pairs.iter().enumerate() {
        for (j, (g, _)) in pairs.iter().enumerate() {
            a[i][j] = kernel((f[0] - g[0]).powi(2) + (f[1] - g[1]).powi(2));
        }
        a[i][i] = smooth;
        for (k, t) in [1.0, f[0], f[1]].into_iter().enumerate() {
            a[i][n + k] = t;
            a[n + k][i] = t;
        }
        for k in 0..2 {
            a[i][m + k] = to[k] - f[k];
        }
    }
    for c in 0..m {
        let p = (c..m)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .expect("non-empty");
        a.swap(c, p);
        let (top, rest) = a.split_at_mut(c + 1);
        let row = &top[c];
        for r in rest {
            let f = r[c] / row[c];
            for (x, y) in r[c..].iter_mut().zip(&row[c..]) {
                *x -= f * y;
            }
        }
    }
    let mut x = vec![[0.0; 2]; m];
    for i in (0..m).rev() {
        for k in 0..2 {
            let s: f64 = (i + 1..m).map(|j| a[i][j] * x[j][k]).sum();
            x[i][k] = (a[i][m + k] - s) / a[i][i];
        }
    }
    x
}

/// Trường `u` trên lưới n×n phủ hộp `±1,1 × ±0,9·h`, kèm hệ số B-spline đã lọc trước.
pub struct Field {
    pub n: usize,
    pub half: P2,
    pub nodes: Vec<P2>,
    coef: Vec<P2>,
}

/// Bán kính elip chuẩn hóa.
pub fn radius(v: P2, half: P2) -> f64 {
    (v[0] / half[0]).hypot(v[1] / half[1])
}

/// `u(v) = (b(v) − v)·φ(r)`.
pub fn field_at(b: &Map, half: P2, v: P2) -> P2 {
    let f = 1.0 - smoothstep(0.75, 1.0, radius(v, half));
    if f == 0.0 {
        return [0.0; 2];
    }
    let m = b.at(v);
    [(m[0] - v[0]) * f, (m[1] - v[1]) * f]
}

impl Field {
    pub fn solve(b: &Map, h: f64, n: usize) -> Self {
        let mut f = Self {
            n,
            half: [1.1, 0.9 * h],
            nodes: Vec::with_capacity(n * n),
            coef: Vec::new(),
        };
        for j in 0..n {
            for i in 0..n {
                f.nodes
                    .push(field_at(b, f.half, f.node(i as f64, j as f64)));
            }
        }
        f.coef.clone_from(&f.nodes);
        for k in 0..n {
            prefilter(&mut f.coef, k * n, 1, n);
        }
        for k in 0..n {
            prefilter(&mut f.coef, k, n, n);
        }
        f
    }

    /// Toạ độ nút (nhận chỉ số lẻ để lấy tâm ô).
    pub fn node(&self, i: f64, j: f64) -> P2 {
        let s = 2.0 / (self.n - 1) as f64;
        [(i * s - 1.0) * self.half[0], (j * s - 1.0) * self.half[1]]
    }

    /// `[u, ∂u/∂x, ∂u/∂y]` theo B-spline; 0 ngoài hộp.
    pub fn sample(&self, v: P2) -> [P2; 3] {
        let last = (self.n - 1) as f64;
        let mut out = [[0.0; 2]; 3];
        let g: P2 = std::array::from_fn(|k| (v[k] / self.half[k] + 1.0) * 0.5 * last);
        if g.iter().any(|t| !(0.0..=last).contains(t)) {
            return out;
        }
        let cell = g.map(|t| t.floor().min(last - 1.0));
        let (wx, dx) = basis(g[0] - cell[0]);
        let (wy, dy) = basis(g[1] - cell[1]);
        for b in 0..4 {
            for a in 0..4 {
                let (i, j) = (cell[0] as usize + a, cell[1] as usize + b);
                // hệ số ngoài lưới = 0
                if i == 0 || j == 0 || i > self.n || j > self.n {
                    continue;
                }
                let c = self.coef[(j - 1) * self.n + i - 1];
                for k in 0..2 {
                    out[0][k] += c[k] * wx[a] * wy[b];
                    out[1][k] += c[k] * dx[a] * wy[b] * last / (2.0 * self.half[0]);
                    out[2][k] += c[k] * wx[a] * dy[b] * last / (2.0 * self.half[1]);
                }
            }
        }
        out
    }

    /// min/max det J tại nút bằng sai phân trung tâm (`warp-math.md` §4).
    pub fn det_nodes(&self) -> P2 {
        let n = self.n;
        let s = self.half.map(|h| (n - 1) as f64 / (4.0 * h));
        let mut out = [f64::MAX, f64::MIN];
        for j in 1..n - 1 {
            for i in 1..n - 1 {
                let u = |i: usize, j: usize| self.nodes[j * n + i];
                let (r, l, d, t) = (u(i + 1, j), u(i - 1, j), u(i, j + 1), u(i, j - 1));
                let x = [0, 1].map(|k| (r[k] - l[k]) * s[0]);
                let y = [0, 1].map(|k| (d[k] - t[k]) * s[1]);
                let v = det(x, y);
                out = [out[0].min(v), out[1].max(v)];
            }
        }
        out
    }

    /// Nghịch đảo số: tìm `v` sao cho `v + u(v) = p` (Newton trên B-spline).
    pub fn invert(&self, p: P2) -> P2 {
        let mut v = p;
        for _ in 0..30 {
            let [u, x, y] = self.sample(v);
            let e = [v[0] + u[0] - p[0], v[1] + u[1] - p[1]];
            if e[0].hypot(e[1]) < 1e-10 {
                break;
            }
            let d = det(x, y);
            v[0] -= ((1.0 + y[1]) * e[0] - y[0] * e[1]) / d;
            v[1] -= ((1.0 + x[0]) * e[1] - x[1] * e[0]) / d;
        }
        v
    }
}

/// `det(I + ∂u/∂v)` từ hai cột `∂u/∂x`, `∂u/∂y`.
pub fn det(x: P2, y: P2) -> f64 {
    (1.0 + x[0]) * (1.0 + y[1]) - x[1] * y[0]
}

/// Trọng số B-spline lập phương đều và đạo hàm.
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

/// Giải `(c₋₁ + 4c₀ + c₁)/6 = u` (Thomas); hệ số ngoài biên = 0 vì trường bằng 0 ở biên hộp.
fn prefilter(c: &mut [P2], start: usize, step: usize, n: usize) {
    let mut gain = Vec::with_capacity(n);
    let mut before = [0.0; 2];
    for i in 0..n {
        let m = 1.0 / (4.0 - gain.last().copied().unwrap_or(0.0));
        let cur = &mut c[start + i * step];
        for k in 0..2 {
            cur[k] = (6.0 * cur[k] - before[k]) * m;
        }
        before = *cur;
        gain.push(m);
    }
    for i in (0..n - 1).rev() {
        let next = c[start + (i + 1) * step];
        for k in 0..2 {
            c[start + i * step][k] -= gain[i] * next[k];
        }
    }
}
