//! SPEC-P10 N17 CPU — warp tổng hợp, bilinear/Lanczos-3, kẹp biên + cờ (TC-UNIT-GEO-002).
#![allow(clippy::many_single_char_names)] // tọa độ ngắn có chủ đích
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // tọa độ pixel nhỏ, không âm

use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::nodes::geometry::{WarpFilter, warp_cpu};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;
use literaw_core::pyramid::cpu_ref::LinearImage;

const SRC: (u32, u32) = (600, 400);
const FILTERS: [WarpFilter; 2] = [WarpFilter::Bilinear, WarpFilter::Lanczos3];

fn lens(distortion: DistortionModel, tca: TcaModel) -> LensResolved {
    let (w, h) = (f64::from(SRC.0), f64::from(SRC.1));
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

fn identity() -> GeomMap {
    let Homography { h, h_inv } = Homography::IDENTITY;
    GeomMap {
        src_size: SRC,
        out_size: SRC,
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

/// Ảnh RGBA từ hàm của chỉ số pixel.
fn image(f: impl Fn(u32, u32) -> [f32; 4]) -> LinearImage {
    let (w, h) = SRC;
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| f(x, y))
        .collect();
    LinearImage { w, h, data }
}

fn px(img: &LinearImage, x: u32, y: u32) -> [f32; 4] {
    img.data[(y * img.w + x) as usize]
}

/// SYN-GRID: méo + phối cảnh + xoay + crop biết trước; vị trí điểm đúng tính bằng mô hình viết lại
/// độc lập trong test (plan §2.2), đo trọng tâm chấm Gauss ở ảnh ra.
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_syn_grid_error_below_0_3_px() {
    let (sw, sh) = (f64::from(SRC.0), f64::from(SRC.1));
    let dist = DistortionModel::Poly3 { k1: -0.04 };
    let l = lens(dist.clone(), TcaModel::None);
    let (r_n, sa) = (l.r_norm_px, l.s_auto);
    let p = Perspective {
        v: 15,
        h: -10,
        rotate: 0.0,
        scale: 100,
    };
    let Homography { h, h_inv } = perspective_homography(&p, SRC, None, true);
    let crop = CropRect {
        x: 0.15,
        y: 0.15,
        w: 0.7,
        h: 0.7,
        angle_deg: 7.0,
    };

    for (scale, filter) in [1.0, 0.5].into_iter().flat_map(|s| FILTERS.map(|f| (s, f))) {
        let out = ((sw * 0.7 * scale) as u32, (sh * 0.7 * scale) as u32);
        let mut m = identity();
        m.out_size = out;
        m.out_scale = scale;
        m.lens = Some(l.clone());
        (m.h, m.h_inv, m.crop) = (h, h_inv, crop);

        let truth = |v: [f64; 2]| {
            let (sin, cos) = 7f64.to_radians().sin_cos();
            let dx = (v[0] / f64::from(out.0) - 0.5) * 0.7 * sw;
            let dy = (v[1] / f64::from(out.1) - 0.5) * 0.7 * sh;
            let q = [
                0.5 * sw + cos * dx - sin * dy,
                0.5 * sh + sin * dx + cos * dy,
            ];
            let [x, y, w] = h_inv.map(|r| r[0] * q[0] + r[1] * q[1] + r[2]);
            let (cx, cy) = (x / w - sw / 2.0, y / w - sh / 2.0);
            let ru = cx.hypot(cy) / r_n;
            let k = dist.eval(ru * sa, 1.0) / ru;
            [sw / 2.0 + cx * k, sh / 2.0 + cy * k]
        };
        // Lưới lệch khỏi tâm pixel và không đối xứng qua tâm ảnh (ru > 0).
        let grid: Vec<[f64; 2]> = (1..5)
            .flat_map(|i| (1..4).map(move |j| (i, j)))
            .map(|(i, j)| {
                [
                    f64::from(out.0) * f64::from(i) / 5.0 + 0.3,
                    f64::from(out.1) * f64::from(j) / 4.0 + 0.2,
                ]
            })
            .collect();
        let dots: Vec<[f64; 2]> = grid.iter().map(|&v| truth(v)).collect();
        let src = image(|x, y| {
            let v: f64 = dots
                .iter()
                .map(|d| {
                    let r2 =
                        (f64::from(x) + 0.5 - d[0]).powi(2) + (f64::from(y) + 0.5 - d[1]).powi(2);
                    (-r2 / 8.0).exp()
                })
                .sum();
            [v as f32; 4]
        });

        let got = warp_cpu(&m, &src, filter).image;
        assert_eq!((got.w, got.h), out);
        for v in &grid {
            let (mut sum, mut cx, mut cy) = (0.0, 0.0, 0.0);
            let r = 8;
            for y in (v[1] as u32 - r)..=(v[1] as u32 + r) {
                for x in (v[0] as u32 - r)..=(v[0] as u32 + r) {
                    let w = f64::from(px(&got, x, y)[1]);
                    sum += w;
                    cx += w * (f64::from(x) + 0.5);
                    cy += w * (f64::from(y) + 0.5);
                }
            }
            let err = (cx / sum - v[0]).hypot(cy / sum - v[1]);
            assert!(err < 0.3, "{filter:?} ×{scale}: điểm {v:?} lệch {err} px");
        }
    }
}

// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_identity_is_exact_and_in_bounds() {
    let src = image(|x, y| [((x * 7 + y * 13) % 17) as f32 / 17.0, 0.5, 0.25, 1.0]);
    for f in FILTERS {
        let w = warp_cpu(&identity(), &src, f);
        assert!(!w.out_of_bounds);
        for (a, b) in w.image.data.iter().zip(&src.data) {
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6));
        }
    }
}

