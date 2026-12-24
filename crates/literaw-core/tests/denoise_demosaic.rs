//! CHG-0055 — nhiễu sắc độ còn lại của N04N khi nhiễu đi qua mosaic → demosaic (Bayer và X-Trans).
//!
//! Bảng số của proposal:
//! `cargo test --release -p literaw-core --test denoise_demosaic -- --ignored --nocapture report`
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::many_single_char_names
)]

use literaw_core::nodes::demosaic::hq::hq_cpu;
use literaw_core::nodes::demosaic::markesteijn::{markesteijn1_cpu, markesteijn3_cpu};
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::rcd_cpu;
use literaw_core::nodes::denoise::atrous::{decompose, from_opp, to_opp};
use literaw_core::nodes::denoise::noise_model::estimate_noise;
use literaw_core::nodes::denoise::{DenoiseConsts, DenoiseResolved, NoiseModel};
use literaw_core::ops::pyramid::Plane;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};
use std::f64::consts::TAU;

type Px = [f32; 3];

/// 3×2 ô 256 px.
const W: usize = 768;
const H: usize = 512;
const CELL: usize = 256;
const CELLS: usize = 6;
/// SYN-NOISE (khớp `tools/dev/syn_noise.py`).
const ISO400: (f64, f64) = (1e-4, 2e-7);
const ISO6400: (f64, f64) = (3e-3, 1.6e-5);
/// Vật xám; WB đưa về trung tính như `literaw-testkit/tests/detail.rs`.
const CAM: [f64; 3] = [0.6, 1.0, 0.8];
const WB: Px = [1.0 / 0.6, 1.0, 1.25];
/// std nhiễu trắng đơn vị qua à trous B3, thang 1..6 (1..4 = `DenoiseConsts::ETA`).
const ETA: [f64; 6] = [0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Algo {
    /// Không mosaic: nhiễu trắng từng pixel như TC-GOLD-DET-001.
    White,
    Rcd,
    Hq,
    M1,
    M3,
}
const DEMOSAICED: [Algo; 4] = [Algo::Rcd, Algo::Hq, Algo::M1, Algo::M3];

/// Ô xám phẳng, mức 0,1…0,85 nhân `scale`.
fn flat(scale: f64) -> Vec<Px> {
    (0..W * H)
        .map(|i| {
            let cell = i % W / CELL + i / W / CELL * 3;
            CAM.map(|c| ((0.1 + 0.15 * cell as f64) * c * scale) as f32)
        })
        .collect()
}

/// Nhiễu Poisson-Gauss xấp xỉ chuẩn, cắt ở white = 1.
fn add_noise(img: &[Px], (a, b): (f64, f64), mut seed: u64) -> Vec<Px> {
    let mut uniform = move || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    img.iter()
        .map(|p| {
            p.map(|v| {
                let g = (-2.0 * uniform().ln()).sqrt() * (TAU * uniform()).cos();
                let mu = f64::from(v);
                ((mu + (a * mu + b).sqrt() * g) as f32).min(1.0)
            })
        })
        .collect()
}

/// Lấy mẫu CFA rồi demosaic; kernel chạy trên dữ liệu đã nhân `wb_ref` như sau N01.
fn demosaic(algo: Algo, rgb: &[Px]) -> Vec<Px> {
    if algo == Algo::White {
        return rgb.to_vec();
    }
    let balanced: Vec<Px> = rgb
        .iter()
        .map(|p| std::array::from_fn(|c| p[c] * WB[c]))
        .collect();
    let bayer = matches!(algo, Algo::Rcd | Algo::Hq);
    let pattern = if bayer {
        Pattern::Rggb
    } else {
        Pattern::XTrans0
    };
    let c = |x, y| pattern.color_at(x, y) as u8;
    let cfa = if bayer {
        Cfa::Bayer([[c(0, 0), c(1, 0)], [c(0, 1), c(1, 1)]])
    } else {
        Cfa::XTrans(std::array::from_fn(|y| std::array::from_fn(|x| c(x, y))))
    };
    let m = NormMosaic {
        data: &remosaic(&balanced, W, H, pattern),
        width: W as u32,
        height: H as u32,
        cfa: &cfa,
        wb_ref: WB,
    };
    let out = match algo {
        Algo::Rcd => rcd_cpu(&m).expect("rcd"),
        Algo::Hq => hq_cpu(&m).expect("hq"),
        Algo::M1 => markesteijn1_cpu(&m).expect("m1"),
        _ => markesteijn3_cpu(&m).expect("m3"),
    };
    out.iter()
        .map(|p| std::array::from_fn(|c| p[c] / WB[c]))
        .collect()
}

fn estimate(img: &[Px]) -> NoiseModel {
    estimate_noise(img, W as u32, H as u32, 1.0, WB)
}

fn plane(img: &[Px], c: usize) -> Plane {
    Plane::from_fn(W, H, |x, y| to_opp(img[y * W + x], WB)[c])
}

/// σ của C₁, C₂ từ phương sai camera (plan §2.3).
fn sigma_c(var: [f64; 3]) -> [f64; 2] {
    let [r, g, b]: [f64; 3] = std::array::from_fn(|c| f64::from(WB[c]).powi(2) * var[c]);
    [f64::midpoint(r, b).sqrt(), ((r + 4.0 * g + b) / 6.0).sqrt()]
}

/// N04N chỉ phần sắc độ với số thang và hệ số `h` tùy ý; `h` = 1 × 4 thang trùng `apply_cpu`.
struct Chroma {
    noisy: [Plane; 2],
    details: [Vec<Plane>; 2],
    sigma: Vec<[f64; 2]>,
}

impl Chroma {
    fn new(img: &[Px], m: &NoiseModel) -> Self {
        let c2: [Plane; 3] = std::array::from_fn(|c| decompose(&plane(img, c), 2).1);
        let sigma = (0..W * H)
            .map(|i| {
                let mu = from_opp(std::array::from_fn(|c| c2[c].data[i]), WB);
                sigma_c(std::array::from_fn(|c| {
                    f64::from(m.a[c]) * f64::from(mu[c].max(0.0)) + f64::from(m.b[c])
                }))
            })
            .collect();
        let noisy: [Plane; 2] = std::array::from_fn(|c| plane(img, c + 1));
        let details = std::array::from_fn(|c| decompose(&noisy[c], ETA.len()).0);
        Self {
            noisy,
            details,
            sigma,
        }
    }

    /// `k_c = ∞` xóa sạch các thang có trong `h`: cận dưới của mọi bộ ngưỡng.
    fn denoise(&self, h: &[f64], k_c: f64) -> [Plane; 2] {
        std::array::from_fn(|c| {
            let mut out = self.noisy[c].clone();
            for ((w, h), eta) in self.details[c].iter().zip(h).zip(ETA) {
                for ((o, &w), s) in out.data.iter_mut().zip(&w.data).zip(&self.sigma) {
                    let t = (k_c * h * eta * s[c]) as f32;
                    *o -= w.clamp(-t, t);
                }
            }
            out
        })
    }
}

/// std của 4 mảng 64 px trong ô `cell` (cỡ mảng của AC-P09-03 và công cụ đo ảnh thật).
fn stds(p: &Plane, cell: usize) -> [f64; 4] {
    std::array::from_fn(|k| {
        let (x0, y0) = (
            cell % 3 * CELL + 48 + k % 2 * 96,
            cell / 3 * CELL + 48 + k / 2 * 96,
        );
        let v = p.crop(x0, y0, 64, 64).data;
        let n = v.len() as f64;
        let mean = v.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
        (v.iter()
            .map(|&v| (f64::from(v) - mean).powi(2))
            .sum::<f64>()
            / n)
            .sqrt()
    })
}

/// std sau / std trước của mọi mảng × {C₁, C₂}, tăng dần.
fn residuals(before: &[Plane; 2], after: &[Plane; 2]) -> Vec<f64> {
    let mut v: Vec<f64> = (0..CELLS)
        .flat_map(|cell| {
            (0..2).flat_map(move |c| {
                let (a, b) = (stds(&after[c], cell), stds(&before[c], cell));
                (0..4).map(move |k| a[k] / b[k])
            })
        })
        .collect();
    v.sort_by(f64::total_cmp);
    v
}

fn median(sorted: &[f64]) -> f64 {
    sorted[sorted.len() / 2]
}

/// Trung bình bình phương trên mọi mảng của std(w_j)/(η_j·σ_C) với σ mô phỏng ở cảm biến;
/// nhiễu trắng ⇒ 1. Phần tử cuối: std cả kênh / σ_C.
fn scale_gains(img: &[Px], noise: (f64, f64)) -> [[f64; 7]; 2] {
    let clean = flat(1.0);
    std::array::from_fn(|c| {
        let p = plane(img, c + 1);
        let details = decompose(&p, ETA.len()).0;
        std::array::from_fn(|j| {
            let (w, eta) = details.get(j).map_or((&p, 1.0), |w| (w, ETA[j]));
            let ms: f64 = (0..CELLS)
                .flat_map(|cell| {
                    let px = clean[cell / 3 * CELL * W + cell % 3 * CELL];
                    let s = sigma_c(px.map(|mu| noise.0 * f64::from(mu) + noise.1))[c];
                    stds(w, cell).map(|v| (v / (eta * s)).powi(2))
                })
                .sum();
            (ms / (CELLS * 4) as f64).sqrt()
        })
    })
}

// CHG-0055: demosaic nội suy ⇒ nhiễu sắc độ giảm ở thang 1 và tăng ở thang 3–4 so với mô hình trắng.
#[test]
fn demosaic_moves_chroma_noise_to_coarse_scales() {
    let noisy = add_noise(&flat(1.0), ISO6400, 1);
    for g in scale_gains(&noisy, ISO6400) {
        assert!(
            g[..4].iter().all(|g| (g - 1.0).abs() < 0.1),
            "đối chứng nhiễu trắng {g:?}"
        );
    }
    for algo in DEMOSAICED {
        for g in scale_gains(&demosaic(algo, &noisy), ISO6400) {
            assert!(g[0] < 0.5 && g[3] > 1.3, "{algo:?}: {g:?}");
        }
    }
}

// CHG-0055: xóa sạch cả 4 thang vẫn còn > 10 % std với HQ/M1/M3 ⇒ không bộ (k_C, h) nào đạt AC-P09-03.
#[test]
fn four_scales_cannot_reach_target_after_demosaic() {
    let noisy = add_noise(&flat(1.0), ISO6400, 1);
    let floor = |algo| {
        let img = demosaic(algo, &noisy);
        let chroma = Chroma::new(&img, &estimate(&img));
        median(&residuals(
            &chroma.noisy,
            &chroma.denoise(&[1.0; DenoiseConsts::SCALES], f64::INFINITY),
        ))
    };
    let white = floor(Algo::White);
    assert!(white <= 0.05, "đối chứng nhiễu trắng {white}");
    for algo in [Algo::Hq, Algo::M1, Algo::M3] {
        let left = floor(algo);
        assert!(left > 0.1, "{algo:?}: {left}");
    }
}

/// N04N của sản phẩm.
fn apply_cpu(img: &[Px], model: NoiseModel, luma: i16, chroma: i16) -> [Plane; 2] {
    let mut p = DevelopParams::defaults_for(SourceKind::Raw).denoise;
    (p.luma, p.chroma) = (luma, chroma);
    let mut out = img.to_vec();
    DenoiseResolved::from_params(&p, 0, model).apply_cpu(&mut out, W as u32, H as u32);
    std::array::from_fn(|c| plane(&out, c + 1))
}

// TC-GOLD-DET-001 (chroma std, AC-P09-03) trên ảnh đã qua demosaic: còn ≤ 10 % ở mọi mảng.
#[test]
#[ignore = "CHG-0055: chưa đạt, chờ duyệt phương án"]
fn tc_gold_det_001_chroma_std_after_demosaic() {
    let noisy = add_noise(&flat(1.0), ISO6400, 1);
    let worst: Vec<_> = DEMOSAICED
        .into_iter()
        .map(|algo| {
            let img = demosaic(algo, &noisy);
            let before = std::array::from_fn(|c| plane(&img, c + 1));
            let v = residuals(&before, &apply_cpu(&img, estimate(&img), 50, 50));
            (algo, median(&v), v[v.len() - 1])
        })
        .collect();
    assert!(worst.iter().all(|w| w.2 <= 0.1), "{worst:?}");
}

const CANDIDATES: [(&str, &[f64]); 7] = [
    ("hiện tại: 4 thang, h = 1", &[1.0; 4]),
    ("A: 4 thang, h = 1 2 3 3", &[1.0, 2.0, 3.0, 3.0]),
    ("B0: 5 thang, h = 1", &[1.0; 5]),
    ("B: 5 thang, h = 1 2 3 3 3", &[1.0, 2.0, 3.0, 3.0, 3.0]),
    ("C0: 6 thang, h = 1", &[1.0; 6]),
    (
        "C2: 6 thang, h = 1 1,5 2 2,5 2,5 2,5",
        &[1.0, 1.5, 2.0, 2.5, 2.5, 2.5],
    ),
    (
        "C: 6 thang, h = 1 2 3 3 3 3",
        &[1.0, 2.0, 3.0, 3.0, 3.0, 3.0],
    ),
];
const SEEDS: [u64; 3] = [1, 2, 3];

fn summary(mut v: Vec<f64>) -> String {
    v.sort_by(f64::total_cmp);
    let ok = v.iter().filter(|v| **v <= 0.1).count();
    format!(
        "{:.3} / {:.3} / {ok}/{}",
        median(&v),
        v[v.len() - 1],
        v.len()
    )
}

fn report_gains() {
    println!("\n## std(w_j)/(η_j·σ_C) thang 1..6 | std cả kênh/σ_C");
    for (iso, noise) in [(400, ISO400), (6400, ISO6400)] {
        let noisy = add_noise(&flat(1.0), noise, 1);
        for algo in [Algo::White].into_iter().chain(DEMOSAICED) {
            let [c1, c2] = scale_gains(&demosaic(algo, &noisy), noise);
            println!("ISO {iso} {algo:?}: C1 {c1:.2?} C2 {c2:.2?}");
        }
    }
}

/// Phẳng ISO 6400: trung vị / xấu nhất / số mảng ≤ 10 %.
fn report_flat() {
    println!("\n## std sắc độ còn lại (trung vị / xấu nhất / ≤ 0,1)");
    for scale in [1.0, 0.12] {
        for algo in [Algo::White].into_iter().chain(DEMOSAICED) {
            let runs: Vec<_> = SEEDS
                .iter()
                .map(|&s| {
                    let img = demosaic(algo, &add_noise(&flat(scale), ISO6400, s));
                    let model = estimate(&img);
                    // Mô hình không fallback: cùng nhiễu và demosaic, đo trên biểu đồ sáng.
                    let bright = estimate(&demosaic(algo, &add_noise(&flat(1.0), ISO6400, s)));
                    (img, model, bright)
                })
                .collect();
            let bins: Vec<_> = runs
                .iter()
                .map(|r| (r.1.valid_bins, r.1.fallback))
                .collect();
            println!("\nmức × {scale} {algo:?} | bin, fallback {bins:?}");
            for (img, model, _) in &runs {
                let sim = Chroma::new(img, model).denoise(&[1.0; 4], 2.5);
                let real = apply_cpu(img, model.clone(), 0, 50);
                let max = (sim[0].data.iter().zip(&real[0].data))
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(max < 1e-5, "mô phỏng lệch apply_cpu {max}");
            }
            let sweep = |name: &str, dn: &[Chroma], h: &[f64]| {
                print!("| {name} |");
                for k_c in [1.25, 2.5, 5.0, f64::INFINITY] {
                    let v = dn
                        .iter()
                        .flat_map(|d| residuals(&d.noisy, &d.denoise(h, k_c)))
                        .collect();
                    print!(" {} |", summary(v));
                }
                println!();
            };
            let dn: Vec<_> = runs.iter().map(|r| Chroma::new(&r.0, &r.1)).collect();
            for (name, h) in CANDIDATES {
                sweep(name, &dn, h);
            }
            if runs.iter().any(|r| r.1.fallback) {
                let dn: Vec<_> = runs.iter().map(|r| Chroma::new(&r.0, &r.2)).collect();
                for (name, h) in [CANDIDATES[0], CANDIDATES[6]] {
                    sweep(&format!("{name}, mô hình không fallback"), &dn, h);
                }
            }
        }
    }
}

/// Texture màu sin·sin quanh xám 0,4: tỉ lệ biên độ C₁ giữ lại theo chu kỳ, so ảnh sạch cùng demosaic.
fn report_texture() {
    const PERIODS: [f64; CELLS] = [8.0, 16.0, 32.0, 64.0, 128.0, 256.0];
    println!("\n## biên độ C1 giữ lại ở chroma 25 | 50, chu kỳ {PERIODS:?} px");
    for (iso, noise) in [(400, ISO400), (6400, ISO6400)] {
        for amp in [0.05, 0.15] {
            let clean: Vec<Px> = (0..W * H)
                .map(|i| {
                    let (x, y) = (i % W, i / W);
                    let p = PERIODS[x / CELL + y / CELL * 3];
                    let s = amp * (TAU * x as f64 / p).sin() * (TAU * y as f64 / p).sin();
                    [
                        (CAM[0] * 0.4 * (1.0 + s)) as f32,
                        (CAM[1] * 0.4) as f32,
                        (CAM[2] * 0.4 * (1.0 - s)) as f32,
                    ]
                })
                .collect();
            for algo in [Algo::Rcd, Algo::Hq, Algo::M3] {
                let want = plane(&demosaic(algo, &clean), 1);
                let img = demosaic(algo, &add_noise(&clean, noise, 77));
                // Mô hình từ biểu đồ phẳng: tách khỏi sai số ước lượng do texture.
                let model = estimate(&demosaic(algo, &add_noise(&flat(1.0), noise, 1)));
                let chroma = Chroma::new(&img, &model);
                println!("\nISO {iso}, biên độ {amp}, {algo:?}");
                for (name, h) in CANDIDATES {
                    print!("| {name} |");
                    for k_c in [1.25, 2.5] {
                        let got = &chroma.denoise(h, k_c)[0];
                        for cell in 0..CELLS {
                            let at = |p: &Plane| {
                                let (x, y) = (cell % 3 * CELL + 64, cell / 3 * CELL + 64);
                                p.crop(x, y, 128, 128).data
                            };
                            let (mut xy, mut xx) = (0.0, 0.0);
                            for (g, w) in at(got).into_iter().zip(at(&want)) {
                                xy += f64::from(g) * f64::from(w);
                                xx += f64::from(w).powi(2);
                            }
                            print!(" {:.2}", xy / xx);
                        }
                        print!(" |");
                    }
                    println!();
                }
            }
        }
    }
}

#[test]
#[ignore = "bảng số của CHG-0055: chạy bản release"]
fn report() {
    report_gains();
    report_flat();
    report_texture();
}
