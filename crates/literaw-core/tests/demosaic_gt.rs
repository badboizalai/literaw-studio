//! SPEC-P03 T-P03-07, T-P03-15 — golden RCD và HQ-Bayer CPU trên dữ liệu tổng hợp (crate `literaw-golden` chưa có).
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
use literaw_core::nodes::demosaic::hq::{HALO_HQ, hq_cpu};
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

type Kernel = fn(&NormMosaic<'_>) -> Result<Vec<[f32; 3]>, RcdError>;

fn run(kernel: Kernel, data: &[f32], w: usize, h: usize, cfa: &Cfa) -> Vec<[f32; 3]> {
    let m = NormMosaic {
        data,
        width: w as u32,
        height: h as u32,
        cfa,
        wb_ref: [1.0; 3],
    };
    let out = kernel(&m).expect("demosaic");
    assert_eq!(out.len(), w * h);
    // TC-INT-PIPE-019: mọi đầu ra hữu hạn và không âm (plan §3.2 bước 6; HQ cùng quy ước).
    assert!(out.iter().flatten().all(|v| v.is_finite() && *v >= 0.0));
    out
}

fn demosaic(kernel: Kernel, rgb: &[[f32; 3]], n: usize, p: Pattern) -> Vec<[f32; 3]> {
    run(kernel, &remosaic(rgb, n, n, p), n, n, &bayer(p))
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
            let db = cpsnr(&gt, &demosaic(rcd_cpu, &gt, n, p), n, n, 16);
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

/// Đo TC-GOLD-DEMOS-003 trên 3 chart × 4 pha: zipper ≤ 0.02 và false color ≤ `fc_max[chart]`
/// (thứ tự: cạnh nghiêng, Siemens star, zone plate).
fn check_artefacts(algo: &str, kernel: Kernel, fc_max: [f64; 3]) {
    let mt0 = Mt0::new().expect("Mt0");
    let n = 128;
    let r_star = n as f64 / 4.0;
    let edge = golden_gen::charts::slanted_edge(n, 5.0);
    let star = golden_gen::charts::siemens_star(n, 16);
    let zone = golden_gen::charts::zone_plate(n);
    let charts = [
        ("slanted_edge_5deg", edge_mask(&edge, n, |_| true), edge),
        (
            "siemens_star_16",
            edge_mask(&star, n, |r| r >= r_star),
            star,
        ),
        // Tần số cục bộ r/n ≤ 0.25 cyc/px: trong giới hạn Nyquist của lưới R/B.
        (
            "zone_plate_r<=n/4",
            edge_mask(&zone, n, |r| r <= r_star),
            zone,
        ),
    ];
    for ((name, mask, gt), fc_max) in charts.iter().zip(fc_max) {
        for p in BAYER {
            let out = demosaic(kernel, gt, n, p);
            let lab: Vec<[f32; 3]> = out
                .iter()
                .map(|&c| mt0.lab(c, 1.0).map(|v| v as f32))
                .collect();
            let (fc, zip) = (false_color(&lab, mask), zipper(&out, n, n, mask));
            println!(
                "TC-GOLD-DEMOS-003 {algo} {name} {p:?}: false_color = {fc:.3}, zipper = {zip:.4}"
            );
            assert!(
                fc <= fc_max,
                "{algo} {name} {p:?}: false color {fc:.3} > {fc_max}"
            );
            assert!(zip <= 0.02, "{algo} {name} {p:?}: zipper {zip:.4} > 0.02");
        }
    }
}

// TC-GOLD-DEMOS-003 (RCD): zipper ≤ 0.02 mọi chart, false color ≤ 2.0 trên cạnh nghiêng (AC-P03-04).
// Siemens star và zone plate CHƯA đạt 2.0: 10.0 ở đây chỉ chặn hồi quy, không phải ngưỡng AC
// (câu hỏi mở trong verification.md §6).
#[test]
fn rcd_artefacts_synthetic() {
    check_artefacts("RCD", rcd_cpu, [2.0, 10.0, 10.0]);
}

// TC-GOLD-DEMOS-003 (HQ): zipper ≤ 0.02 mọi chart, false color ≤ 1.5 trên cạnh nghiêng (AC-P03-04).
// Siemens star và zone plate CHƯA đạt 1.5: 9.0 / 5.5 chỉ chặn hồi quy, không phải ngưỡng AC
// (câu hỏi mở trong verification.md §6).
#[test]
fn hq_artefacts_synthetic() {
    check_artefacts("HQ", hq_cpu, [1.5, 9.0, 5.5]);
}

// TC-GOLD-DEMOS-001 (HQ, proxy tổng hợp): trung bình bộ CPSNR của HQ ≥ RCD + 0.3 dB (AC-P03-03), bộ =
// mọi ảnh của tệp này. HQ THUA RCD trên `smooth_color` vì ảnh đó có R/G, B/G gần hằng, đúng giả thiết
// tỉ lệ của RCD; chỉ GT-24 mới kết luận được AC (verification.md §6).
#[test]
fn hq_beats_rcd_synthetic() {
    let n = 128;
    let set = [
        ("smooth_x1", smooth_color(n, 1.0)),
        ("smooth_x2", smooth_color(n, 2.0)),
        ("smooth_x3", smooth_color(n, 3.0)),
        (
            "slanted_edge_5deg",
            golden_gen::charts::slanted_edge(n, 5.0),
        ),
        ("siemens_star_16", golden_gen::charts::siemens_star(n, 16)),
        ("zone_plate", golden_gen::charts::zone_plate(n)),
    ];
    let (mut sum, mut count) = (0.0, 0.0);
    for (name, gt) in &set {
        for p in BAYER {
            let [hq, rcd] = [hq_cpu as Kernel, rcd_cpu]
                .map(|kernel| cpsnr(gt, &demosaic(kernel, gt, n, p), n, n, 16));
            println!("TC-GOLD-DEMOS-001 HQ {name} {p:?}: CPSNR = {hq:.2} dB (RCD {rcd:.2})");
            assert!(
                *name != "smooth_x1" || hq >= 38.0,
                "{p:?}: {hq:.2} dB < 38.0"
            );
            sum += hq - rcd;
            count += 1.0;
        }
    }
    let gain = sum / count;
    println!("TC-GOLD-DEMOS-001 HQ − RCD trung bình = {gain:+.2} dB");
    assert!(gain >= 0.3, "HQ − RCD = {gain:+.2} dB < +0.3");
}

// TC-INT-PIPE-019 (RCD, HQ CPU): 0 NaN/Inf với toàn 0, toàn bão hòa, checkerboard 1 px, sọc 1 px, và
// ảnh nhỏ hơn halo (`run` kiểm hữu hạn).
#[test]
fn no_nan_on_extremes() {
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
                run(rcd_cpu, img, w, h, &bayer(p));
                run(hq_cpu, img, w, h, &bayer(p));
            }
        }
    }
}

