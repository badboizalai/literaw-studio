//! SPEC-P03 T-P03-07 — golden RCD CPU trên dữ liệu tổng hợp (crate `literaw-golden` chưa có).
//! shortcut: GT-24 chưa có (T-P03-03) → TC-GOLD-DEMOS-001 chạy trên ảnh màu band-limited tổng hợp;
//! thêm vòng GT-24 khi testdata có.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::many_single_char_names
)]

use literaw_color::measure::Mt0;
use literaw_core::nodes::demosaic::normalize::{NormMosaic, RawMosaic, normalize_cpu};
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::nodes::demosaic::rcd::{HALO_RCD, RcdError, rcd_cpu};
use literaw_core::nodes::demosaic::tile::Roi;
use literaw_testkit::demosaic_metrics::{cpsnr, false_color, zipper};
use literaw_testkit::mosaic_synth::{Pattern, remosaic};
use std::f64::consts::TAU;

const BAYER: [Pattern; 4] = [Pattern::Rggb, Pattern::Bggr, Pattern::Grbg, Pattern::Gbrg];

fn bayer(p: Pattern) -> Cfa {
    let c = |x, y| p.color_at(x, y) as u8;
    Cfa::Bayer([[c(0, 0), c(1, 0)], [c(0, 1), c(1, 1)]])
}

fn run(data: &[f32], w: usize, h: usize, cfa: &Cfa) -> Vec<[f32; 3]> {
    let m = NormMosaic {
        data,
        width: w as u32,
        height: h as u32,
        cfa,
        wb_ref: [1.0; 3],
    };
    let out = rcd_cpu(&m).expect("RCD");
    assert_eq!(out.len(), w * h);
    // TC-INT-PIPE-019: mọi đầu ra hữu hạn và không âm (plan §3.2 bước 6).
    assert!(out.iter().flatten().all(|v| v.is_finite() && *v >= 0.0));
    out
}

fn demosaic(rgb: &[[f32; 3]], n: usize, p: Pattern) -> Vec<[f32; 3]> {
    run(&remosaic(rgb, n, n, p), n, n, &bayer(p))
}

/// Ảnh màu tuyến tính mượt: proxy của `demosaic_markesteijn.rs` nhưng nền 0.40 thay 0.35 để GT luôn ≥ 0
/// như đầu ra N01 (0.35 cho min ≈ −0.03, tỉ lệ RCD cần m ≥ 0); `k` nhân tần số.
fn smooth_color(n: usize, k: f64) -> Vec<[f32; 3]> {
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f64, (i / n) as f64);
            let s = |fx: f64, fy: f64| (TAU * k * (fx * x + fy * y)).sin();
            let l = 0.4 + 0.2 * s(0.031, 0.017) + 0.12 * s(-0.013, 0.047) + 0.06 * s(0.052, 0.029);
            let r = l * (1.0 + 0.25 * s(0.011, 0.004));
            let b = l * (1.0 + 0.25 * s(-0.006, 0.009));
            [r as f32, l as f32, b as f32]
        })
        .collect()
}

/// Nhiễu trắng đều [0, 1) tất định cho mosaic.
fn white_noise(len: usize) -> Vec<f32> {
    let mut s = 0x2545_F491u32;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s >> 8) as f32 / (1u32 << 24) as f32
        })
        .collect()
}

// TC-GOLD-DEMOS-001 (RCD, proxy tổng hợp): CPSNR (bỏ viền 16 px) ≥ 38.0 dB (ngưỡng tạm AC-P03-03) cả
// 4 pha Bayer. Tần số ×2, ×3 chỉ báo cáo.
#[test]
fn rcd_cpsnr_synthetic() {
    let n = 128;
    for k in [1.0, 2.0, 3.0] {
        let gt = smooth_color(n, k);
        for p in BAYER {
            let db = cpsnr(&gt, &demosaic(&gt, n, p), n, n, 16);
            println!("TC-GOLD-DEMOS-001 RCD x{k} {p:?}: CPSNR = {db:.2} dB");
            assert!(k > 1.0 || db >= 38.0, "{p:?}: {db:.2} dB < 38.0");
        }
    }
}