/// REQ-P10-14: ngoài nguồn ⇒ kẹp biên (không tô đen) + cờ.
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_outside_source_clamps_and_flags() {
    let mut m = identity();
    m.crop.angle_deg = 30.0;
    let src = image(|_, _| [0.5; 4]);
    for f in FILTERS {
        let w = warp_cpu(&m, &src, f);
        assert!(w.out_of_bounds);
        assert!(
            w.image
                .data
                .iter()
                .all(|p| p.iter().all(|c| (c - 0.5).abs() < 1e-6))
        );
    }
}

/// TCA: ba kênh lấy mẫu tại ba điểm (ảnh dốc theo x ⇒ giá trị ra = tọa độ nguồn).
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_tca_samples_each_channel_at_its_own_point() {
    let mut m = identity();
    m.lens = Some(lens(
        DistortionModel::None,
        TcaModel::Linear {
            k_r: 1.01,
            k_b: 0.99,
        },
    ));
    let src = image(|x, _| [x as f32; 4]);
    let got = warp_cpu(&m, &src, WarpFilter::Bilinear).image;
    let want = m.view_to_source_rgb([50.5, 80.5]).expect("valid");
    for (c, p) in want.iter().enumerate() {
        assert!((f64::from(px(&got, 50, 80)[c]) - (p[0] - 0.5)).abs() < 1e-3);
    }
    assert!((want[0][0] - want[2][0]).abs() > 1.0);
}

/// Hiến chương 4.1: thùy âm Lanczos được giữ, không kẹp.
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_lanczos_keeps_negative_lobes() {
    let mut m = identity();
    m.crop.x = 0.5 / f64::from(SRC.0); // dịch nửa pixel
    let src = image(|x, _| [if x < 300 { 0.0 } else { 1.0 }; 4]);
    let got = warp_cpu(&m, &src, WarpFilter::Lanczos3).image;
    assert!((0..SRC.0).any(|x| px(&got, x, 200)[0] < -0.01));
}

/// Thu nhỏ 4×: hỗ trợ Lanczos nới theo σ_max ⇒ sọc 1 px thành xám đều (không alias).
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_lanczos_downscale_antialiases() {
    let mut m = identity();
    m.out_size = (SRC.0 / 4, SRC.1 / 4);
    m.out_scale = 0.25;
    let src = image(|x, _| [(x % 2) as f32; 4]);
    let got = warp_cpu(&m, &src, WarpFilter::Lanczos3).image;
    for x in 10..got.w - 10 {
        assert!((px(&got, x, 50)[0] - 0.5).abs() < 0.02);
    }
}
