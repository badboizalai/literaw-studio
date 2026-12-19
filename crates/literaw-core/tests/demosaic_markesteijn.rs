//! SPEC-P03 T-P03-10 — golden Markesteijn-1 CPU trên dữ liệu tổng hợp.
//! shortcut: GT-24 chưa có (T-P03-03) → TC-GOLD-DEMOS-002 chạy trên ảnh màu band-limited tổng hợp;
//! thêm vòng GT-24 khi testdata có.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::many_single_char_names,
    clippy::type_complexity
)]

use literaw_color::measure::Mt0;
use literaw_core::nodes::demosaic::markesteijn::{markesteijn1_cpu, markesteijn3_cpu};
use literaw_core::nodes::demosaic::normalize::NormMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_testkit::demosaic_metrics::{cpsnr, false_color, maze_ratio};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};
use std::f64::consts::TAU;

const XTRANS: [Pattern; 2] = [Pattern::XTrans0, Pattern::XTrans3];

fn demosaic(rgb: &[[f32; 3]], w: usize, h: usize, p: Pattern) -> Vec<[f32; 3]> {
    let mut cfa = [[0u8; 6]; 6];
    for (y, row) in cfa.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            *v = p.color_at(x, y) as u8;
        }
    }
    let cfa = Cfa::XTrans(cfa);
    let data = remosaic(rgb, w, h, p);
    let m = NormMosaic {
        data: &data,
        width: w as u32,
        height: h as u32,
        cfa: &cfa,
        wb_ref: [1.0; 3],
    };
    let out = markesteijn1_cpu(&m).expect("M1");
    assert!(out.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
    out
}

fn demosaic_m3(rgb: &[[f32; 3]], w: usize, h: usize, p: Pattern) -> Vec<[f32; 3]> {
    let mut cfa = [[0u8; 6]; 6];
    for (y, row) in cfa.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            *v = p.color_at(x, y) as u8;
        }
    }
    let cfa = Cfa::XTrans(cfa);
    let data = remosaic(rgb, w, h, p);
    let m = NormMosaic {
        data: &data,
        width: w as u32,
        height: h as u32,
        cfa: &cfa,
        wb_ref: [1.0; 3],
    };
    let out = markesteijn3_cpu(&m).expect("M3");
    assert!(out.iter().flatten().all(|v| v.is_finite()), "NaN/Inf");
    out
}

/// Ảnh màu tuyến tính mượt (tổng sin tần số ≤ 0.06 cyc/px, chroma tương quan) — proxy GT.
fn smooth_color(n: usize) -> Vec<[f32; 3]> {
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f64, (i / n) as f64);
            let s = |fx: f64, fy: f64| (TAU * (fx * x + fy * y)).sin();
            let l = 0.35 + 0.2 * s(0.031, 0.017) + 0.12 * s(-0.013, 0.047) + 0.06 * s(0.052, 0.029);
            let r = l * (1.0 + 0.25 * s(0.011, 0.004));
            let b = l * (1.0 + 0.25 * s(-0.006, 0.009));
            [r as f32, l as f32, b as f32]
        })
        .collect()
}

// TC-GOLD-DEMOS-002 (M1, proxy tổng hợp): CPSNR (bỏ viền 16 px) ≥ 35.0 dB cả 2 pha X-Trans.
#[test]
fn m1_cpsnr_synthetic() {
    let n = 128;
    let gt = smooth_color(n);
    for p in XTRANS {
        let db = cpsnr(&gt, &demosaic(&gt, n, n, p), n, n, 16);
        println!("TC-GOLD-DEMOS-002 M1 {p:?}: CPSNR = {db:.2} dB");
        assert!(db >= 35.0, "{p:?}: {db:.2} dB < 35.0");
    }
}

