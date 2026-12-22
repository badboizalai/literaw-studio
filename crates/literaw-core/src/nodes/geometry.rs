//! N17 CPU tham chiếu (SPEC-P10 REQ-P10-14/17, plan §2.11): một lần lấy mẫu qua `GeomMap`,
//! bilinear (preview) / Lanczos-3 thích nghi (export), kẹp biên + cờ `out_of_bounds`.
//! Nguồn: spec này; Lanczos là kiến thức chuẩn (clean-room).

#![allow(clippy::many_single_char_names)] // ký hiệu tọa độ

use std::f64::consts::PI;

use rayon::prelude::*;

use crate::geom::{GeomConsts, GeomMap};
use crate::pyramid::cpu_ref::LinearImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpFilter {
    Bilinear,
    Lanczos3,
}

#[derive(Clone, Debug)]
pub struct Warped {
    pub image: LinearImage,
    /// Có điểm lấy mẫu rơi ngoài ảnh nguồn (đã kẹp biên).
    pub out_of_bounds: bool,
}

/// Sai số làm tròn f64 khi xét điểm nằm trên biên nguồn.
const EDGE_EPS: f64 = 1e-6;
/// Số tap tối đa mỗi trục: ⌊2·12⌋ + 1.
const MAX_TAPS: usize = 25;

/// Warp `src` (khung S) ra khung V kích thước `map.out_size`. Giá trị âm của Lanczos được giữ.
///
/// # Panics
/// Khi `src` rỗng, sai `data.len()` hoặc khác `map.src_size`.
#[must_use]
pub fn warp_cpu(map: &GeomMap, src: &LinearImage, filter: WarpFilter) -> Warped {
    assert_eq!((src.w, src.h), map.src_size);
    assert!(!src.data.is_empty() && src.data.len() == src.w as usize * src.h as usize);
    let (w, h) = map.out_size;
    let mut data = vec![[0.0; 4]; w as usize * h as usize];
    let out_of_bounds = data
        .par_chunks_mut((w as usize).max(1))
        .enumerate()
        .map(|(y, row)| {
            let mut outside = false;
            for (x, px) in row.iter_mut().enumerate() {
                #[allow(clippy::cast_precision_loss)] // tọa độ pixel ≪ 2^52
                let v = [x as f64 + 0.5, y as f64 + 0.5];
                let (value, out) = sample_at(map, src, filter, v);
                *px = value;
                outside |= out;
            }
            outside
        })
        .reduce(|| false, |a, b| a | b);
    Warped {
        image: LinearImage { w, h, data },
        out_of_bounds,
    }
}

/// Một pixel ra: R, G, B tại điểm nguồn riêng (TCA), A theo điểm G.
fn sample_at(
    map: &GeomMap,
    src: &LinearImage,
    filter: WarpFilter,
    v: [f64; 2],
) -> ([f32; 4], bool) {
    let (w, h) = (f64::from(src.w), f64::from(src.h));
    // shortcut: điểm vượt chân trời không có tọa độ nguồn ⇒ lấy tâm ảnh; chỉ xảy ra ngoài giới hạn
    // phối cảnh ±30°, đổi nếu nới giới hạn.
    let (points, mut outside) = match map.view_to_source_raw(v) {
        Some(p) => (p, false),
        None => ([[w / 2.0, h / 2.0]; 3], true),
    };
    outside |= points.iter().any(|p| {
        !(-EDGE_EPS..=w + EDGE_EPS).contains(&p[0]) || !(-EDGE_EPS..=h + EDGE_EPS).contains(&p[1])
    });
    // λ (REQ-P10-17) là co giãn S → V nhỏ nhất = 1/σ_max(V → S), khớp lề của `source_bbox`.
    let stretch = match filter {
        WarpFilter::Bilinear => 1.0,
        WarpFilter::Lanczos3 => map.singular(v).map_or(1.0, |(_, s_max)| {
            // shortcut: bán kính ≤ 12 px; thu nhỏ > 4× cần P12 đọc pyramid level (DEC-046).
            s_max.clamp(
                1.0,
                f64::from(GeomConsts::LANCZOS_MAX_RADIUS_PX / GeomConsts::LANCZOS_A),
            )
        }),
    };
    let sample = |p: [f64; 2]| match filter {
        WarpFilter::Bilinear => bilinear(src, p),
        WarpFilter::Lanczos3 => lanczos3(src, p, stretch),
    };
    let g = sample(points[1]);
    #[allow(clippy::float_cmp)] // trùng từng bit ⇒ không TCA, lấy mẫu một lần
    let (r, b) = if points[0] == points[1] && points[2] == points[1] {
        (g, g)
    } else {
        (sample(points[0]), sample(points[2]))
    };
    ([r[0], g[1], b[2], g[3]], outside)
}

