//! Nội suy hệ số theo tiêu cự / lưới vignette và `s_auto` (REQ-P10-03, plan §2.2/§2.4, T-P10-07).
#![allow(clippy::many_single_char_names)] // ký hiệu plan §2.2/§2.4 (f, s, w, h, t)
#![allow(clippy::float_cmp)] // so bằng tuyệt đối mốc DB là chủ đích (cùng giá trị đã phân tích)

use super::{CalibDistortion, CalibTca, CalibVignette, DistortionModel, TcaModel, VignetteModel};

// shortcut: hằng plan §2.2 đặt cục bộ vì geom/mod.rs (GeomConsts) ngoài Files của T-P10-07; chuyển vào GeomConsts khi task sau chạm file đó.
const S_AUTO_SAMPLES: u32 = 256;
const S_AUTO_ITERS: u32 = 30;

/// Mốc đã sắp xếp, khác nhau ⇒ (i0, i1, t); ngoài dải, 1 mốc hoặc NaN ⇒ mốc gần nhất (t = 0).
fn bracket(xs: &[f64], x: f64) -> (usize, usize, f64) {
    let n = xs.len() - 1;
    if n == 0 || x.is_nan() || x <= xs[0] {
        return (0, 0, 0.0);
    }
    if x >= xs[n] {
        return (n, n, 0.0);
    }
    let i = xs.partition_point(|&v| v <= x) - 1;
    (i, i + 1, (x - xs[i]) / (xs[i + 1] - xs[i]))
}

fn lerp<const N: usize>(a: [f64; N], b: [f64; N], t: f64) -> [f64; N] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Lerp giữa hai mốc tiêu cự bao quanh f; khác mô hình (`mix` trả None) ⇒ mốc gần nhất.
fn interp_focal<T: Clone>(
    mut marks: Vec<(f64, &T)>,
    f: f64,
    mix: impl Fn(&T, &T, f64) -> Option<T>,
) -> Option<T> {
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    marks.dedup_by(|a, b| a.0 == b.0);
    if marks.is_empty() {
        return None;
    }
    let xs: Vec<f64> = marks.iter().map(|m| m.0).collect();
    let (i0, i1, t) = bracket(&xs, f);
    let ((f0, m0), (f1, m1)) = (marks[i0], marks[i1]);
    if i0 == i1 {
        return Some(m0.clone());
    }
    mix(m0, m1, t).or_else(|| Some(if f - f0 <= f1 - f { m0 } else { m1 }.clone()))
}

/// Distortion tại tiêu cự f (REQ-P10-03); không có mốc ⇒ `None`.
#[must_use]
pub fn interp_distortion(cal: &[CalibDistortion], f: f64) -> DistortionModel {
    use DistortionModel as D;
    let marks = cal.iter().map(|c| (c.focal, &c.model)).collect();
    interp_focal(marks, f, |a, b, t| match (a, b) {
        (D::None, D::None) => Some(D::None),
        (
            &D::Ptlens { a, b, c },
            &D::Ptlens {
                a: a1,
                b: b1,
                c: c1,
            },
        ) => {
            let [a, b, c] = lerp([a, b, c], [a1, b1, c1], t);
            Some(D::Ptlens { a, b, c })
        }
        (&D::Poly3 { k1 }, &D::Poly3 { k1: k1b }) => {
            let [k1] = lerp([k1], [k1b], t);
            Some(D::Poly3 { k1 })
        }
        (&D::Poly5 { k1, k2 }, &D::Poly5 { k1: k1b, k2: k2b }) => {
            let [k1, k2] = lerp([k1, k2], [k1b, k2b], t);
            Some(D::Poly5 { k1, k2 })
        }
        _ => None,
    })
    .unwrap_or(D::None)
}

