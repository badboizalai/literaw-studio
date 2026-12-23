//! T-P09-10: preview theo pyramid (L1/L2, phóng về L0) so với export L0 (REQ-P09-06/10, AC-P09-04).
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use literaw_core::nodes::denoise::{DENOISE_IMPL, DenoiseResolved, NoiseModel};
use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::params::{DevelopParams, SourceKind};

const W: u32 = 128;
const H: u32 = 96;
const SSIM_MIN: f64 = 0.98;

fn model() -> NoiseModel {
    NoiseModel {
        a: [1e-3; 3],
        b: [1e-4; 3],
        wb: [2.0, 1.0, 1.5],
        valid_bins: [32; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    }
}

fn params() -> DevelopParams {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.denoise.luma = 60;
    p.denoise.chroma = 60;
    p.sharpen.amount = 80;
    p.sharpen.radius = 1.5;
    p.sharpen.mask = 40;
    p.sharpen.detail = 100;
    p
}

/// Tất định ∈ [-0,5; 0,5) (hash tọa độ).
fn hash(x: u32, y: u32, c: u32) -> f32 {
    let h = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ c.wrapping_mul(83_492_791))
        .wrapping_mul(2_654_435_761);
    (h >> 8) as f32 / (1u32 << 24) as f32 - 0.5
}

/// Cảnh giả chân dung: gradient mềm, một khối có cạnh mềm, nhiễu cỡ ~0,03.
fn source() -> Vec<[f32; 3]> {
    (0..H)
        .flat_map(|y| {
            (0..W).map(move |x| {
                let (fx, fy) = (x as f32 / W as f32, y as f32 / H as f32);
                let inside = (32..96).contains(&x) && (24..72).contains(&y);
                let base = 0.2 + 0.4 * fx + 0.2 * fy + if inside { 0.35 } else { 0.0 };
                let n = |c| 0.03 * hash(x, y, c);
                [
                    (base * 0.9 + n(0)).max(0.0),
                    (base + n(1)).max(0.0),
                    (base * 0.7 + n(2)).max(0.0),
                ]
            })
        })
        .collect()
}

fn luma(p: [f32; 3]) -> f32 {
    0.2627 * p[0] + 0.6780 * p[1] + 0.0593 * p[2]
}

/// Đường xử lý chi tiết ở `level`: N04N rồi N10D (bỏ qua nếu σ/2^L < 0,5).
fn render(img: &mut [[f32; 3]], w: u32, h: u32, p: &DevelopParams, level: u32) {
    DenoiseResolved::from_params(&p.denoise, level, model()).apply_cpu(img, w, h);
    if let Some(s) = sharpen_at(p, level) {
        s.apply_cpu_with(img, w as usize, h as usize, luma, |v| v);
    }
}

/// Cùng cách đổi tham số như `registry.rs` (`int(v) = u32::try_from(v).unwrap_or(0)`).
fn sharpen_at(p: &DevelopParams, level: u32) -> Option<SharpenResolved> {
    let int = |v: i16| u32::try_from(v).unwrap_or(0);
    SharpenResolved::from_params(
        int(p.sharpen.amount),
        p.sharpen.radius,
        int(p.sharpen.detail),
        int(p.sharpen.mask),
        level,
    )
}

/// Preview ở `level`: thu nhỏ bằng trung bình 2×2 (lặp), render, rồi phóng song tuyến về W×H.
fn preview(src: &[[f32; 3]], p: &DevelopParams, level: u32) -> Vec<[f32; 3]> {
    let (mut img, mut w, mut h) = (src.to_vec(), W, H);
    for _ in 0..level {
        let (nw, nh) = (w / 2, h / 2);
        img = (0..nh)
            .flat_map(|y| (0..nw).map(move |x| (x, y)))
            .map(|(x, y)| {
                let at = |dx: u32, dy: u32| img[((2 * y + dy) * w + 2 * x + dx) as usize];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                std::array::from_fn(|k| (a[k] + b[k] + c[k] + d[k]) / 4.0)
            })
            .collect();
        (w, h) = (nw, nh);
    }
    render(&mut img, w, h, p, level);
    upscale(&img, w, h)
}

/// Song tuyến từ (sw, sh) lên (W, H), tâm pixel.
fn upscale(img: &[[f32; 3]], sw: u32, sh: u32) -> Vec<[f32; 3]> {
    let (fx, fy) = (sw as f32 / W as f32, sh as f32 / H as f32);
    (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .map(|(x, y)| {
            let sx = ((x as f32 + 0.5) * fx - 0.5).clamp(0.0, (sw - 1) as f32);
            let sy = ((y as f32 + 0.5) * fy - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0) = (sx.floor() as u32, sy.floor() as u32);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (sx - x0 as f32, sy - y0 as f32);
            let at = |xi: u32, yi: u32| img[(yi * sw + xi) as usize];
            std::array::from_fn(|k| {
                let top = at(x0, y0)[k] * (1.0 - tx) + at(x1, y0)[k] * tx;
                let bot = at(x0, y1)[k] * (1.0 - tx) + at(x1, y1)[k] * tx;
                top * (1.0 - ty) + bot * ty
            })
        })
        .collect()
}

/// SSIM trung bình (cửa sổ 8×8, bước 4, dải động 1) của một kênh.
fn ssim(a: &[[f32; 3]], b: &[[f32; 3]], c: usize) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    let (w, h) = (W as usize, H as usize);
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in (0..=h - 8).step_by(4) {
        for x0 in (0..=w - 8).step_by(4) {
            let px = |img: &[[f32; 3]], i: usize| f64::from(img[(y0 + i / 8) * w + x0 + i % 8][c]);
            let mean = |img: &[[f32; 3]]| (0..64).map(|i| px(img, i)).sum::<f64>() / 64.0;
            let (ma, mb) = (mean(a), mean(b));
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for i in 0..64 {
                let (da, db) = (px(a, i) - ma, px(b, i) - mb);
                va += da * da;
                vb += db * db;
                cov += da * db;
            }
            let (va, vb, cov) = (va / 63.0, vb / 63.0, cov / 63.0);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

// TC-INT-DET-001: preview L1/L2 vs export L0 SSIM ≥ 0,98 (mỗi kênh).
#[test]
fn preview_levels_match_export_within_ssim() {
    let p = params();
    let mut export = source();
    render(&mut export, W, H, &p, 0);
    for level in [1, 2] {
        let prev = preview(&source(), &p, level);
        for c in 0..3 {
            let s = ssim(&export, &prev, c);
            eprintln!("L{level} c={c}: SSIM {s:.6}");
            assert!(s >= SSIM_MIN, "L{level} c={c}: SSIM {s} < {SSIM_MIN}");
        }
    }
}

// TC-INT-DET-001 (REQ-P09-10): N10D bỏ khi σ/2^L < 0,5; σ_L = σ/2^L khi ≥ 0,5.
#[test]
fn sharpen_skipped_when_scaled_sigma_below_half() {
    let p = params();
    assert!(sharpen_at(&p, 0).is_some(), "L0 σ=1,5 phải chạy");
    assert!(sharpen_at(&p, 1).is_some(), "L1 σ=0,75 phải chạy");
    assert!(sharpen_at(&p, 2).is_none(), "L2 σ=0,375 < 0,5 phải bỏ qua");
    assert!((sharpen_at(&p, 1).unwrap().sigma - 0.75).abs() < 1e-6);
}
