//! SPEC-P10 phối cảnh — H, H⁻¹ và kiểm hợp lệ (TC-UNIT-GEO-002).
#![allow(clippy::many_single_char_names)] // ma trận/tọa độ ngắn có chủ đích
use literaw_core::geom::frames::{Homography, map_point, perspective_homography};
use literaw_core::params::Perspective;

const SIZE: (u32, u32) = (6000, 4000);

fn persp(v: i16, h: i16, rotate: f32, scale: i16) -> Perspective {
    Perspective {
        v,
        h,
        rotate,
        scale,
    }
}

fn mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// Ảnh lỗ kim độc lập của mặt đứng: máy ảnh ngẩng khiến các đường dọc hội tụ;
/// `v = 50` (α = 15°) phải đưa chúng về song song.
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_converging_verticals_become_parallel() {
    for (focal35, f35) in [(Some(50.0), 50.0), (None, 28.0)] {
        let f = f35 / 43.27 * 6000.0_f64.hypot(4000.0);
        let (s, c) = (-15.0_f64).to_radians().sin_cos();
        let shoot = |x: f64, y: f64| {
            let (yc, zc) = (c * y - s * 10.0, s * y + c * 10.0);
            [3000.0 + f * x / zc, 2000.0 + f * yc / zc]
        };
        let h = perspective_homography(&persp(50, 0, 0.0, 100), SIZE, focal35, true);
        for x in [-2.0, 2.0] {
            let (top, bottom) = (shoot(x, -1.5), shoot(x, 1.5));
            assert!(
                (top[0] - bottom[0]).abs() > 50.0,
                "phải hội tụ trước khi sửa"
            );
            let t = map_point(&h.h, top).unwrap();
            let b = map_point(&h.h, bottom).unwrap();
            assert!((t[0] - b[0]).abs() < 1e-6, "{t:?} {b:?}");
        }
    }
}

// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_h_times_h_inv_is_identity() {
    for v in [-100, -37, 0, 100] {
        for hz in [-100, 0, 63, 100] {
            for (rot, scale) in [(-10.0, 50), (0.0, 100), (7.3, 150)] {
                for f35 in [Some(14.0), None, Some(200.0)] {
                    let m = perspective_homography(&persp(v, hz, rot, scale), SIZE, f35, true);
                    for p in [mul(&m.h, &m.h_inv), mul(&m.h_inv, &m.h)] {
                        for (i, row) in p.iter().enumerate() {
                            for (j, x) in row.iter().enumerate() {
                                let want = f64::from(u8::from(i == j));
                                assert!((x - want).abs() <= 1e-9, "{v} {hz} {rot} {f35:?}: {p:?}");
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Tâm ảnh giữ w = 1; góc vượt chân trời (ống siêu rộng, v = h = 100) bị loại (REQ-P10-10).
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_points_past_horizon_are_invalid() {
    let m = perspective_homography(&persp(100, 100, 0.0, 100), SIZE, Some(14.0), true);
    let past: Vec<_> = [[0.0, 0.0], [6000.0, 0.0], [0.0, 4000.0], [6000.0, 4000.0]]
        .into_iter()
        .filter(|&p| map_point(&m.h, p).is_none())
        .collect();
    assert!(!past.is_empty() && past.len() < 4, "{past:?}");
    let c = map_point(&m.h, [3000.0, 2000.0]).unwrap();
    let back = map_point(&m.h_inv, c).unwrap();
    assert!((back[0] - 3000.0).abs() < 1e-6 && (back[1] - 2000.0).abs() < 1e-6);
}

/// Cờ `geom.perspective` tắt ⇒ đồng nhất; `focal_35mm` rác ⇒ như thiếu.
// TC-UNIT-GEO-002
#[test]
fn tc_unit_geo_002_flag_off_and_bad_focal() {
    let p = persp(80, -40, 3.0, 120);
    let off = perspective_homography(&p, SIZE, Some(50.0), false);
    assert_eq!(off, Homography::IDENTITY);
    let missing = perspective_homography(&p, SIZE, None, true);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(perspective_homography(&p, SIZE, Some(bad), true), missing);
    }
}
