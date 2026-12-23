//! T-P10-15 — golden N17 (CPU): SYN-GRID, preview vs export, viền TCA của SYN-CA.
//! Baseline: `testdata/golden/geometry/baseline.csv` (chờ Imaging ký; không sinh lại để ép xanh).
// shortcut: 10 ảnh G4 có viền chưa có trong testdata → chỉ SYN-CA; thêm khi có bộ G4.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::optics::autoca::estimate_tca;
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;
use literaw_core::pyramid::LinearImage;
use literaw_core::pyramid::cpu_ref::downsample2x;

const BASELINE: &str = include_str!("../../../testdata/golden/geometry/baseline.csv");
/// Đủ rộng cho sai khác libm giữa Linux/Windows, đủ chặt để bắt đổi kernel hay hình học.
const BASELINE_TOL: f32 = 1e-4;

fn lens(size: (u32, u32), distortion: DistortionModel, tca: TcaModel) -> LensResolved {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    }
}

fn identity(size: (u32, u32)) -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: size,
        out_size: size,
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    }
}

/// Méo + phối cảnh + xoay + crop 0,7 biết trước, ở độ phân giải nguồn `size`.
fn syn_grid_map(size: (u32, u32)) -> GeomMap {
    let p = Perspective {
        v: 15,
        h: -10,
        rotate: 0.0,
        scale: 100,
    };
    let Homography { h, h_inv } = perspective_homography(&p, size, None, true);
    let mut m = identity(size);
    m.out_size = (size.0 * 7 / 10, size.1 * 7 / 10);
    m.lens = Some(lens(
        size,
        DistortionModel::Poly3 { k1: -0.04 },
        TcaModel::None,
    ));
    (m.h, m.h_inv) = (h, h_inv);
    m.crop = CropRect {
        x: 0.15,
        y: 0.15,
        w: 0.7,
        h: 0.7,
        angle_deg: 7.0,
    };
    m
}

fn image((w, h): (u32, u32), f: impl Fn(f64, f64) -> [f64; 3]) -> LinearImage {
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (f64::from(x) + 0.5, f64::from(y) + 0.5)))
        .map(|(x, y)| {
            let [r, g, b] = f(x, y).map(|v| v as f32);
            [r, g, b, 1.0]
        })
        .collect();
    LinearImage { w, h, data }
}

/// Bàn cờ xoay, cạnh mềm; `k` phóng kênh quanh tâm ảnh 900×600.
fn checker(x: f64, y: f64, k: f64) -> f64 {
    let (dx, dy) = ((x - 450.0) / k, (y - 300.0) / k);
    let (s, c) = 0.3_f64.sin_cos();
    let f = std::f64::consts::PI / 37.0;
    let a = ((c * dx + s * dy) * f).sin() / f;
    let b = ((c * dy - s * dx) * f).sin() / f;
    0.45 + 0.4 * a.tanh() * b.tanh()
}

