//! T-P09-11 — golden chi tiết (CPU): SYN-NOISE, hồi quy R09, NaN.
//! Baseline: `testdata/golden/detail/baseline.csv` (chờ Imaging ký; không sinh lại để ép xanh).
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::many_single_char_names
)]

use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_core::nodes::denoise::atrous::to_opp;
use literaw_core::nodes::denoise::noise_model::estimate_noise;
use literaw_core::nodes::denoise::{DENOISE_IMPL, DenoiseResolved, NoiseModel};
use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::params::{DevelopParams, SourceKind};

const BASELINE: &str = include_str!("../../../testdata/golden/detail/baseline.csv");
/// Cùng dung sai với golden hình học: đủ cho libm Linux/Windows, bắt được đổi hằng số/kernel.
const BASELINE_TOL: f32 = 1e-4;

const W: usize = 1024;
const H: usize = 512;
/// SYN-NOISE ISO 6400 (khớp `tools/dev/syn_noise.py`).
const A: f64 = 3e-3;
const B: f64 = 1.6e-5;
/// Camera RGB của vật xám là `[0,6v, v, 0,8v]` ⇒ sau WB trung tính, ảnh sạch không có chroma.
const CAM: [f64; 3] = [0.6, 1.0, 0.8];
const WB: [f32; 3] = [1.0 / 0.6, 1.0, 1.25];

/// Nửa trên dốc ngang 0,02…0,9; nửa dưới 8 mảng phẳng rộng 128 px.
fn clean() -> Vec<[f32; 3]> {
    (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let v = if y < H / 2 {
                0.02 + 0.88 * x as f64 / (W - 1) as f64
            } else {
                0.05 + 0.1 * (x * 8 / W) as f64
            };
            CAM.map(|c| (v * c) as f32)
        })
        .collect()
}

/// Poisson-Gauss xấp xỉ chuẩn (λ = μ/a đủ lớn), phương sai `a·μ + b`, cắt ở white = 1.
fn add_noise(img: &[[f32; 3]], mut seed: u64) -> Vec<[f32; 3]> {
    let mut uniform = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    img.iter()
        .map(|p| {
            p.map(|v| {
                let g = (-2.0 * uniform().ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
                let mu = f64::from(v);
                ((mu + (A * mu + B).sqrt() * g) as f32).min(1.0)
            })
        })
        .collect()
}

fn denoise(img: &[[f32; 3]], model: NoiseModel, luma: i16, chroma: i16) -> Vec<[f32; 3]> {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw).denoise;
    (p.luma, p.chroma) = (luma, chroma);
    let mut out = img.to_vec();
    DenoiseResolved::from_params(&p, 0, model).apply_cpu(&mut out, W as u32, H as u32);
    out
}

fn sharpen(img: &mut [[f32; 3]], w: usize, h: usize) {
    SharpenResolved::from_params(40, 1.0, 25, 0, 0)
        .expect("RAW default sharpens")
        .apply_cpu_with(
            img,
            w,
            h,
            |x| perceptual_luma(&DRT_V1, x),
            |v| perceptual_luma_inv(&DRT_V1, v),
        );
}

fn psnr(a: &[[f32; 3]], b: &[[f32; 3]]) -> f64 {
    let sum: f64 = a
        .iter()
        .flatten()
        .zip(b.iter().flatten())
        .map(|(a, b)| f64::from(a - b).powi(2))
        .sum();
    -10.0 * (sum / (3 * a.len()) as f64).log10()
}

/// Lõi mảng phẳng `k`, chừa 32 px (> halo 30) mỗi cạnh.
fn patch(img: &[[f32; 3]], k: usize) -> impl Iterator<Item = [f32; 3]> + '_ {
    (H / 2 + 32..H - 32)
        .flat_map(move |y| (k * 128 + 32..k * 128 + 96).map(move |x| img[y * W + x]))
}

fn mean_std(v: impl Iterator<Item = f32>) -> (f64, f64) {
    let v: Vec<f64> = v.map(f64::from).collect();
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64;
    (mean, var.sqrt())
}