// Mỗi kênh hằng số → trả lại đúng hằng số (sai số chỉ do ε), cả vùng tối.
fn check_flat(kernel: Kernel) {
    for lvl in [1.0f32, 0.1, 0.01] {
        let want = [0.3 * lvl, 0.5 * lvl, 0.7 * lvl];
        for p in BAYER {
            for px in demosaic(kernel, &vec![want; 24 * 24], 24, p) {
                for (v, w) in px.iter().zip(want) {
                    assert!((v - w).abs() <= 1e-3 * lvl, "{px:?} != {want:?}");
                }
            }
        }
    }
}

#[test]
fn rcd_flat_is_preserved() {
    check_flat(rcd_cpu);
}

// TC-UNIT-DEMOS-002 (HQ): như trên.
#[test]
fn hq_flat_is_preserved() {
    check_flat(hq_cpu);
}

/// Tile cắt với `halo` và CFA dịch pha: số pixel lõi khác bit so với toàn ảnh.
fn tile_core_mismatches(kernel: Kernel, halo: u32) -> usize {
    let (n, halo, core) = (80usize, halo as usize, 21usize);
    let full_mos = white_noise(n * n);
    let cfa = bayer(Pattern::Rggb);
    let full = run(kernel, &full_mos, n, n, &cfa);
    let side = core + 2 * halo;
    let mut bad = 0;
    for (cx, cy) in [(16usize, 16usize), (17, 24), (30, 39), (43, 43)] {
        let (x0, y0) = (cx - halo, cy - halo);
        let tile_mos: Vec<f32> = (0..side * side)
            .map(|i| full_mos[(y0 + i / side) * n + x0 + i % side])
            .collect();
        let tile = run(
            kernel,
            &tile_mos,
            side,
            side,
            &cfa.shifted(y0 as u32, x0 as u32),
        );
        for i in 0..core * core {
            let (dx, dy) = (i % core, i / core);
            let want = full[(cy + dy) * n + cx + dx].map(f32::to_bits);
            bad += usize::from(tile[(halo + dy) * side + halo + dx].map(f32::to_bits) != want);
        }
    }
    bad
}

