//! Raster polygon SDF (anti-alias, giãn/feather theo IOD) và plane cục bộ theo mặt
//! (SPEC-M04 REQ-M04-03, REQ-M04-07, plan §2.4).
#![forbid(unsafe_code)]

use std::{collections::BTreeMap, sync::Arc};

use crate::face::{
    Affine2, AnalysisSpace, LANDMARK_COUNT, Point3N, PointN,
    regions::{
        BROW_LEFT, BROW_RIGHT, EYE_LEFT, EYE_RIGHT, FACE_OVAL, IRIS_LEFT_CENTER, IRIS_LEFT_RING,
        IRIS_RIGHT_CENTER, IRIS_RIGHT_RING, LIP_LOWER, LIP_UPPER, LIPS_INNER, LIPS_OUTER,
        NOSTRIL_LEFT, NOSTRIL_RIGHT, UNDER_EYE_LID_LEFT, UNDER_EYE_LID_RIGHT, under_eye,
    },
};

use super::{MaskClass, MaskPlane, MaskSource, PolygonRasterizer, PolygonStyle};

/// Trần độ phân giải plane cục bộ: `IOD_local = min(IOD_full, 256)` px (plan §2.4).
pub const MAX_IOD_LOCAL_PX: f32 = 256.0;
/// Độ giãn hộp bao `face_oval` ở mỗi biên (15%, plan §2.4).
const FACE_OVAL_PAD_RATIO: f32 = 0.15;

// Tham số giãn/feather theo IOD từ plan §2.4.
const STYLE_EYE: PolygonStyle = PolygonStyle {
    dilate_iod: 0.015,
    feather_iod: 0.010,
};
const IRIS_FEATHER_IOD: f32 = 0.006;
const STYLE_BROW: PolygonStyle = PolygonStyle {
    dilate_iod: 0.020,
    feather_iod: 0.015,
};
const STYLE_LIP: PolygonStyle = PolygonStyle {
    dilate_iod: 0.008,
    feather_iod: 0.008,
};
const STYLE_MOUTH_INNER: PolygonStyle = PolygonStyle {
    dilate_iod: 0.0,
    feather_iod: 0.005,
};
const STYLE_NOSTRIL: PolygonStyle = PolygonStyle {
    dilate_iod: 0.010,
    feather_iod: 0.008,
};
const STYLE_UNDER_EYE: PolygonStyle = PolygonStyle {
    dilate_iod: 0.0,
    feather_iod: 0.050,
};
const STYLE_PROTECT_EYE: PolygonStyle = PolygonStyle {
    dilate_iod: 0.030,
    feather_iod: 0.015,
};
const STYLE_PROTECT_BROW: PolygonStyle = PolygonStyle {
    dilate_iod: 0.030,
    feather_iod: 0.015,
};
const STYLE_PROTECT_LIPS: PolygonStyle = PolygonStyle {
    dilate_iod: 0.020,
    feather_iod: 0.015,
};

