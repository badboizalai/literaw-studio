//! ROI vuông xoay theo đường hai mắt cho model landmark (SPEC-M03 REQ-M03-04, plan §2.4).
//! Hằng số và chiều xoay theo MediaPipe `face_landmarks_detector_graph.cc` (Apache-2.0).
#![forbid(unsafe_code)]

use std::f32::consts::{PI, TAU};

use super::{
    Affine2, AnalysisSpace, Detection, LANDMARK_COUNT, Point3N, PointN, RectN,
    regions::{EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT},
};

/// Cạnh ROI so với cạnh dài của hộp mặt.
const SCALE: f32 = 1.5;
/// ROI lần 2 lệch quá mức này thì chạy lại landmark: tâm (theo cạnh ROI) hoặc góc.
const MAX_SHIFT: f32 = 0.1;
const MAX_TURN: f32 = 5.0 * PI / 180.0;

/// Hình vuông xoay, px khung O gốc. Cố ý không có `Debug`: vị trí mặt không được lọt vào log
/// (REQ-M03-11).
#[derive(Clone, Copy, PartialEq)]
pub struct Roi {
    pub center: [f32; 2],
    pub side: f32,
    /// Góc của đường mắt phải → mắt trái (theo chủ thể) trên ảnh, rad; dương = thuận chiều kim
    /// đồng hồ. Crop xoay theo góc này nên đường mắt trong crop nằm ngang.
    pub angle: f32,
}

#[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^24
pub(super) fn to_px(p: PointN, space: &AnalysisSpace) -> [f32; 2] {
    [
        p.x * space.width_px_full as f32,
        p.y * space.height_px_full as f32,
    ]
}

impl Roi {
    fn new(bbox: &RectN, eyes: [PointN; 2], space: &AnalysisSpace) -> Self {
        let center = PointN {
            x: bbox.x + bbox.w / 2.0,
            y: bbox.y + bbox.h / 2.0,
        };
        let [w, h] = to_px(
            PointN {
                x: bbox.w,
                y: bbox.h,
            },
            space,
        );
        let [right, left] = eyes.map(|p| to_px(p, space));
        Self {
            center: to_px(center, space),
            side: SCALE * w.max(h),
            angle: (left[1] - right[1]).atan2(left[0] - right[0]),
        }
    }

    /// Px crop `crop`² → analysis chuẩn hóa.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // 256; cạnh ảnh < 2^24
    pub fn crop_to_analysis(&self, crop: u32, space: &AnalysisSpace) -> Affine2 {
        let k = self.side / crop as f32;
        let (sin, cos) = self.angle.sin_cos();
        let half = self.side / 2.0;
        let [cx, cy] = self.center;
        let (w, h) = (space.width_px_full as f32, space.height_px_full as f32);
        Affine2 {
            m: [
                [k * cos / w, -k * sin / w, (cx - half * (cos - sin)) / w],
                [k * sin / h, k * cos / h, (cy - half * (sin + cos)) / h],
            ],
        }
    }

    /// `next` lệch đủ xa để phải chạy lại landmark.
    pub(super) fn is_off(&self, next: &Self) -> bool {
        let shift = (next.center[0] - self.center[0]).hypot(next.center[1] - self.center[1]);
        let turn = (next.angle - self.angle + PI).rem_euclid(TAU) - PI;
        shift > MAX_SHIFT * self.side || turn.abs() > MAX_TURN
    }

    /// Tỉ lệ diện tích ROI nằm ngoài ảnh, đếm trên lưới 32×32.
    #[allow(clippy::cast_precision_loss)] // ≤ 1024
    pub(super) fn outside(&self, space: &AnalysisSpace) -> f32 {
        const N: u16 = 32;
        let m = self.crop_to_analysis(N.into(), space);
        let count = (0..N * N)
            .map(|i| {
                m.apply(PointN {
                    x: f32::from(i % N) + 0.5,
                    y: f32::from(i / N) + 0.5,
                })
            })
            .filter(|p| !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y))
            .count();
        count as f32 / f32::from(N * N)
    }
}

/// ROI lượt 1: hộp detector, góc theo keypoint mắt phải → mắt trái.
#[must_use]
pub fn roi_from_detection(d: &Detection, space: &AnalysisSpace) -> Roi {
    Roi::new(&d.bbox, [d.keypoints.0[0], d.keypoints.0[1]], space)
}

/// ROI lượt 2: hộp bao 478 điểm, góc theo hai khóe mắt ngoài.
#[must_use]
pub fn roi_from_landmarks(points: &[Point3N; LANDMARK_COUNT], space: &AnalysisSpace) -> Roi {
    let range = |get: fn(&Point3N) -> f32| {
        let all = points.iter().map(get);
        (
            all.clone().fold(f32::INFINITY, f32::min),
            all.fold(f32::NEG_INFINITY, f32::max),
        )
    };
    let ((x0, x1), (y0, y1)) = (range(|p| p.x), range(|p| p.y));
    let bbox = RectN {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    };
    let eyes = [EYE_CORNER_OUTER_RIGHT, EYE_CORNER_OUTER_LEFT].map(|i| points[usize::from(i)].xy());
    Roi::new(&bbox, eyes, space)
}
