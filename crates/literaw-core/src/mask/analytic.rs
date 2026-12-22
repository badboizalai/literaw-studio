//! SPEC-M01 T-M01-04 — thành phần analytic của mask, CPU tham chiếu (REQ-M01-04..07).
//!
//! Mỗi hàm tính sẵn hằng số và trả hàm α cho một điểm. Khoảng cách tính bằng f64 vì sườn hẹp
//! (`edge` ≈ 1 px) khuếch đại sai số f32 vượt 1e-6 (AC-M01-03); α là f32.

use literaw_color::oklab::OklabWork;

use super::coord::{CoordMap, RenderRegion};
use crate::nodes::tone::smoothstep;
use crate::params::mask::{OklabSample, Shape, UvO};

/// `1 − smoothstep(0, 1, t)`.
#[allow(clippy::cast_possible_truncation)] // t được kẹp [0,1]
fn falloff(t: f64) -> f32 {
    1.0 - smoothstep(0.0, 1.0, t as f32)
}

/// `a − b` theo đơn vị đẳng hướng `ℓ = px_O / max(W_O, H_O)` (REQ-M01-02).
fn delta_l(a: UvO, b: UvO, o: [u32; 2]) -> [f64; 2] {
    let long = f64::from(o[0].max(o[1]));
    [0, 1].map(|i| (f64::from(a[i]) - f64::from(b[i])) * f64::from(o[i]) / long)
}

/// REQ-M01-04: α = 1 tại `p0`, 0 tại `p1`. `p0 = p1` không có hướng ⇒ α = 0.
/// `o` = [`CoordMap::o_pixel_size`].
pub fn linear(p0: UvO, p1: UvO, o: [u32; 2]) -> impl Fn(UvO) -> f32 {
    let d = delta_l(p1, p0, o);
    let len2 = d[0] * d[0] + d[1] * d[1];
    move |u| {
        if len2 == 0.0 {
            return 0.0;
        }
        let v = delta_l(u, p0, o);
        falloff((v[0] * d[0] + v[1] * d[1]) / len2)
    }
}

/// REQ-M01-05: hiệu lực bên trong elip bán trục `r = [rx, ry]` (ℓ); mép rộng ít nhất 1 px ở `level`.
#[allow(clippy::many_single_char_names)] // ký hiệu theo spec
pub fn radial(
    c: UvO,
    r: [f32; 2],
    angle_deg: f32,
    edge: f32,
    o: [u32; 2],
    level: u8,
) -> impl Fn(UvO) -> f32 {
    let [rx, ry] = r.map(f64::from);
    let w_aa = 2f64.powi(level.into()) / f64::from(o[0].max(o[1]));
    let f = f64::from(edge).max(w_aa / rx.min(ry));
    let (sin, cos) = f64::from(angle_deg).to_radians().sin_cos();
    move |u| {
        let [x, y] = delta_l(u, c, o);
        let d = ((cos * x + sin * y) / rx).hypot((cos * y - sin * x) / ry);
        falloff((d - (1.0 - f)) / f)
    }
}

/// REQ-M01-06: α theo Oklab L (kẹp [0,1]). `smooth = 0` ⇒ cổng cứng gồm cả `lo` và `hi`.
pub fn luminance(lo: f32, hi: f32, smooth: f32) -> impl Fn(f64) -> f32 {
    let (lo, hi) = (f64::from(lo), f64::from(hi));
    let s = (0.5 * f64::from(smooth)).max(1e-9); // tránh 0/0 khi smooth = 0
    move |l| {
        let l = l.clamp(0.0, 1.0);
        falloff((lo - l) / s) * falloff((l - hi) / s)
    }
}

/// REQ-M01-07: α theo khoảng cách Oklab tới mẫu gần nhất (= max α các mẫu), ΔL trọng số 0,25.
pub fn color(samples: &[OklabSample], range: f32, smooth: f32) -> impl Fn([f64; 3]) -> f32 {
    let r = 0.30 * f64::from(range);
    let s = 0.15 * f64::from(smooth) + 0.005;
    move |[l, a, b]| {
        let d2 = samples
            .iter()
            .map(|p| {
                (a - f64::from(p.a)).powi(2)
                    + (b - f64::from(p.b)).powi(2)
                    + (0.25 * (l - f64::from(p.l))).powi(2)
            })
            .fold(f64::INFINITY, f64::min);
        falloff((d2.sqrt() - r) / s)
    }
}

/// Eyedropper: trung bình `Rec.2020` tuyến tính ô 5×5 quanh pixel `at` (cắt ở mép ảnh) → Oklab.
///
/// # Panics
/// Khi `rgb` khác `w·h` hoặc `at` ngoài ảnh.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)] // Oklab lưu f32
pub fn sample_color(
    work: &OklabWork,
    rgb: &[[f32; 3]],
    w: u32,
    h: u32,
    at: [u32; 2],
) -> OklabSample {
    assert_eq!(rgb.len(), w as usize * h as usize);
    assert!(at[0] < w && at[1] < h);
    let span = |c: u32, n: u32| c.saturating_sub(2)..(c + 3).min(n);
    let (mut sum, mut n) = ([0.0f64; 3], 0.0);
    for y in span(at[1], h) {
        for x in span(at[0], w) {
            let p = rgb[y as usize * w as usize + x as usize];
            for (s, v) in sum.iter_mut().zip(p) {
                *s += f64::from(v);
            }
            n += 1.0;
        }
    }
    let [l, a, b] = work.from_work(sum.map(|s| s / n)).map(|v| v as f32);
    OklabSample { l, a, b }
}

/// α của một thành phần analytic trên `region`; `None` với `brush`/`ai` (thành phần raster).
/// `n14_input` (`Rec.2020` tuyến tính, đúng `region`) chỉ đọc cho `luminance`/`color`.
///
/// # Panics
/// Khi cần `n14_input` mà độ dài khác `region.w · region.h`.
#[must_use]
pub fn eval_analytic(
    shape: &Shape,
    region: RenderRegion,
    map: &dyn CoordMap,
    n14_input: &[[f32; 3]],
    work: &OklabWork,
) -> Option<Vec<f32>> {
    let RenderRegion { level, x, y, w, h } = region;
    let o = map.o_pixel_size();
    #[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^23
    let geometric = |alpha: &dyn Fn(UvO) -> f32| -> Vec<f32> {
        (y..y + h)
            .flat_map(|j| (x..x + w).map(move |i| [i as f32 + 0.5, j as f32 + 0.5]))
            .map(|px| alpha(map.s_to_o(level, px)))
            .collect()
    };
    let range = |alpha: &dyn Fn([f64; 3]) -> f32| -> Vec<f32> {
        assert_eq!(n14_input.len(), w as usize * h as usize);
        n14_input
            .iter()
            .map(|p| alpha(work.from_work(p.map(f64::from))))
            .collect()
    };
    Some(match shape {
        Shape::Linear { p0, p1 } => geometric(&linear(*p0, *p1, o)),
        Shape::Radial {
            c,
            rx,
            ry,
            angle_deg,
            edge,
        } => geometric(&radial(*c, [*rx, *ry], *angle_deg, *edge, o, level)),
        Shape::Luminance { lo, hi, smooth } => {
            let alpha = luminance(*lo, *hi, *smooth);
            range(&|[l, _, _]| alpha(l))
        }
        Shape::Color {
            samples,
            range: r,
            smooth,
        } => range(&color(samples, *r, *smooth)),
        Shape::Brush { .. } | Shape::Ai { .. } => return None,
    })
}
