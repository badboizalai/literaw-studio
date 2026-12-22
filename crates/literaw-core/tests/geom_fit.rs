//! SPEC-P10 `fit_crop` (TC-UNIT-GEO-003, AC-P10-08) và đường kẻ straighten (TC-UNIT-GEO-005).
#![allow(clippy::many_single_char_names)] // tọa độ ngắn có chủ đích

use literaw_core::geom::crop::{fit_crop, output_size, straighten_from_line};
use literaw_core::geom::frames::{Homography, perspective_homography};
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::optics::interp::s_auto;
use literaw_core::optics::models::radius_norm;
use literaw_core::optics::{DistortionModel, LensResolved, TcaModel};
use literaw_core::params::Perspective;

const SRC: (u32, u32) = (600, 400);
const FULL: CropRect = CropRect {
    x: 0.0,
    y: 0.0,
    w: 1.0,
    h: 1.0,
    angle_deg: 0.0,
};

/// poly3 `k1 > 0` ⇒ hiệu chỉnh pincushion.
fn pincushion() -> LensResolved {
    let distortion = DistortionModel::Poly3 { k1: 0.05 };
    let (w, h) = (f64::from(SRC.0), f64::from(SRC.1));
    let (r_n, r_vig) = radius_norm(w, h, 1.5, 1.5, 1.5);
    LensResolved {
        s_auto: s_auto(&distortion, 1.0, w, h, r_n),
        distortion,
        tca: TcaModel::None,
        vignette: None,
        r_norm_px: r_n,
        r_norm_vig_px: r_vig,
        s_dist: 1.0,
        v_vig: 0.0,
    }
}

fn o_size(exif: u8) -> (u32, u32) {
    if Orientation::from_exif(exif).swaps_axes() {
        (SRC.1, SRC.0)
    } else {
        SRC
    }
}

fn map(lens: Option<LensResolved>, exif: u8, v: i16, crop: CropRect) -> GeomMap {
    let o = o_size(exif);
    let p = Perspective {
        v,
        h: 0,
        rotate: 0.0,
        scale: 100,
    };
    let Homography { h, h_inv } = perspective_homography(&p, o, None, true);
    GeomMap {
        src_size: SRC,
        out_size: output_size(&crop, "free", o),
        out_scale: 1.0,
        lens,
        orient: Orientation::from_exif(exif),
        h,
        h_inv,
        crop,
    }
}

/// Tìm dày: lưới tâm + nhị phân kích thước, biên 256 điểm/cạnh. Trả diện tích lớn nhất (px²).
fn dense_best_area(exif: u8, v: i16, angle_deg: f64, ratio: f64) -> f64 {
    let (wo, ho) = o_size(exif);
    let (wo, ho) = (f64::from(wo), f64::from(ho));
    let bw = wo.min(ho * ratio);
    let mut probe = map(Some(pincushion()), exif, v, FULL);
    probe.out_size = (1, 1);
    let mut best = 0.0_f64;
    for (i, j) in (0..=60).flat_map(|i| (0..=60).map(move |j| (i, j))) {
        let (cx, cy) = (f64::from(i) / 60.0, f64::from(j) / 60.0);
        // Cắt tỉa: tâm không chứa nổi khung tốt nhất hiện có thì bỏ qua.
        let (mut lo, mut hi) = (best, 1.0_f64);
        for step in 0..13 {
            let t = if step == 0 { lo } else { f64::midpoint(lo, hi) };
            let (w, h) = (t * bw / wo, t * bw / ratio / ho);
            probe.crop = CropRect {
                x: cx - w / 2.0,
                y: cy - h / 2.0,
                w,
                h,
                angle_deg,
            };
            let inside = probe.crop.x >= 0.0
                && probe.crop.y >= 0.0
                && probe.crop.x + w <= 1.0
                && probe.crop.y + h <= 1.0
                && (0..=256).all(|k| {
                    let a = f64::from(k) / 256.0;
                    [[a, 0.0], [a, 1.0], [0.0, a], [1.0, a]]
                        .into_iter()
                        .all(|p| probe.view_to_source(p).is_some())
                });
            if inside {
                lo = t;
            } else if step == 0 {
                break;
            } else {
                hi = t;
            }
        }
        best = lo;
    }
    (best * bw).powi(2) / ratio
}