#[inline]
fn cross_2d(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Smoothstep bậc 3 từ `edge0` (→ 0) sang `edge1` (→ 1). Hỗ trợ cả `edge0 > edge1`.
#[inline]
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() <= f32::EPSILON {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Khoảng cách có dấu (SDF) từ điểm `p` tới polygon kín `poly` (âm = bên trong, dương = bên ngoài).
/// Dùng số vòng quấn (winding number) nên bất biến theo chiều CW/CCW và đúng với polygon không lồi.
#[must_use]
pub fn signed_distance_polygon(poly: &[[f32; 2]], p: [f32; 2]) -> f32 {
    let n = poly.len();
    if n < 3 {
        return f32::INFINITY;
    }
    let mut min_d2 = f32::INFINITY;
    let mut winding: i32 = 0;

    let mut a = poly[n - 1];
    for &b in poly {
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let apx = p[0] - a[0];
        let apy = p[1] - a[1];
        let len2 = abx * abx + aby * aby;
        let t = if len2 > 0.0 {
            ((apx * abx + apy * aby) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = apx - abx * t;
        let dy = apy - aby * t;
        let d2 = dx * dx + dy * dy;
        if d2 < min_d2 {
            min_d2 = d2;
        }

        if a[1] <= p[1] {
            if b[1] > p[1] && cross_2d(a, b, p) > 0.0 {
                winding += 1;
            }
        } else if b[1] <= p[1] && cross_2d(a, b, p) < 0.0 {
            winding -= 1;
        }
        a = b;
    }

    let d = min_d2.sqrt();
    if winding != 0 { -d } else { d }
}

#[inline]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // giá trị đã clamp [0, 255]
fn alpha_to_u8(alpha: f32) -> u8 {
    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // kích thước plane cục bộ ≤ vài nghìn px
fn clamp_bounds(min_v: f32, max_v: f32, limit: u32) -> (u32, u32) {
    let lo = min_v.floor().max(0.0) as u32;
    let hi = (max_v.ceil().max(0.0) as u32).min(limit);
    (lo.min(limit), hi)
}

/// Bộ raster polygon anti-alias dựa trên SDF + `smoothstep` (plan §2.4).
#[derive(Debug, Clone, Copy, Default)]
pub struct SdfPolygonRasterizer;

impl PolygonRasterizer for SdfPolygonRasterizer {
    #[allow(clippy::cast_precision_loss)] // tọa độ pixel plane cục bộ < 2^24
    fn raster(
        &self,
        poly: &[[f32; 2]],
        style: &PolygonStyle,
        iod_local_px: f32,
        w: u32,
        h: u32,
    ) -> Vec<u8> {
        let len = (w as usize).saturating_mul(h as usize);
        let mut out = vec![0u8; len];
        if w == 0 || h == 0 || poly.len() < 3 || !iod_local_px.is_finite() || iod_local_px < 0.0 {
            return out;
        }

        let dilate = style.dilate_iod * iod_local_px;
        // Bảo đảm dải chuyển tiếp AA tối thiểu 1 px (0,5 px mỗi phía) ngay cả khi feather = 0.
        let feather = (style.feather_iod * iod_local_px).max(0.5);
        let edge0 = dilate + feather;
        let edge1 = dilate - feather;

        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for &[x, y] in poly {
            if !x.is_finite() || !y.is_finite() {
                return out;
            }
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }

        let margin = edge0.max(0.0) + 1.0;
        let (x0, x1) = clamp_bounds(min_x - margin, max_x + margin, w);
        let (y0, y1) = clamp_bounds(min_y - margin, max_y + margin, h);

        let stride = w as usize;
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = (y as usize) * stride;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let sd = signed_distance_polygon(poly, [px, py]);
                let alpha = smoothstep(edge0, edge1, sd);
                out[row + x as usize] = alpha_to_u8(alpha);
            }
        }
        out
    }

    #[allow(clippy::cast_precision_loss)] // tọa độ pixel plane cục bộ < 2^24
    fn circle(&self, c: [f32; 2], r: f32, feather: f32, w: u32, h: u32) -> Vec<u8> {
        let len = (w as usize).saturating_mul(h as usize);
        let mut out = vec![0u8; len];
        if w == 0 || h == 0 || !c[0].is_finite() || !c[1].is_finite() || !r.is_finite() || r <= 0.0
        {
            return out;
        }

        let f_eff = if feather.is_finite() {
            feather.max(0.5)
        } else {
            0.5
        };
        let margin = r + f_eff + 1.0;
        let (x0, x1) = clamp_bounds(c[0] - margin, c[0] + margin, w);
        let (y0, y1) = clamp_bounds(c[1] - margin, c[1] + margin, h);

        let stride = w as usize;
        for y in y0..y1 {
            let dy = (y as f32 + 0.5) - c[1];
            let row = (y as usize) * stride;
            for x in x0..x1 {
                let dx = (x as f32 + 0.5) - c[0];
                let sd = dx.hypot(dy) - r;
                let alpha = smoothstep(f_eff, -f_eff, sd);
                out[row + x as usize] = alpha_to_u8(alpha);
            }
        }
        out
    }
}

/// Lưới cục bộ theo khuôn mặt: bao `face_oval` giãn 15%, cắt theo khung ảnh, `IOD_local ≤ 256` px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalFacePlane {
    pub w: u32,
    pub h: u32,
    pub iod_local_px: f32,
    /// Tỉ lệ thu nhỏ `px_local / px_full` (`∈ (0, 1]`).
    pub scale: f32,
    /// Ánh xạ tọa độ pixel liên tục cục bộ → analysis space chuẩn hóa `[0, 1]²`.
    pub to_analysis: Affine2,
    origin_x_px: f32,
    origin_y_px: f32,
    full_w: f32,
    full_h: f32,
}

impl LocalFacePlane {
    /// Dựng lưới cục bộ từ 478 landmark chuẩn hóa trong khung O (`space`).
    /// Trả `None` nếu `space` rỗng, IOD không hợp lệ, hoặc mặt hoàn toàn ngoài khung ảnh.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn from_landmarks(
        landmarks: &[Point3N; LANDMARK_COUNT],
        space: &AnalysisSpace,
    ) -> Option<Self> {
        if space.width_px_full == 0 || space.height_px_full == 0 {
            return None;
        }
        let full_w = space.width_px_full as f32;
        let full_h = space.height_px_full as f32;

        let to_full = |i: u16| -> [f32; 2] {
            let p = landmarks[usize::from(i)];
            [p.x * full_w, p.y * full_h]
        };

        let iris_l = to_full(IRIS_LEFT_CENTER);
        let iris_r = to_full(IRIS_RIGHT_CENTER);
        let iod_full = (iris_l[0] - iris_r[0]).hypot(iris_l[1] - iris_r[1]);
        if !iod_full.is_finite() || iod_full <= 0.0 {
            return None;
        }

        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for &idx in FACE_OVAL {
            let [x, y] = to_full(idx);
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }

        let pad_x = (max_x - min_x) * FACE_OVAL_PAD_RATIO;
        let pad_y = (max_y - min_y) * FACE_OVAL_PAD_RATIO;
        let x0 = (min_x - pad_x).clamp(0.0, full_w);
        let x1 = (max_x + pad_x).clamp(0.0, full_w);
        let y0 = (min_y - pad_y).clamp(0.0, full_h);
        let y1 = (max_y + pad_y).clamp(0.0, full_h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }

        let scale = if iod_full > MAX_IOD_LOCAL_PX {
            MAX_IOD_LOCAL_PX / iod_full
        } else {
            1.0
        };
        let iod_local_px = iod_full * scale;
        let w = ((x1 - x0) * scale).ceil().max(1.0) as u32;
        let h = ((y1 - y0) * scale).ceil().max(1.0) as u32;

        let to_analysis = Affine2 {
            m: [
                [1.0 / (scale * full_w), 0.0, x0 / full_w],
                [0.0, 1.0 / (scale * full_h), y0 / full_h],
            ],
        };

        Some(Self {
            w,
            h,
            iod_local_px,
            scale,
            to_analysis,
            origin_x_px: x0,
            origin_y_px: y0,
            full_w,
            full_h,
        })
    }

    /// Đổi một điểm chuẩn hóa `[0, 1]²` trong analysis space sang tọa độ pixel cục bộ.
    #[must_use]
    pub fn analysis_to_local(&self, p: PointN) -> [f32; 2] {
        [
            (p.x * self.full_w - self.origin_x_px) * self.scale,
            (p.y * self.full_h - self.origin_y_px) * self.scale,
        ]
    }
}

fn gather_poly(local_pts: &[[f32; 2]], indices: &[u16]) -> Vec<[f32; 2]> {
    indices.iter().map(|&i| local_pts[usize::from(i)]).collect()
}

#[allow(clippy::cast_precision_loss)] // ring có 4 điểm
fn iris_circle(local_pts: &[[f32; 2]], center_idx: u16, ring: &[u16]) -> ([f32; 2], f32) {
    let c = local_pts[usize::from(center_idx)];
    if ring.is_empty() {
        return (c, 0.0);
    }
    let sum: f32 = ring
        .iter()
        .map(|&i| {
            let p = local_pts[usize::from(i)];
            (p[0] - c[0]).hypot(p[1] - c[1])
        })
        .sum();
    (c, sum / ring.len() as f32)
}

fn max_into(dst: &mut [u8], src: &[u8]) {
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = (*d).max(s);
    }
}