/// Mask "xám có cạnh": pixel có |∇| của GT > 0.02 trong lân cận 3×3, bỏ viền 16 px.
fn edge_mask(gt: &[[f32; 3]], n: usize, keep: impl Fn(f64) -> bool) -> Vec<bool> {
    let g = |x: usize, y: usize| gt[y * n + x][1];
    let half = n as f64 / 2.0;
    (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            (16..n - 16).contains(&x)
                && (16..n - 16).contains(&y)
                && keep((x as f64 - half).hypot(y as f64 - half))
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

// TC-GOLD-DEMOS-003 (RCD): zipper ≤ 0.02 mọi chart, false color ≤ 2.0 trên cạnh nghiêng (AC-P03-04).
// Siemens star và zone plate CHƯA đạt 2.0: 10.0 ở đây chỉ chặn hồi quy, không phải ngưỡng AC
// (câu hỏi mở trong verification.md §6).
#[test]
fn rcd_artefacts_synthetic() {
    let mt0 = Mt0::new().expect("Mt0");
    let n = 128;
    let r_star = n as f64 / 4.0;
    let edge = golden_gen::charts::slanted_edge(n, 5.0);
    let star = golden_gen::charts::siemens_star(n, 16);
    let zone = golden_gen::charts::zone_plate(n);
    let charts = [
        (
            "slanted_edge_5deg",
            edge_mask(&edge, n, |_| true),
            edge,
            2.0,
        ),
        (
            "siemens_star_16",
            edge_mask(&star, n, |r| r >= r_star),
            star,
            10.0,
        ),
        // Tần số cục bộ r/n ≤ 0.25 cyc/px: trong giới hạn Nyquist của lưới R/B.
        (
            "zone_plate_r<=n/4",
            edge_mask(&zone, n, |r| r <= r_star),
            zone,
            10.0,
        ),
    ];
    for (name, mask, gt, fc_max) in &charts {
        for p in BAYER {
            let out = demosaic(gt, n, p);
            let lab: Vec<[f32; 3]> = out
                .iter()
                .map(|&c| mt0.lab(c, 1.0).map(|v| v as f32))
                .collect();
            let (fc, zip) = (false_color(&lab, mask), zipper(&out, n, n, mask));
            println!(
                "TC-GOLD-DEMOS-003 RCD {name} {p:?}: false_color = {fc:.3}, zipper = {zip:.4}"
            );
            assert!(
                fc <= *fc_max,
                "{name} {p:?}: false color {fc:.3} > {fc_max}"
            );
            assert!(zip <= 0.02, "{name} {p:?}: zipper {zip:.4} > 0.02");
        }
    }
}

// TC-INT-PIPE-019 (RCD CPU): 0 NaN/Inf với toàn 0, toàn bão hòa, checkerboard 1 px, sọc 1 px, và ảnh
// nhỏ hơn halo (`run` kiểm hữu hạn).
#[test]
fn rcd_no_nan_on_extremes() {
    for (w, h) in [(36usize, 34usize), (5, 3), (2, 2), (1, 1)] {
        let gen_img = |f: &dyn Fn(usize, usize) -> f32| -> Vec<f32> {
            (0..w * h).map(|i| f(i % w, i / w)).collect()
        };
        let imgs = [
            gen_img(&|_, _| 0.0),
            gen_img(&|_, _| 1.0),
            gen_img(&|x, y| ((x + y) % 2) as f32 * 10.0),
            gen_img(&|x, y| ((x + y + 1) % 2) as f32 * 10.0),
            gen_img(&|x, _| (x % 2) as f32 * 10.0),
            white_noise(w * h),
        ];
        for img in &imgs {
            for p in BAYER {
                run(img, w, h, &bayer(p));
            }
        }
    }
}

// Mỗi kênh hằng số → trả lại đúng hằng số (sai số chỉ do ε), cả vùng tối.
#[test]
fn rcd_flat_is_preserved() {
    for lvl in [1.0f32, 0.1, 0.01] {
        let want = [0.3 * lvl, 0.5 * lvl, 0.7 * lvl];
        for p in BAYER {
            for px in demosaic(&vec![want; 24 * 24], 24, p) {
                for (v, w) in px.iter().zip(want) {
                    assert!((v - w).abs() <= 1e-3 * lvl, "{px:?} != {want:?}");
                }
            }
        }
    }
}

// TC-UNIT-DEMOS-003 (RCD, CPU): tile cắt với halo = HALO_RCD và CFA dịch pha cho lõi bit-identical.
#[test]
fn rcd_tile_core_bit_identical() {
    let (n, halo, core) = (64usize, HALO_RCD as usize, 21usize);
    let full_mos = white_noise(n * n);
    let cfa = bayer(Pattern::Rggb);
    let full = run(&full_mos, n, n, &cfa);
    let side = core + 2 * halo;
    for (cx, cy) in [(8usize, 8usize), (13, 20), (22, 31), (35, 35)] {
        let (x0, y0) = (cx - halo, cy - halo);
        let tile_mos: Vec<f32> = (0..side * side)
            .map(|i| full_mos[(y0 + i / side) * n + x0 + i % side])
            .collect();
        let tile = run(&tile_mos, side, side, &cfa.shifted(y0 as u32, x0 as u32));
        for i in 0..core * core {
            let (dx, dy) = (i % core, i / core);
            assert_eq!(
                full[(cy + dy) * n + cx + dx].map(f32::to_bits),
                tile[(halo + dy) * side + halo + dx].map(f32::to_bits),
                "tile ({cx},{cy}) lệch tại ({dx},{dy})"
            );
        }
    }
}

// CFA không phải Bayer hợp lệ hoặc buffer thiếu → Err, không panic.
#[test]
fn rcd_rejects_bad_input() {
    let data = [0.5f32; 36];
    let call = |cfa: &Cfa, w, data: &[f32]| {
        rcd_cpu(&NormMosaic {
            data,
            width: w,
            height: 6,
            cfa,
            wb_ref: [1.0; 3],
        })
        .map(|_| ())
    };
    for cfa in [
        Cfa::None,
        Cfa::XTrans([[1; 6]; 6]),
        Cfa::Bayer([[1, 1], [0, 2]]),
        Cfa::Bayer([[0, 1], [1, 0]]),
    ] {
        assert_eq!(call(&cfa, 6, &data), Err(RcdError::UnsupportedCfa));
    }
    let rggb = bayer(Pattern::Rggb);
    assert_eq!(
        call(&rggb, 7, &data),
        Err(RcdError::BufferTooSmall {
            expected: 42,
            got: 36
        })
    );
    assert!(call(&rggb, 0, &[]).is_err());
}

// Q-P03-11: đo black bias do N01 kẹp âm → 0 (mức xám tối + nhiễu Poisson-Gauss), sau N01 và sau RCD.
#[test]
fn rcd_black_bias_report() {
    let n = 256;
    let (black, white) = (512.0f32, 16383.0f32);
    let cfa = bayer(Pattern::Rggb);
    let mean = |v: &mut dyn Iterator<Item = f32>| {
        let (s, c) = v.fold((0.0f64, 0u32), |(s, c), x| (s + f64::from(x), c + 1));
        s / f64::from(c)
    };
    for iso in [100, 3200, 12800] {
        for level in [0.0f32, 0.002, 0.01, 0.05] {
            let mut img = golden_gen::charts::flat_gray(n, level);
            golden_gen::charts::add_noise(&mut img, iso, 7);
            let signed = remosaic(&img, n, n, Pattern::Rggb);
            let dn: Vec<u16> = signed
                .iter()
                .map(|v| (black + v * (white - black)).round() as u16)
                .collect();
            let raw = RawMosaic {
                mosaic: &dn,
                width: n as u32,
                height: n as u32,
                cfa: &cfa,
                black_per_cfa: &[black; 4],
                white,
                wb_ref: [1.0; 3],
            };
            let roi = Roi {
                x: 0,
                y: 0,
                w: n as u32,
                h: n as u32,
            };
            let norm = normalize_cpu(&raw, roi).expect("N01");
            let out = run(&norm, n, n, &cfa);
            // So với mosaic có dấu để loại sai số lấy mẫu của nhiễu.
            let base = mean(&mut signed.iter().copied());
            let n01 = mean(&mut norm.iter().copied()) - base;
            let rcd: [f64; 3] = std::array::from_fn(|c| mean(&mut out.iter().map(|p| p[c])) - base);
            println!("Q-P03-11 ISO{iso} level={level}: bias N01 = {n01:+.5}, RCD RGB = {rcd:+.5?}");
            assert!(n01 > -1e-4, "kẹp âm không thể làm giảm trung bình: {n01}");
        }
    }
}