/// Pixel `(i, j)` kẹp biên.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // đã kẹp trong [0, n)
fn texel(src: &LinearImage, i: i64, j: i64) -> [f32; 4] {
    let x = i.clamp(0, i64::from(src.w) - 1) as usize;
    let y = j.clamp(0, i64::from(src.h) - 1) as usize;
    src.data[y * src.w as usize + x]
}

/// Nội suy tay (CPU ≡ GPU `textureLoad`); tâm pixel i ở i + ½.
#[allow(clippy::cast_possible_truncation)] // `as` bão hòa rồi texel kẹp biên
fn bilinear(src: &LinearImage, p: [f64; 2]) -> [f32; 4] {
    let (x, y) = (p[0] - 0.5, p[1] - 0.5);
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let (fx, fy) = ((x - x.floor()) as f32, (y - y.floor()) as f32);
    let q = [
        texel(src, i, j),
        texel(src, i.saturating_add(1), j),
        texel(src, i, j.saturating_add(1)),
        texel(src, i.saturating_add(1), j.saturating_add(1)),
    ];
    std::array::from_fn(|c| {
        let top = q[0][c] + (q[1][c] - q[0][c]) * fx;
        let bottom = q[2][c] + (q[3][c] - q[2][c]) * fx;
        top + (bottom - top) * fy
    })
}

fn kernel(x: f64) -> f64 {
    let a = f64::from(GeomConsts::LANCZOS_A);
    if x.abs() < 1e-9 {
        1.0
    } else if x.abs() >= a {
        0.0
    } else {
        let px = PI * x;
        a * px.sin() * (px / a).sin() / (px * px)
    }
}

/// Tap đầu và trọng số chuẩn hóa một trục quanh tọa độ `s`, bán kính `3·stretch`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)] // bán kính ≤ 12 px; `as` bão hòa rồi texel kẹp biên
fn taps(s: f64, stretch: f64) -> (i64, [f64; MAX_TAPS], usize) {
    let (center, radius) = (s - 0.5, f64::from(GeomConsts::LANCZOS_A) * stretch);
    let first = (center - radius).ceil();
    let n = (((center + radius).floor() - first) as usize + 1).min(MAX_TAPS);
    let mut weights = [0.0; MAX_TAPS];
    for (k, w) in weights[..n].iter_mut().enumerate() {
        *w = kernel((first + k as f64 - center) / stretch);
    }
    let sum: f64 = weights[..n].iter().sum();
    for w in &mut weights[..n] {
        *w /= sum;
    }
    (first as i64, weights, n)
}

/// Lanczos-3 2D (cộng ở f64), trọng số theo trục nguồn.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)] // k < MAX_TAPS
fn lanczos3(src: &LinearImage, p: [f64; 2], stretch: f64) -> [f32; 4] {
    // Kẹp điểm về dải mà mọi tap đã trùng pixel rìa, để chỉ số không tràn.
    let pad = f64::from(GeomConsts::LANCZOS_MAX_RADIUS_PX) + 1.0;
    let (i0, wx, nx) = taps(p[0].clamp(-pad, f64::from(src.w) + pad), stretch);
    let (j0, wy, ny) = taps(p[1].clamp(-pad, f64::from(src.h) + pad), stretch);
    let mut acc = [0.0f64; 4];
    for (b, wy) in wy[..ny].iter().enumerate() {
        for (a, wx) in wx[..nx].iter().enumerate() {
            let t = texel(src, i0 + a as i64, j0 + b as i64);
            for c in 0..4 {
                acc[c] += wx * wy * f64::from(t[c]);
            }
        }
    }
    acc.map(|v| v as f32)
}
