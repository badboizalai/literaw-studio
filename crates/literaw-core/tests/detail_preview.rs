//! T-P09-10: preview theo pyramid (L1/L2) so với export L0 (REQ-P09-06/10, AC-P09-04).
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_core::nodes::denoise::{DENOISE_IMPL, DenoiseResolved, NoiseModel};
use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::params::{DevelopParams, SourceKind};

const W: usize = 512;
const H: usize = 384;
const SSIM_MIN: f64 = 0.98;
/// ISO 6400 của `tools/dev/syn_noise.py`: σ² = a·μ + b.
const NOISE_A: f32 = 3e-3;
const NOISE_B: f32 = 1.6e-5;

struct Image {
    px: Vec<[f32; 3]>,
    w: usize,
    h: usize,
}

fn model() -> NoiseModel {
    NoiseModel {
        a: [NOISE_A; 3],
        b: [NOISE_B; 3],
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

/// Gradient mềm + một khối cạnh mềm (σ ≈ 1 px), nhiễu trắng đúng phương sai của `model()`.
fn source() -> Image {
    let edge = |d: f32| 1.0 / (1.0 + (-1.7 * d).exp());
    let (w, h) = (W as f32, H as f32);
    let px = (0..W * H)
        .map(|i| {
            let (xi, yi) = (i % W, i / W);
            let (x, y) = (xi as f32 + 0.5, yi as f32 + 0.5);
            let inside =
                edge(x - w / 4.0) * edge(0.75 * w - x) * edge(y - h / 4.0) * edge(0.75 * h - y);
            let base = 0.2 + 0.4 * x / w + 0.2 * y / h + 0.35 * inside;
            std::array::from_fn(|c| {
                let v = base * [0.9, 1.0, 0.7][c];
                // Phân bố đều biên độ 1 có phương sai 1/12.
                let amp = (12.0 * (NOISE_A * v + NOISE_B)).sqrt();
                (v + amp * hash(xi as u32, yi as u32, c as u32)).max(0.0)
            })
        })
        .collect();
    Image { px, w: W, h: H }
}

/// N04N rồi N10D (bỏ qua nếu σ/2^L < 0,5), level của từng node truyền riêng để làm đối chứng.
fn render(src: &Image, p: &DevelopParams, denoise_level: u32, sharpen_level: u32) -> Image {
    let (mut px, w, h) = (src.px.clone(), src.w, src.h);
    DenoiseResolved::from_params(&p.denoise, denoise_level, model())
        .apply_cpu(&mut px, w as u32, h as u32);
    if let Some(s) = sharpen_at(p, sharpen_level) {
        s.apply_cpu_with(
            &mut px,
            w,
            h,
            |x| perceptual_luma(&DRT_V1, x),
            |v| perceptual_luma_inv(&DRT_V1, v),
        );
    }
    Image { px, w, h }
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

/// Thu nhỏ bằng box 2×2 tuyến tính, lặp `level` lần (plan §2.6, REQ-P11-01).
fn downscale(src: &Image, level: u32) -> Image {
    let (mut px, mut w, mut h) = (src.px.clone(), src.w, src.h);
    for _ in 0..level {
        let (nw, nh) = (w / 2, h / 2);
        px = (0..nw * nh)
            .map(|i| {
                let at = 2 * (i / nw) * w + 2 * (i % nw);
                std::array::from_fn(|k| {
                    (px[at][k] + px[at + 1][k] + px[at + w][k] + px[at + w + 1][k]) / 4.0
                })
            })
            .collect();
        (w, h) = (nw, nh);
    }
    Image { px, w, h }
}

/// Song tuyến lên (W, H), tâm pixel.
fn upscale(img: &Image) -> Image {
    let (sw, sh) = (img.w, img.h);
    let (fx, fy) = (sw as f32 / W as f32, sh as f32 / H as f32);
    let px = (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let sx = ((x as f32 + 0.5) * fx - 0.5).clamp(0.0, (sw - 1) as f32);
            let sy = ((y as f32 + 0.5) * fy - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (sx - x0 as f32, sy - y0 as f32);
            let at = |xi: usize, yi: usize| img.px[yi * sw + xi];
            std::array::from_fn(|k| {
                let top = at(x0, y0)[k] * (1.0 - tx) + at(x1, y0)[k] * tx;
                let bot = at(x0, y1)[k] * (1.0 - tx) + at(x1, y1)[k] * tx;
                top * (1.0 - ty) + bot * ty
            })
        })
        .collect();
    Image { px, w: W, h: H }
}

/// SSIM theo docs/08-qa/04 §3: Gauss 11×11 (σ 1,5) trên kênh L*, dải động 1.
fn ssim(a: &Image, b: &Image) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    assert_eq!((a.w, a.h), (b.w, b.h));
    let lstar = |img: &Image| -> Vec<f64> {
        img.px
            .iter()
            .map(|p| {
                let y = 0.2627 * p[0] + 0.6780 * p[1] + 0.0593 * p[2];
                (116.0 * f64::from(y).max(0.008_856).cbrt() - 16.0) / 100.0
            })
            .collect()
    };
    let (la, lb) = (lstar(a), lstar(b));
    let mut k: Vec<f64> = (-5i32..=5)
        .map(|o| (-0.5 * (f64::from(o) / 1.5).powi(2)).exp())
        .collect();
    let total: f64 = k.iter().sum();
    for v in &mut k {
        *v /= total;
    }

    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in 0..=a.h - 11 {
        for x0 in 0..=a.w - 11 {
            let mut m = [0.0; 5]; // E[p], E[q], E[p²], E[q²], E[pq]
            for i in 0..121 {
                let at = (y0 + i / 11) * a.w + x0 + i % 11;
                let (g, p, q) = (k[i / 11] * k[i % 11], la[at], lb[at]);
                for (m, v) in m.iter_mut().zip([p, q, p * p, q * q, p * q]) {
                    *m += g * v;
                }
            }
            let [ma, mb, aa, bb, ab] = m;
            let (va, vb, cov) = (aa - ma * ma, bb - mb * mb, ab - ma * mb);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1.0;
        }
    }
    sum / count
}

// TC-INT-DET-001: preview L1/L2 phóng về L0 vs export L0, SSIM ≥ 0,98 (nguyên văn AC-P09-04).
#[test]
#[ignore = "AC-P09-04 không đạt được ở ISO cao: trần SSIM (chính export thu rồi phóng) đã < 0,98 — chờ CHG-0043"]
fn preview_upscaled_matches_export() {
    let (p, src) = (params(), source());
    let export = render(&src, &p, 0, 0);
    let scores = [1, 2].map(|level| {
        let preview = render(&downscale(&src, level), &p, level, level);
        let s = ssim(&export, &upscale(&preview));
        let ceiling = ssim(&export, &upscale(&downscale(&export, level)));
        eprintln!("L{level}: SSIM {s:.4}, trần {ceiling:.4}");
        s
    });
    assert!(scores.iter().all(|&s| s >= SSIM_MIN), "SSIM {scores:?}");
}

// TC-INT-DET-001: cùng so sánh ở kích thước preview (như REQ-P11-18) + đối chứng sai tỉ lệ level.
#[test]
fn preview_matches_downscaled_export() {
    let (p, src) = (params(), source());
    let export = render(&src, &p, 0, 0);
    for level in [1, 2] {
        let (small, reference) = (downscale(&src, level), downscale(&export, level));
        let score = |dn, sh| ssim(&reference, &render(&small, &p, dn, sh));
        let s = score(level, level);
        eprintln!("L{level}: SSIM {s:.4}");
        assert!(s >= SSIM_MIN, "L{level}: SSIM {s} < {SSIM_MIN}");
        if level == 2 {
            let (denoise_l0, sharpen_l0) = (score(0, level), score(level, 0));
            assert!(
                s > denoise_l0,
                "N04N không đổi theo level: {denoise_l0} ≥ {s}"
            );
            assert!(
                s > sharpen_l0,
                "N10D không đổi theo level: {sharpen_l0} ≥ {s}"
            );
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