/// Mask "xám có cạnh": pixel có |∇| của GT > 0.02 trong lân cận 3×3, bỏ viền 16 px.
fn edge_mask(gt: &[[f32; 3]], n: usize, keep: impl Fn(usize, usize) -> bool) -> Vec<bool> {
    let g = |x: usize, y: usize| gt[y * n + x][1];
    (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            (16..n - 16).contains(&x)
                && (16..n - 16).contains(&y)
                && keep(x, y)
                && (y - 1..=y + 1).any(|yy| {
                    (x - 1..=x + 1).any(|xx| {
                        (g(xx + 1, yy) - g(xx - 1, yy)).abs()
                            + (g(xx, yy + 1) - g(xx, yy - 1)).abs()
                            > 0.02
                    })
                })
        })
        .collect()
}

// TC-GOLD-DEMOS-003 (maze M1): maze ≤ 2.0 trên xám phẳng có nhiễu Poisson-Gauss (ISO 100/3200/12800).
#[test]
fn m1_maze_synthetic() {
    let n = 256;
    for (iso, seed) in [(100, 1), (3200, 2), (12800, 3)] {
        let mut gt = golden_gen::charts::flat_gray(n, 0.18);
        golden_gen::charts::add_noise(&mut gt, iso, seed);
        for p in XTRANS {
            let g: Vec<f32> = demosaic(&gt, n, n, p).iter().map(|c| c[1]).collect();
            let maze = maze_ratio(&g, n, n);
            println!("TC-GOLD-DEMOS-003 M1 ISO{iso} {p:?}: maze = {maze:.3}");
            assert!(maze <= 2.0, "ISO{iso} {p:?}: maze {maze:.3} > 2.0");
        }
    }
}

// TC-GOLD-DEMOS-003 (false color M1): chỉ báo cáo — ngưỡng ≤ 2.0 áp cho M1 đầy đủ (gồm median
// chênh màu §3.5, T-P03-12). Ở đây chỉ chặn NaN và giá trị vô lý.
#[test]
fn m1_false_color_report() {
    let mt0 = Mt0::new().expect("Mt0");
    let n = 128;
    let star_r = |x: usize, y: usize| {
        let (dx, dy) = (x as f64 - n as f64 / 2.0, y as f64 - n as f64 / 2.0);
        dx.hypot(dy) >= n as f64 / 4.0
    };
    let charts: [(&str, Vec<[f32; 3]>, &dyn Fn(usize, usize) -> bool); 2] = [
        (
            "slanted_edge_5deg",
            golden_gen::charts::slanted_edge(n, 5.0),
            &|_, _| true,
        ),
        (
            "siemens_star_16",
            golden_gen::charts::siemens_star(n, 16),
            &star_r,
        ),
    ];
    for (name, gt, keep) in &charts {
        let mask = edge_mask(gt, n, keep);
        for p in XTRANS {
            let lab: Vec<[f32; 3]> = demosaic(gt, n, n, p)
                .iter()
                .map(|&c| mt0.lab(c, 1.0).map(|v| v as f32))
                .collect();
            let fc = false_color(&lab, &mask);
            println!("TC-GOLD-DEMOS-003 M1 {name} {p:?}: false_color = {fc:.3} (chưa median)");
            assert!(fc.is_finite() && fc < 20.0, "{name} {p:?}: {fc}");
        }
    }
}

// TC-GOLD-DEMOS-002 (M3, proxy tổng hợp): M3 ≥ M1 + 0.5 dB và ≥ 35.5 dB cả 2 pha X-Trans.
#[test]
fn m3_cpsnr_synthetic() {
    let n = 128;
    let gt = smooth_color(n);
    for p in XTRANS {
        let m1_db = cpsnr(&gt, &demosaic(&gt, n, n, p), n, n, 16);
        let m3_db = cpsnr(&gt, &demosaic_m3(&gt, n, n, p), n, n, 16);
        println!(
            "TC-GOLD-DEMOS-002 M3 {p:?}: M1 = {m1_db:.2} dB, M3 = {m3_db:.2} dB (Δ = {:+.2} dB)",
            m3_db - m1_db
        );
        assert!(
            m3_db >= m1_db + 0.5,
            "{p:?}: M3 {m3_db:.2} dB < M1 + 0.5 ({:.2} dB)",
            m1_db + 0.5
        );
        assert!(m3_db >= 35.5, "{p:?}: M3 {m3_db:.2} dB < 35.5");
    }
}

