//! Crop trên khung P: kích thước đầu ra (REQ-P10-12) và biến đổi theo D4 (REQ-P10-09).

use super::{CropRect, Orientation};

/// Bù sai số khi `w`/`h` đi qua `f32` (≈ 6e-4 px ở cạnh 10⁴ px).
const K_EPS: f64 = 1e-3;

/// REQ-P10-12. `aspect` là chuỗi enum `geometry.crop.aspect`; `o_size` là khung O (px).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // không âm, ≤ kích thước ảnh
pub fn output_size(crop: &CropRect, aspect: &str, o_size: (u32, u32)) -> (u32, u32) {
    let (pw, ph) = (crop.w * f64::from(o_size.0), crop.h * f64::from(o_size.1));
    let px = |v: f64| (v.round() as u32).max(1);
    let ratio = if aspect == "original" {
        let (mut g, mut r) = o_size;
        while r != 0 {
            (g, r) = (r, g % r);
        }
        let g = g.max(1);
        let (a, b) = (o_size.0 / g, o_size.1 / g);
        if u64::from(a) * u64::from(b) > 10_000 {
            return (px(pw), px(pw.round() * f64::from(b) / f64::from(a)));
        }
        Some((a, b))
    } else {
        aspect
            .split_once(':')
            .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
    };
    match ratio {
        Some((a, b)) if a > 0 && b > 0 => {
            let k = (pw / f64::from(a)).min(ph / f64::from(b));
            let k = ((k + K_EPS).floor() as u32).max(1);
            (a * k, b * k)
        }
        _ => (px(pw), px(ph)),
    }
}

/// REQ-P10-09: crop mới sao cho vùng đã crop giữ nội dung khi hướng đổi `from` → `to`.
#[must_use]
pub fn rotate_crop(crop: &CropRect, from: Orientation, to: Orientation) -> CropRect {
    let g = to.compose(from.inverse());
    let m = g.m.map(|r| r.map(f64::from));
    let (cx, cy) = (crop.x + crop.w / 2.0 - 0.5, crop.y + crop.h / 2.0 - 0.5);
    let (w, h) = if g.swaps_axes() {
        (crop.h, crop.w)
    } else {
        (crop.w, crop.h)
    };
    CropRect {
        x: (0.5 + m[0][0] * cx + m[0][1] * cy - w / 2.0).clamp(0.0, (1.0 - w).max(0.0)),
        y: (0.5 + m[1][0] * cx + m[1][1] * cy - h / 2.0).clamp(0.0, (1.0 - h).max(0.0)),
        w,
        h,
        // Lật (det −1) đảo chiều quay; quay thuần giao hoán với θ.
        angle_deg: crop.angle_deg * f64::from(g.det()),
    }
}