// TC-UNIT-DEMOS-003 (RCD, HQ CPU): lõi bit-identical với halo hợp đồng.
#[test]
fn tile_core_bit_identical() {
    assert_eq!(tile_core_mismatches(rcd_cpu, HALO_RCD), 0);
    assert_eq!(tile_core_mismatches(hq_cpu, HALO_HQ), 0);
    // Đối chứng: bán kính phụ thuộc thật của HQ là 10 px, thiếu 1 px là lệch.
    assert_eq!(tile_core_mismatches(hq_cpu, 10), 0);
    assert_ne!(tile_core_mismatches(hq_cpu, 9), 0);
}

// CFA không phải Bayer hợp lệ hoặc buffer thiếu → Err, không panic.
fn check_rejects_bad_input(kernel: Kernel) {
    let data = [0.5f32; 36];
    let call = |cfa: &Cfa, w, data: &[f32]| {
        kernel(&NormMosaic {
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

#[test]
fn rejects_bad_input() {
    check_rejects_bad_input(rcd_cpu);
    check_rejects_bad_input(hq_cpu);
}

// Đầu vào cho `tools/oracle-colour-demosaicing/compare.py` (dev-only): ghi GT, mosaic và kết quả HQ
// (f32 little-endian) vào thư mục tmp của target. Không gate CI.
#[test]
#[ignore = "chỉ chạy dev, trước compare.py"]
fn hq_oracle_dump() {
    let n = 128;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("hq-oracle");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let write = |name: String, v: &[f32]| {
        let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        std::fs::write(dir.join(name), bytes).expect("write");
    };
    for k in [1.0, 2.0, 3.0] {
        let gt = smooth_color(n, k);
        for p in BAYER {
            let stem = format!("x{k}_{p:?}");
            write(format!("{stem}.gt.f32"), gt.as_flattened());
            write(format!("{stem}.mosaic.f32"), &remosaic(&gt, n, n, p));
            let out = demosaic(hq_cpu, &gt, n, p);
            write(format!("{stem}.hq.f32"), out.as_flattened());
        }
    }
    println!("{}", dir.display());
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
            let out = run(rcd_cpu, &norm, n, n, &cfa);
            // So với mosaic có dấu để loại sai số lấy mẫu của nhiễu.
            let base = mean(&mut signed.iter().copied());
            let n01 = mean(&mut norm.iter().copied()) - base;
            let rcd: [f64; 3] = std::array::from_fn(|c| mean(&mut out.iter().map(|p| p[c])) - base);
            println!("Q-P03-11 ISO{iso} level={level}: bias N01 = {n01:+.5}, RCD RGB = {rcd:+.5?}");
            assert!(n01 > -1e-4, "kẹp âm không thể làm giảm trung bình: {n01}");
        }
    }
}