// TC-GOLD-DEMOS-003 (maze M3): maze ≤ 1.5 trên xám phẳng có nhiễu Poisson-Gauss (ISO 100/3200/12800).
#[test]
fn m3_maze_synthetic() {
    let n = 256;
    for (iso, seed) in [(100, 1), (3200, 2), (12800, 3)] {
        let mut gt = golden_gen::charts::flat_gray(n, 0.18);
        golden_gen::charts::add_noise(&mut gt, iso, seed);
        for p in XTRANS {
            let g: Vec<f32> = demosaic_m3(&gt, n, n, p).iter().map(|c| c[1]).collect();
            let maze = maze_ratio(&g, n, n);
            println!("TC-GOLD-DEMOS-003 M3 ISO{iso} {p:?}: maze = {maze:.3}");
            assert!(maze <= 1.5, "ISO{iso} {p:?}: maze {maze:.3} > 1.5");
        }
    }
}

// TC-GOLD-DEMOS-003 (false color M3 sau median §3.5): slanted_edge ≤ 1.5; Siemens star báo cáo.
#[test]
fn m3_false_color_synthetic() {
    let mt0 = Mt0::new().expect("Mt0");
    let n = 128;
    let star_r = |x: usize, y: usize| {
        let (dx, dy) = (x as f64 - n as f64 / 2.0, y as f64 - n as f64 / 2.0);
        dx.hypot(dy) >= n as f64 / 4.0
    };
    let edge = golden_gen::charts::slanted_edge(n, 5.0);
    let edge_m = edge_mask(&edge, n, |_, _| true);
    for p in XTRANS {
        let lab: Vec<[f32; 3]> = demosaic_m3(&edge, n, n, p)
            .iter()
            .map(|&c| mt0.lab(c, 1.0).map(|v| v as f32))
            .collect();
        let fc = false_color(&lab, &edge_m);
        println!("TC-GOLD-DEMOS-003 M3 slanted_edge_5deg {p:?}: false_color = {fc:.3}");
        assert!(fc <= 1.5, "slanted_edge_5deg {p:?}: {fc:.3} > 1.5");
    }
    let star = golden_gen::charts::siemens_star(n, 16);
    let star_m = edge_mask(&star, n, star_r);
    for p in XTRANS {
        let lab: Vec<[f32; 3]> = demosaic_m3(&star, n, n, p)
            .iter()
            .map(|&c| mt0.lab(c, 1.0).map(|v| v as f32))
            .collect();
        let fc = false_color(&lab, &star_m);
        println!("TC-GOLD-DEMOS-003 M3 siemens_star_16 {p:?}: false_color = {fc:.3}");
        assert!(fc.is_finite() && fc < 20.0, "siemens_star_16 {p:?}: {fc}");
    }
}

// TC-INT-PIPE-019 (M3 CPU: 0 NaN/Inf trên biên độ cực đại, toàn 0, toàn bão hòa).
#[test]
fn m3_no_nan_on_extremes() {
    let (w, h) = (36usize, 36usize);
    let zero = vec![[0.0f32; 3]; w * h];
    let ones = vec![[1.0f32; 3]; w * h];
    let checker: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let v = if ((i % w) + (i / w)) % 2 == 0 {
                0.0
            } else {
                10.0
            };
            [v; 3]
        })
        .collect();
    for img in [&zero, &ones, &checker] {
        for p in XTRANS {
            let out = demosaic_m3(img, w, h, p);
            assert!(out.iter().flatten().all(|v| v.is_finite()));
        }
    }
}