/// TC-UNIT-GEO-003: θ ±5/30/45° + phối cảnh v = ±60 + pincushion ⇒ 0 pixel kẹp biên, ≥ 99 % tối ưu.
#[test]
fn tc_unit_geo_003_fit_crop_has_no_clamped_pixel_and_is_near_optimal() {
    for angle_deg in [-45.0, -30.0, -5.0, 5.0, 30.0, 45.0] {
        for (v, exif, ratio) in [(60, 1, 1.5), (-60, 6, 1.0)] {
            // Tâm hiện tại lệch: fit phải tự dịch tâm.
            let start = CropRect {
                x: 0.55,
                y: 0.6,
                w: 0.3,
                h: 0.3,
                angle_deg,
            };
            let crop = fit_crop(&map(Some(pincushion()), exif, v, start), ratio);
            let case = format!("θ={angle_deg} v={v} ρ={ratio}: {crop:?}");
            assert!((crop.angle_deg - angle_deg).abs() < 1e-12, "{case}");
            assert!(crop.x >= 0.0 && crop.y >= 0.0, "{case}");
            assert!(crop.x + crop.w <= 1.0 + 1e-12, "{case}");
            assert!(crop.y + crop.h <= 1.0 + 1e-12, "{case}");

            let (wo, ho) = o_size(exif);
            let (wo, ho) = (f64::from(wo), f64::from(ho));
            let got_ratio = crop.w * wo / (crop.h * ho);
            assert!((got_ratio - ratio).abs() < 1e-9, "{case}");
            let out = map(Some(pincushion()), exif, v, crop);
            for y in 0..out.out_size.1 {
                for x in 0..out.out_size.0 {
                    let p = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                    assert!(out.view_to_source(p).is_some(), "{case} pixel {p:?}");
                }
            }
            let area = crop.w * wo * crop.h * ho;
            let best = dense_best_area(exif, v, angle_deg, ratio);
            assert!(area >= 0.99 * best, "{case}: {area} < 0,99 × {best}");
        }
    }
}

/// TC-UNIT-GEO-003: không biến dạng ⇒ toàn khung; tỉ lệ khác ⇒ khung lớn nhất, giữ tâm nếu vừa.
#[test]
fn tc_unit_geo_003_fit_crop_identity_keeps_full_frame() {
    let c = fit_crop(&map(None, 1, 0, FULL), 1.5);
    assert!(
        (c.w - 1.0).abs() < 1e-9 && (c.h - 1.0).abs() < 1e-9,
        "{c:?}"
    );
    let c = fit_crop(&map(None, 1, 0, FULL), 1.0);
    assert!((c.x - 1.0 / 6.0).abs() < 1e-9, "{c:?}");
    assert!(
        (c.w - 2.0 / 3.0).abs() < 1e-9 && (c.h - 1.0).abs() < 1e-9,
        "{c:?}"
    );
}

/// TC-UNIT-GEO-005: đường tổng hợp nghiêng 0,05°…44,9° (ngang/dọc, hai chiều kéo, θ hiện tại ≠ 0).
#[test]
fn tc_unit_geo_005_straighten_line_within_0_1_deg() {
    for tilt in [0.05_f64, 0.5, 3.0, 12.0, 30.0, 44.9] {
        for tilt in [tilt, -tilt] {
            for axis in [0.0_f64, 90.0, 180.0, 270.0] {
                for current in [0.0, -20.0, 45.0] {
                    // Đường nghiêng `tilt` trong ảnh nguồn, nhìn trên view đang xoay `current`.
                    let crop = CropRect {
                        x: 0.2,
                        y: 0.2,
                        w: 0.6,
                        h: 0.6,
                        angle_deg: current,
                    };
                    let m = map(None, 1, 0, crop);
                    let (s, c) = (axis + tilt).to_radians().sin_cos();
                    let p1 = m.source_to_view([300.0, 200.0]).expect("p1");
                    let p2 = m
                        .source_to_view([300.0 + 100.0 * c, 200.0 + 100.0 * s])
                        .expect("p2");
                    let got = straighten_from_line(p1, p2, current);
                    assert!(
                        (got - tilt).abs() <= 0.1,
                        "tilt={tilt} axis={axis} current={current}: {got}"
                    );
                }
            }
        }
    }
}

/// TC-UNIT-GEO-005: hai điểm trùng ⇒ giữ θ.
#[test]
fn tc_unit_geo_005_degenerate_line_keeps_angle() {
    let got = straighten_from_line([3.0, 4.0], [3.0, 4.0], 7.5);
    assert!((got - 7.5).abs() < 1e-12);
}