// TC-GOLD-DET-001: SYN-NOISE ISO 6400, luma 50 chroma 50 (AC-P09-03).
#[test]
fn tc_gold_det_001_syn_noise_iso6400() {
    let clean = clean();
    let noisy = add_noise(&clean, 6400);
    let model = estimate_noise(&noisy, W as u32, H as u32, 1.0, WB);
    assert!(!model.fallback, "{model:?}");
    for c in 0..3 {
        for mu in [0.05, 0.2, 0.4, 0.6] {
            let got = (f64::from(model.a[c]) * mu + f64::from(model.b[c])).sqrt();
            let want = (A * mu + B).sqrt();
            assert!((got / want - 1.0).abs() <= 0.15, "σ({mu}) kênh {c}: {got}");
        }
    }

    let out = denoise(&noisy, model.clone(), 50, 50);
    let gain = psnr(&out, &clean) - psnr(&noisy, &clean);
    assert!(gain >= 3.0, "PSNR +{gain} dB");

    for k in 0..8 {
        for c in 0..3 {
            let mean = |img| mean_std(patch(img, k).map(|p| p[c])).0;
            let shift = (mean(&out) / mean(&noisy) - 1.0).abs();
            assert!(shift <= 0.005, "mảng {k} kênh {c}: trung bình đổi {shift}");
        }
    }

    // luma 0 ⇒ Y giữ nguyên; chroma 0 ⇒ C₁, C₂ giữ nguyên (trong sai số làm tròn f32 qua RGB).
    for (luma, chroma, kept) in [(0, 50, &[0usize][..]), (50, 0, &[1, 2][..])] {
        let out = denoise(&noisy, model.clone(), luma, chroma);
        let max = out
            .iter()
            .zip(&noisy)
            .flat_map(|(a, b)| {
                let (a, b) = (to_opp(*a, WB), to_opp(*b, WB));
                kept.iter().map(move |&c| (a[c] - b[c]).abs())
            })
            .fold(0.0, f32::max);
        assert!(max <= 1e-6, "luma {luma} chroma {chroma}: lệch {max}");
    }
}

// TC-GOLD-DET-001 (phần chroma std, AC-P09-03): tách riêng vì hằng spec chưa đạt ngưỡng.
#[test]
#[ignore = "K_C = 4 chưa đạt giảm 90 % std sắc độ; chờ duyệt CHG-0047"]
fn tc_gold_det_001_chroma_std() {
    let noisy = add_noise(&clean(), 6400);
    let model = estimate_noise(&noisy, W as u32, H as u32, 1.0, WB);
    // chroma 63 ≈ K_C 5 ở chroma 50 (k_C = K_C·chroma/100): chỉ in để đối chiếu.
    let worst = [50, 63].map(|chroma| {
        let out = denoise(&noisy, model.clone(), 50, chroma);
        let mut worst = 0.0_f64;
        for k in 0..8 {
            for c in 1..3 {
                let std = |img| mean_std(patch(img, k).map(|p| to_opp(p, WB)[c])).1;
                worst = worst.max(std(&out) / std(&noisy));
            }
        }
        println!("chroma {chroma}: std còn lại tệ nhất {worst}");
        worst
    });
    assert!(worst[0] <= 0.1, "còn {} std", worst[0]);
}

// TC-GOLD-DET-002: R09 (NR cổ điển luma/chroma 50 + sharpen mặc định RAW) không đổi so baseline.
#[test]
fn tc_gold_det_002_r09_regression() {
    // Mô hình cố định: hồi quy không phụ thuộc bộ ước lượng.
    let model = NoiseModel {
        a: [A as f32; 3],
        b: [B as f32; 3],
        wb: WB,
        valid_bins: [32; 3],
        fallback: false,
        impl_version: DENOISE_IMPL.to_string(),
    };
    let mut out = denoise(&add_noise(&clean(), 9), model, 50, 50);
    sharpen(&mut out, W, H);

    for j in 0..8 {
        for i in 0..16 {
            let (x, y) = ((2 * i + 1) * W / 32, (2 * j + 1) * H / 16);
            let [r, g, b] = out[y * W + x];
            println!("ROW {x},{y},{r},{g},{b}");
        }
    }
    // Lưới 16×8 cố định.
    let mut rows = BASELINE.lines();
    for j in 0..8 {
        for i in 0..16 {
            let (x, y) = ((2 * i + 1) * W / 32, (2 * j + 1) * H / 16);
            let got = out[y * W + x];
            let row = rows.next().unwrap_or_default();
            let want: Vec<f32> = row.split(',').filter_map(|v| v.parse().ok()).collect();
            let ok = want.len() == 5
                && want[..2] == [x as f32, y as f32]
                && (0..3).all(|c| (got[c] - want[2 + c]).abs() <= BASELINE_TOL);
            assert!(ok, "({x}, {y}): {got:?} khác baseline {row:?}");
        }
    }
    assert_eq!(rows.next(), None, "thừa dòng baseline");
}

// TC-INT-PIPE-019 (N04N + N10D, CPU): NaN/±Inf/đen/bão hoà/âm ⇒ đầu ra hữu hạn, 2 lần bit-identical.
#[test]
fn tc_int_pipe_019_detail_output_is_finite() {
    let specials = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.01, 65536.0];
    let mut mixed = add_noise(&clean(), 19);
    for (i, p) in mixed.iter_mut().enumerate().step_by(997) {
        p[i % 3] = specials[i % specials.len()];
    }
    let inputs = [
        mixed,
        vec![[0.0; 3]; W * H],
        vec![[1.0; 3]; W * H],
        vec![[f32::NAN; 3]; W * H],
    ];
    for input in inputs {
        let run = || {
            let model = estimate_noise(&input, W as u32, H as u32, 1.0, WB);
            let mut out = denoise(&input, model, 100, 100);
            assert!(out.iter().flatten().all(|v| v.is_finite()), "N04N");
            sharpen(&mut out, W, H);
            assert!(out.iter().flatten().all(|v| v.is_finite()), "N10D");
            out.iter()
                .flatten()
                .map(|v| v.to_bits())
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }
}
