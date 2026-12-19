//! SPEC-P10 crop — `rotate_crop` giữ nội dung (TC-UNIT-GEO-001), `output_size` (TC-UNIT-GEO-002).
#![allow(clippy::many_single_char_names)] // ma trận/tọa độ ngắn có chủ đích
use literaw_core::geom::crop::{output_size, rotate_crop};
use literaw_core::geom::{CropRect, Orientation};

/// Điểm khung P (px, gốc tại tâm khung) mà điểm đầu ra `d` ∈ [-0,5; 0,5]² lấy mẫu (REQ-P10-11).
fn sample(c: &CropRect, (w, h): (f64, f64), d: [f64; 2]) -> [f64; 2] {
    let (s, co) = c.angle_deg.to_radians().sin_cos();
    let (ox, oy) = (d[0] * c.w * w, d[1] * c.h * h);
    [
        (c.x + c.w / 2.0 - 0.5) * w + co * ox - s * oy,
        (c.y + c.h / 2.0 - 0.5) * h + s * ox + co * oy,
    ]
}

fn apply(o: Orientation, p: [f64; 2]) -> [f64; 2] {
    let m = o.m.map(|r| r.map(f64::from));
    [
        m[0][0] * p[0] + m[0][1] * p[1],
        m[1][0] * p[0] + m[1][1] * p[1],
    ]
}

/// TC-UNIT-GEO-001: crop lệch tâm + θ, mọi cặp hướng D4 → nội dung không đổi (≤ 1 px).
#[test]
fn tc_unit_geo_001_rotate_crop_keeps_content() {
    let crop = CropRect {
        x: 0.1,
        y: 0.25,
        w: 0.4,
        h: 0.3,
        angle_deg: 7.0,
    };
    let frame = (6000.0, 4000.0);
    for from in (1..=8).map(Orientation::from_exif) {
        for to in (1..=8).map(Orientation::from_exif) {
            let g = to.compose(from.inverse());
            let new = rotate_crop(&crop, from, to);
            let new_frame = if g.swaps_axes() {
                (frame.1, frame.0)
            } else {
                frame
            };
            for d in [[-0.5, -0.5], [0.5, -0.5], [0.2, 0.4], [0.0, 0.0]] {
                let want = apply(g, sample(&crop, frame, d));
                let got = sample(&new, new_frame, apply(g, d));
                assert!(
                    (want[0] - got[0]).abs() <= 1.0 && (want[1] - got[1]).abs() <= 1.0,
                    "from={from:?} to={to:?} d={d:?}: {want:?} != {got:?}"
                );
            }
            assert!(new.x >= 0.0 && new.y >= 0.0);
            assert!(new.x + new.w <= 1.0 && new.y + new.h <= 1.0);
        }
    }
}

fn crop(w: f64, h: f64) -> CropRect {
    CropRect {
        x: 0.0,
        y: 0.0,
        w,
        h,
        angle_deg: 0.0,
    }
}

/// TC-UNIT-GEO-002: mọi tỉ lệ enum cho `W_out/H_out` đúng tuyệt đối a/b và là `k` lớn nhất.
#[test]
fn tc_unit_geo_002_exact_ratio_for_every_preset() {
    let presets = [
        (1u32, 1u32),
        (4, 5),
        (5, 4),
        (3, 2),
        (2, 3),
        (4, 3),
        (3, 4),
        (16, 9),
        (9, 16),
    ];
    for o in [(6000u32, 4000u32), (4001, 6003), (101, 67)] {
        for (a, b) in presets {
            for (w, h) in [(1.0, 1.0), (0.7311, 0.4177), (0.5, 0.9)] {
                let (ow, oh) = output_size(&crop(w, h), &format!("{a}:{b}"), o);
                assert_eq!(ow * b, oh * a, "{a}:{b} {o:?} {w}x{h}");
                let k = f64::from(ow / a);
                let max =
                    (w * f64::from(o.0) / f64::from(a)).min(h * f64::from(o.1) / f64::from(b));
                assert!(k <= max + 1e-3 && k + 1.0 > max, "k={k} max={max}");
            }
        }
    }
}

/// TC-UNIT-GEO-002: original rút gọn ƯCLN, nhánh a·b > 10⁴, free/custom làm tròn.
#[test]
fn tc_unit_geo_002_original_and_free() {
    assert_eq!(
        output_size(&crop(0.5, 0.5), "original", (6000, 4000)),
        (3000, 2000)
    );
    // `w` lưu f32 không được làm mất 1 bước `k`.
    let w = f64::from(0.6_f32);
    assert_eq!(
        output_size(&crop(w, w), "original", (6000, 4000)),
        (3600, 2400)
    );
    // 4001×6003 nguyên tố cùng nhau ⇒ round(w·W) × round(w·W·b/a).
    assert_eq!(
        output_size(&crop(0.5, 0.5), "original", (4001, 6003)),
        (2001, 3002)
    );
    for aspect in ["free", "custom"] {
        assert_eq!(
            output_size(&crop(0.3333, 0.5), aspect, (1000, 999)),
            (333, 500)
        );
    }
}