fn intersect_masks(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b.iter()).map(|(&x, &y)| x.min(y)).collect()
}

/// Raster toàn bộ các lớp bộ phận khuôn mặt trên plane cục bộ của một mặt (plan §2.4):
/// `eye_l/r`, `iris_l/r` (∩ `eye_*`), `brow_l/r`, `lip_upper`, `lip_lower`, `mouth_inner`,
/// `under_eye_l/r`, `nostrils`, và `protect`.
/// Trả `None` nếu không dựng được [`LocalFacePlane`] hợp lệ.
#[must_use]
pub fn raster_face_parts(
    landmarks: &[Point3N; LANDMARK_COUNT],
    space: &AnalysisSpace,
    confidence: f32,
) -> Option<BTreeMap<MaskClass, MaskPlane>> {
    let grid = LocalFacePlane::from_landmarks(landmarks, space)?;
    let rast = SdfPolygonRasterizer;
    let iod = grid.iod_local_px;
    let (w, h) = (grid.w, grid.h);

    let local_pts: Vec<[f32; 2]> = landmarks
        .iter()
        .map(|p| grid.analysis_to_local(p.xy()))
        .collect();

    let left_eye_poly = gather_poly(&local_pts, EYE_LEFT);
    let right_eye_poly = gather_poly(&local_pts, EYE_RIGHT);
    let left_brow_poly = gather_poly(&local_pts, BROW_LEFT);
    let right_brow_poly = gather_poly(&local_pts, BROW_RIGHT);
    let lip_upper_poly = gather_poly(&local_pts, LIP_UPPER);
    let lip_lower_poly = gather_poly(&local_pts, LIP_LOWER);
    let lips_outer_poly = gather_poly(&local_pts, LIPS_OUTER);
    let mouth_inner_poly = gather_poly(&local_pts, LIPS_INNER);
    let left_nostril_poly = gather_poly(&local_pts, NOSTRIL_LEFT);
    let right_nostril_poly = gather_poly(&local_pts, NOSTRIL_RIGHT);
    let left_under_eye_poly = under_eye(&local_pts, UNDER_EYE_LID_LEFT);
    let right_under_eye_poly = under_eye(&local_pts, UNDER_EYE_LID_RIGHT);

    let left_eye = rast.raster(&left_eye_poly, &STYLE_EYE, iod, w, h);
    let right_eye = rast.raster(&right_eye_poly, &STYLE_EYE, iod, w, h);

    let (left_iris_center, left_iris_radius) =
        iris_circle(&local_pts, IRIS_LEFT_CENTER, IRIS_LEFT_RING);
    let (right_iris_center, right_iris_radius) =
        iris_circle(&local_pts, IRIS_RIGHT_CENTER, IRIS_RIGHT_RING);
    let iris_feather = IRIS_FEATHER_IOD * iod;
    let left_iris = intersect_masks(
        &rast.circle(left_iris_center, left_iris_radius, iris_feather, w, h),
        &left_eye,
    );
    let right_iris = intersect_masks(
        &rast.circle(right_iris_center, right_iris_radius, iris_feather, w, h),
        &right_eye,
    );

    let left_brow = rast.raster(&left_brow_poly, &STYLE_BROW, iod, w, h);
    let right_brow = rast.raster(&right_brow_poly, &STYLE_BROW, iod, w, h);
    let lip_upper = rast.raster(&lip_upper_poly, &STYLE_LIP, iod, w, h);
    let lip_lower = rast.raster(&lip_lower_poly, &STYLE_LIP, iod, w, h);
    let mouth_inner = rast.raster(&mouth_inner_poly, &STYLE_MOUTH_INNER, iod, w, h);
    let left_under_eye = rast.raster(&left_under_eye_poly, &STYLE_UNDER_EYE, iod, w, h);
    let right_under_eye = rast.raster(&right_under_eye_poly, &STYLE_UNDER_EYE, iod, w, h);

    let mut nostrils = rast.raster(&left_nostril_poly, &STYLE_NOSTRIL, iod, w, h);
    max_into(
        &mut nostrils,
        &rast.raster(&right_nostril_poly, &STYLE_NOSTRIL, iod, w, h),
    );

    // Protect: max(eye⊕, brow⊕, lips_outer⊕, mouth_inner, nostrils) (plan §2.4–§2.5).
    let mut protect = rast.raster(&left_eye_poly, &STYLE_PROTECT_EYE, iod, w, h);
    max_into(
        &mut protect,
        &rast.raster(&right_eye_poly, &STYLE_PROTECT_EYE, iod, w, h),
    );
    max_into(
        &mut protect,
        &rast.raster(&left_brow_poly, &STYLE_PROTECT_BROW, iod, w, h),
    );
    max_into(
        &mut protect,
        &rast.raster(&right_brow_poly, &STYLE_PROTECT_BROW, iod, w, h),
    );
    max_into(
        &mut protect,
        &rast.raster(&lips_outer_poly, &STYLE_PROTECT_LIPS, iod, w, h),
    );
    max_into(&mut protect, &mouth_inner);
    max_into(&mut protect, &nostrils);

    let make = |data: Vec<u8>| {
        MaskPlane::new(
            w,
            h,
            grid.to_analysis,
            Arc::from(data),
            confidence,
            MaskSource::Polygon,
        )
    };

    let mut planes = BTreeMap::new();
    planes.insert(MaskClass::EyeL, make(left_eye));
    planes.insert(MaskClass::EyeR, make(right_eye));
    planes.insert(MaskClass::IrisL, make(left_iris));
    planes.insert(MaskClass::IrisR, make(right_iris));
    planes.insert(MaskClass::BrowL, make(left_brow));
    planes.insert(MaskClass::BrowR, make(right_brow));
    planes.insert(MaskClass::LipUpper, make(lip_upper));
    planes.insert(MaskClass::LipLower, make(lip_lower));
    planes.insert(MaskClass::MouthInner, make(mouth_inner));
    planes.insert(MaskClass::UnderEyeL, make(left_under_eye));
    planes.insert(MaskClass::UnderEyeR, make(right_under_eye));
    planes.insert(MaskClass::Nostrils, make(nostrils));
    planes.insert(MaskClass::Protect, make(protect));
    Some(planes)
}
