//! Crop trên khung P: kích thước đầu ra (REQ-P10-12), biến đổi theo D4 (REQ-P10-09), fit trong
//! ảnh (REQ-P10-13) và đường kẻ straighten (REQ-P10-18).

use super::{CropRect, GeomConsts, GeomMap, Orientation};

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

/// REQ-P10-13: khung lớn nhất tỉ lệ `aspect_ratio` (rộng/cao, px khung P) ở góc `map.crop.angle_deg`
/// không lấy mẫu ngoài ảnh nguồn. Giữ tâm hiện tại nếu khung cỡ tối đa vừa ở đó, ngược lại dịch
/// tâm tới nơi khung lớn hơn. `aspect_ratio` phải hữu hạn và > 0.
#[must_use]
pub fn fit_crop(map: &GeomMap, aspect_ratio: f64) -> CropRect {
    let (w, h) = (f64::from(map.src_size.0), f64::from(map.src_size.1));
    let (wo, ho) = if map.orient.swaps_axes() {
        (h, w)
    } else {
        (w, h)
    };
    // Cỡ chuẩn hóa ở t = 1: khung trục thẳng lớn nhất nằm trong khung P.
    let bw = wo.min(ho * aspect_ratio);
    let full = [bw / wo, bw / aspect_ratio / ho];
    // `out_size` = 1×1 ⇒ tọa độ view của `probe` là (0..1)² trên khung crop.
    let mut probe = GeomMap {
        src_size: map.src_size,
        out_size: (1, 1),
        out_scale: map.out_scale,
        lens: map.lens.clone(),
        orient: map.orient,
        h: map.h,
        h_inv: map.h_inv,
        crop: map.crop,
    };
    let mut place = |c: [f64; 2], t: f64| {
        let [cw, ch] = full.map(|f| (f * t).clamp(0.001, 1.0));
        probe.crop = CropRect {
            x: (c[0] - cw / 2.0).clamp(0.0, 1.0 - cw),
            y: (c[1] - ch / 2.0).clamp(0.0, 1.0 - ch),
            w: cw,
            h: ch,
            angle_deg: map.crop.angle_deg,
        };
        (probe.crop, edges_inside(&probe))
    };
    // Hệ số co lớn nhất tại tâm `c` (nhị phân); 0 nếu cả khung tí hon cũng không hợp lệ.
    let mut shrink = |c: [f64; 2]| {
        if place(c, 1.0).1 {
            return 1.0;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..30 {
            let t = f64::midpoint(lo, hi);
            if place(c, t).1 {
                lo = t;
            } else {
                hi = t;
            }
        }
        lo
    };
    let mut center = [map.crop.x + map.crop.w / 2.0, map.crop.y + map.crop.h / 2.0];
    let mut best = shrink(center);
    if best <= 0.0 {
        center = [0.5, 0.5];
        best = shrink(center);
    }
    // 8 hướng: chỉ 4 hướng trục sẽ kẹt ở "sống" chéo khi θ ≠ 0.
    let mut step = 0.25;
    while best < 1.0 && step > 1e-4 {
        let mut moved = false;
        for (dx, dy) in [-1.0, 0.0, 1.0]
            .into_iter()
            .flat_map(|x| [-1.0, 0.0, 1.0].map(|y| (x, y)))
        {
            let c = [
                (center[0] + dx * step).clamp(0.0, 1.0),
                (center[1] + dy * step).clamp(0.0, 1.0),
            ];
            let t = shrink(c);
            if t > best + 1e-9 {
                (center, best, moved) = (c, t, true);
            }
        }
        if !moved {
            step /= 2.0;
        }
    }
    place(center, best).0
}

/// 4 cạnh của khung `probe` (view 1×1) đều lấy mẫu trong S và ngoài vùng gập của distortion.
// shortcut: dung sai 1e-6 px (chặt hơn 0,5 px của plan §2.9) để N17 không bật `out_of_bounds`.
fn edges_inside(probe: &GeomMap) -> bool {
    let (w, h) = (f64::from(probe.src_size.0), f64::from(probe.src_size.1));
    let n = GeomConsts::FIT_EDGE_SAMPLES;
    (0..=n).all(|k| {
        let a = f64::from(k) / f64::from(n);
        [[a, 0.0], [a, 1.0], [0.0, a], [1.0, a]]
            .into_iter()
            .all(|v| {
                probe.view_to_source_raw(v).is_some_and(|[_, s, _]| {
                    (-1e-6..=w + 1e-6).contains(&s[0])
                        && (-1e-6..=h + 1e-6).contains(&s[1])
                        // Vùng gập: nghịch S → V không trở lại cùng điểm.
                        && (probe.lens.is_none()
                            || probe
                                .source_to_view([s[0].clamp(0.0, w), s[1].clamp(0.0, h)])
                                .is_some_and(|b| (b[0] - v[0]).hypot(b[1] - v[1]) < 1e-3))
                })
            })
    })
}

/// REQ-P10-18: θ (độ, ∈ [−45, 45]) làm đường `p1`→`p2` kẻ trên view (đang xoay `current_deg`)
/// thẳng theo trục gần nhất; hai điểm trùng ⇒ giữ nguyên.
#[must_use]
pub fn straighten_from_line(p1: [f64; 2], p2: [f64; 2], current_deg: f64) -> f64 {
    let (dx, dy) = (p2[0] - p1[0], p2[1] - p1[1]);
    if dx.hypot(dy) <= 0.0 {
        return current_deg;
    }
    // Góc của đường trên khung P = góc trên view + θ; lấy phần dư quanh trục gần nhất.
    (dy.atan2(dx).to_degrees() + current_deg + 45.0).rem_euclid(90.0) - 45.0
}