/// SSIM theo docs/08-qa/04 §3: Gauss 11×11 (σ 1,5) trên L*, dải động 1.
fn ssim(a: &LinearImage, b: &LinearImage) -> f64 {
    const C1: f64 = 0.01 * 0.01;
    const C2: f64 = 0.03 * 0.03;
    assert_eq!((a.w, a.h), (b.w, b.h));
    let lstar = |img: &LinearImage| -> Vec<f64> {
        img.data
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
    let (w, h) = (a.w as usize, a.h as usize);
    let (mut sum, mut count) = (0.0, 0.0);
    for y0 in 0..=h - 11 {
        for x0 in 0..=w - 11 {
            let mut m = [0.0; 5]; // E[p], E[q], E[p²], E[q²], E[pq]
            for i in 0..121 {
                let at = (y0 + i / 11) * w + x0 + i % 11;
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

/// So lưới 8×6 pixel cố định của `img` với các dòng `name,x,y,r,g,b` trong baseline.
fn check_baseline(name: &str, img: &LinearImage) {
    let mut rows = BASELINE
        .lines()
        .filter_map(|l| l.strip_prefix(name)?.strip_prefix(','));
    for j in 0..6 {
        for i in 0..8 {
            let (x, y) = ((2 * i + 1) * img.w / 16, (2 * j + 1) * img.h / 12);
            let got = img.data[(y * img.w + x) as usize];
            let row = rows.next().unwrap_or_default();
            let want: Vec<f32> = row.split(',').filter_map(|v| v.parse().ok()).collect();
            let ok = want.len() == 5
                && want[..2] == [x as f32, y as f32]
                && (0..3).all(|c| (got[c] - want[2 + c]).abs() <= BASELINE_TOL);
            assert!(
                ok,
                "{name} ({x}, {y}): {:?} khác baseline {row:?}",
                &got[..3]
            );
        }
    }
    assert_eq!(rows.next(), None, "{name}: thừa dòng baseline");
}

// TC-GOLD-GEO-001: điểm lưới ra đúng chỗ `source_to_view` chỉ, sai số < 0,3 px.
#[test]
fn tc_gold_geo_001_syn_grid_points_below_0_3_px() {
    let m = syn_grid_map((800, 600));
    let targets: Vec<[f64; 2]> = (1..6)
        .flat_map(|i| (1..5).map(move |j| (i, j)))
        .map(|(i, j)| [f64::from(i) * 93.3, f64::from(j) * 84.2])
        .collect();
    let dots: Vec<[f64; 2]> = targets
        .iter()
        .map(|&v| m.view_to_source(v).expect("in view"))
        .collect();
    let src = image(m.src_size, |x, y| {
        let v: f64 = dots
            .iter()
            .map(|d| (-((x - d[0]).powi(2) + (y - d[1]).powi(2)) / 8.0).exp())
            .sum();
        [v; 3]
    });
    for filter in [WarpFilter::Bilinear, WarpFilter::Lanczos3] {
        let got = warp_cpu(&m, &src, filter).image;
        for (d, v) in dots.iter().zip(&targets) {
            let back = m.source_to_view(*d).expect("in view");
            let (mut sum, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for y in (v[1] as u32 - 8)..=(v[1] as u32 + 8) {
                for x in (v[0] as u32 - 8)..=(v[0] as u32 + 8) {
                    let w = f64::from(got.data[(y * got.w + x) as usize][1]);
                    sum += w;
                    cx += w * (f64::from(x) + 0.5);
                    cy += w * (f64::from(y) + 0.5);
                }
            }
            let err = (cx / sum - back[0]).hypot(cy / sum - back[1]);
            assert!(err < 0.3, "{filter:?}: điểm {v:?} lệch {err} px");
        }
    }
}

// TC-GOLD-GEO-001: preview (L1, bilinear) vs export (L0, Lanczos-3) thu về cỡ preview (CHG-0043).
#[test]
fn tc_gold_geo_001_preview_matches_export() {
    let src = image((800, 600), |x, y| {
        let v = checker(x, y, 1.0);
        [v, 0.8 * v, 0.6 * v]
    });
    let export = warp_cpu(&syn_grid_map((800, 600)), &src, WarpFilter::Lanczos3).image;
    let small = downsample2x(&export);
    let l1 = downsample2x(&src);
    let mut m = syn_grid_map((400, 300));
    let preview = warp_cpu(&m, &l1, WarpFilter::Bilinear).image;

    let score = ssim(&preview, &small);
    assert!(score >= 0.98, "SSIM preview/export = {score}");
    // Đối chứng: crop preview lệch 2 px thì phải rớt ngưỡng.
    m.crop.x += 2.0 / 400.0;
    let wrong = ssim(&warp_cpu(&m, &l1, WarpFilter::Bilinear).image, &small);
    assert!(wrong < 0.98, "đối chứng SSIM = {wrong}");

    check_baseline("geo_export", &export);
    check_baseline("geo_preview", &preview);
}

/// Tổng |R − G| + |B − G| trong vùng giữa (bỏ viền kẹp biên).
fn fringe(img: &LinearImage) -> f64 {
    let mut sum = 0.0;
    for y in 8..img.h - 8 {
        for x in 8..img.w - 8 {
            let [r, g, b, _] = img.data[(y * img.w + x) as usize];
            sum += f64::from((r - g).abs() + (b - g).abs());
        }
    }
    sum
}

// TC-GOLD-OPT-001: SYN-CA ±0,0008 → ước lượng → N17 → viền giảm ≥ 70 %.
#[test]
fn tc_gold_opt_001_syn_ca_fringe_reduced_after_n17() {
    for (k_r, k_b) in [(1.0008, 0.9992), (0.9992, 1.0008)] {
        let src = image((900, 600), |x, y| [k_r, 1.0, k_b].map(|k| checker(x, y, k)));
        let tca = estimate_tca(&src, [1.0; 3]);
        let TcaModel::Linear { k_r: er, k_b: eb } = tca else {
            panic!("expected linear model");
        };
        assert!((er - k_r).abs() <= 1e-4 && (eb - k_b).abs() <= 1e-4);

        let mut m = identity((900, 600));
        m.lens = Some(lens(m.src_size, DistortionModel::None, tca));
        // Chỉ xét export: bilinear (preview) làm mờ kênh R/B nên còn ~38 % |R−G| trên cạnh ~1 px.
        let out = warp_cpu(&m, &src, WarpFilter::Lanczos3).image;
        let ratio = fringe(&out) / fringe(&src);
        assert!(ratio <= 0.3, "k_R {k_r}: còn {ratio} viền");
        if k_r > 1.0 {
            check_baseline("opt_export", &out);
        }
    }
}