/// TCA tại tiêu cự f (REQ-P10-03/05); không có mốc ⇒ `None` (kênh trùng nhau).
#[must_use]
pub fn interp_tca(cal: &[CalibTca], f: f64) -> TcaModel {
    use TcaModel as T;
    let marks = cal.iter().map(|c| (c.focal, &c.model)).collect();
    interp_focal(marks, f, |a, b, t| match (a, b) {
        (T::None, T::None) => Some(T::None),
        (&T::Linear { k_r, k_b }, &T::Linear { k_r: r1, k_b: b1 }) => {
            let [k_r, k_b] = lerp([k_r, k_b], [r1, b1], t);
            Some(T::Linear { k_r, k_b })
        }
        (&T::Poly3 { r, b }, &T::Poly3 { r: r1, b: b1 }) => Some(T::Poly3 {
            r: lerp(r, r1, t),
            b: lerp(b, b1, t),
        }),
        _ => None,
    })
    .unwrap_or(T::None)
}

/// Vignette trên lưới (f, log2 N, 1/d): lerp từng chiều có ≥ 2 mốc, chiều thiếu ⇒ gần nhất;
/// `distance_m = None` ⇒ 1/d = 0 (REQ-P10-03). Không có mốc ⇒ `None`.
#[must_use]
pub fn interp_vignette(
    cal: &[CalibVignette],
    focal: f64,
    aperture: f64,
    distance_m: Option<f64>,
) -> Option<VignetteModel> {
    fn key(c: &CalibVignette, axis: usize) -> f64 {
        [c.focal, c.aperture.log2(), 1.0 / c.distance][axis]
    }
    fn level(rows: &[&CalibVignette], q: &[f64; 3], axis: usize) -> [f64; 3] {
        if axis == 3 {
            return rows[0].model.k;
        }
        let mut xs: Vec<f64> = rows.iter().map(|c| key(c, axis)).collect();
        xs.sort_by(f64::total_cmp);
        xs.dedup();
        let (i0, i1, t) = bracket(&xs, q[axis]);
        let at = |x: f64| {
            let sub: Vec<_> = rows.iter().copied().filter(|c| key(c, axis) == x).collect();
            level(&sub, q, axis + 1)
        };
        let k0 = at(xs[i0]);
        if i0 == i1 {
            k0
        } else {
            lerp(k0, at(xs[i1]), t)
        }
    }
    let rows: Vec<&CalibVignette> = cal.iter().collect();
    if rows.is_empty() {
        return None;
    }
    let q = [focal, aperture.log2(), distance_m.map_or(0.0, |d| 1.0 / d)];
    Some(VignetteModel {
        k: level(&rows, &q, 0),
    })
}

/// s_auto ≤ 1 lớn nhất sao cho mọi điểm biên khung C (W×H, tâm W/2, H/2) lấy mẫu trong S:
/// nguồn = c + (p − c)·r_d^s(r_u·s_auto)/r_u, r_u = |p − c|/R_n; tìm nhị phân 256 điểm biên, 30 vòng (plan §2.2).
#[must_use]
pub fn s_auto(model: &DistortionModel, s: f64, w: f64, h: f64, r_n: f64) -> f64 {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let eps = 1e-9 * w.max(h);
    let side = S_AUTO_SAMPLES / 4;
    let fills = |sa: f64| {
        (0..side).all(|k| {
            let t = f64::from(k) / f64::from(side);
            [
                (w * t, 0.0),
                (w, h * t),
                (w * (1.0 - t), h),
                (0.0, h * (1.0 - t)),
            ]
            .iter()
            .all(|&(x, y)| {
                let (dx, dy) = (x - cx, y - cy);
                let r_u = dx.hypot(dy) / r_n;
                if r_u == 0.0 {
                    return true;
                }
                let m = model.eval(r_u * sa, s) / r_u;
                let (sx, sy) = (cx + dx * m, cy + dy * m);
                (-eps..=w + eps).contains(&sx) && (-eps..=h + eps).contains(&sy)
            })
        })
    };
    if fills(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..S_AUTO_ITERS {
        let mid = 0.5 * (lo + hi);
        if fills(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}
