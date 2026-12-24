//! Cờ chất lượng của một khuôn mặt (SPEC-M03 REQ-M03-07, plan §2.4).
#![forbid(unsafe_code)]

use super::{AnalysisImage, LANDMARK_COUNT, Point3N, RectN, Roi};

/// IOD tối thiểu trên ảnh gốc, px (`min_face_iod_px`, REQ-M03-06).
pub(super) const MIN_IOD_PX: f32 = 12.0;
const PROFILE_YAW_DEG: f32 = 45.0;
const MAX_ROI_OUTSIDE: f32 = 0.1;
const MAX_POINTS_OUTSIDE: f32 = 0.2;
const LOW_LIGHT_Y: f32 = 0.05;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // các cờ độc lập của contract `face_types.rs`
pub struct FaceQuality {
    pub too_small: bool,
    /// |yaw| > 45°.
    pub profile: bool,
    /// ≥ 20% landmark nằm ngoài ảnh. shortcut: không thấy tay, tóc hay khẩu trang che mặt; nâng
    /// cấp khi có mask bộ phận của M04.
    pub occluded_partial: bool,
    /// Trung vị độ chói vùng mặt < 0,05 trước gain phơi sáng của A01.
    pub low_light: bool,
    /// > 10% ROI nằm ngoài ảnh.
    pub cut_by_frame: bool,
}

pub(super) fn assess(
    image: &AnalysisImage,
    bbox: &RectN,
    roi: &Roi,
    points: Option<&[Point3N; LANDMARK_COUNT]>,
    iod_px: f32,
    yaw_deg: f32,
) -> FaceQuality {
    FaceQuality {
        too_small: iod_px < MIN_IOD_PX,
        profile: yaw_deg.abs() > PROFILE_YAW_DEG,
        occluded_partial: points.is_some_and(|p| outside(p) >= MAX_POINTS_OUTSIDE),
        low_light: median_luma(image, bbox).is_some_and(|y| y / image.exposure_gain < LOW_LIGHT_Y),
        cut_by_frame: roi.outside(&image.space) > MAX_ROI_OUTSIDE,
    }
}

#[allow(clippy::cast_precision_loss)] // ≤ 478
fn outside(points: &[Point3N; LANDMARK_COUNT]) -> f32 {
    let inside = |v: f32| (0.0..=1.0).contains(&v);
    let count = points.iter().filter(|p| !inside(p.x) || !inside(p.y));
    count.count() as f32 / LANDMARK_COUNT as f32
}

/// Trung vị độ chói linear (đã nhân gain) trên lưới 64×64 điểm của hộp; `None` khi hộp nằm trọn
/// ngoài ảnh. Nén highlight của A01 chỉ chạm giá trị > 0,9 nên không ảnh hưởng ngưỡng.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // tọa độ đã kiểm trong [0, 1), cạnh ≤ 2048
fn median_luma(image: &AnalysisImage, bbox: &RectN) -> Option<f32> {
    const N: u16 = 64;
    let at = |start: f32, len: f32, i: u16, px: u32| {
        let v = start + len * (f32::from(i) + 0.5) / f32::from(N);
        (0.0..1.0)
            .contains(&v)
            .then(|| ((v * px as f32) as usize).min(px as usize - 1))
    };
    let mut luma: Vec<f32> = (0..N * N)
        .filter_map(|i| {
            let x = at(bbox.x, bbox.w, i % N, image.w)?;
            let y = at(bbox.y, bbox.h, i / N, image.h)?;
            let rgb = image.rgb8.get((y * image.w as usize + x) * 3..)?.get(..3)?;
            Some(0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2]))
        })
        .collect();
    let mid = luma.len() / 2;
    (!luma.is_empty()).then(|| *luma.select_nth_unstable_by(mid, f32::total_cmp).1)
}

/// EOTF sRGB.
fn linear(v: u8) -> f32 {
    let v = f32::from(v) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
