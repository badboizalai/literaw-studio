//! 478 landmark cho từng khuôn mặt: adapter model và hai lượt ROI (SPEC-M03 REQ-M03-04…07,
//! contract `face_types.rs`).
#![forbid(unsafe_code)]

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{
    AnalysisImage, AnalysisSource, AnalysisSpace, Detection, FaceError, FaceId, FaceQuality,
    Keypoints6, PointN, Pose, RectN, Roi, face_id_of, metrics,
    quality::{self, MIN_IOD_PX},
    roi_from_detection, roi_from_landmarks,
};
use crate::{
    runtime::{AiError, LockEntry, TensorView},
    service::{InferRequest, InferenceService, Priority},
};

/// 468 điểm lưới mặt + 10 điểm mống mắt.
pub const LANDMARK_COUNT: usize = 478;
const PRESENCE_THRESHOLD: f32 = 0.5;

/// Cố ý không có `Debug`: landmark không được lọt vào log (REQ-M03-11).
#[derive(Clone, Copy, PartialEq)]
pub struct Point3N {
    pub x: f32,
    pub y: f32,
    /// Độ sâu tương đối, cùng thang với `x`; nhỏ hơn = gần máy ảnh hơn.
    pub z: f32,
}

impl Point3N {
    #[must_use]
    pub fn xy(self) -> PointN {
        PointN {
            x: self.x,
            y: self.y,
        }
    }
}

pub type Landmarks478 = Box<[Point3N; LANDMARK_COUNT]>;

pub trait LandmarkModel: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn input_size(&self) -> u32;

    /// `crop`: RGB8 `input_size`² từ `AnalysisSource::sample_affine`. Trả 478 điểm theo px crop và
    /// xác suất có mặt.
    ///
    /// # Errors
    /// [`FaceError::Cancelled`]; [`FaceError::Ai`] khi model lỗi.
    fn landmarks(
        &self,
        crop: &[u8],
        cancel: &CancellationToken,
    ) -> Result<(Landmarks478, f32), FaceError>;
}

const INPUT: u32 = 256;

/// MediaPipe Face Landmarks, đầu vào 256² chuẩn hóa [0, 1].
pub struct FaceLandmarks478 {
    service: Arc<InferenceService>,
    input: String,
    points: String,
    presence: String,
    priority: Priority,
}

impl FaceLandmarks478 {
    pub const MODEL_ID: &'static str = "mediapipe-face-landmarks-478";

    /// Đọc tên tensor từ `io` của `entry`. Output giữ thứ tự TFLite: 0 = landmark, 1 = logit có
    /// mặt (`kFaceLandmarksOutputTensorsNum` của MediaPipe chỉ đọc hai output này).
    ///
    /// # Errors
    /// [`AiError::Lock`] khi `io` thiếu hoặc không đúng I/O của model.
    pub fn new(
        service: Arc<InferenceService>,
        entry: &LockEntry,
        priority: Priority,
    ) -> Result<Self, FaceError> {
        let bad = || AiError::Lock(format!("{}: unexpected io", entry.id));
        let io = entry.io.as_ref().ok_or_else(bad)?;
        let ([input], [points, presence, ..]) = (&io.inputs[..], &io.outputs[..]) else {
            return Err(bad().into());
        };
        if input.shape != [1, 256, 256, 3]
            || points.shape != [1, 1, 1, 1434]
            || presence.shape.iter().any(|&n| n != 1)
        {
            return Err(bad().into());
        }
        Ok(Self {
            service,
            input: input.name.clone(),
            points: points.name.clone(),
            presence: presence.name.clone(),
            priority,
        })
    }
}

impl LandmarkModel for FaceLandmarks478 {
    fn model_id(&self) -> &'static str {
        Self::MODEL_ID
    }

    fn input_size(&self) -> u32 {
        INPUT
    }

    fn landmarks(
        &self,
        crop: &[u8],
        cancel: &CancellationToken,
    ) -> Result<(Landmarks478, f32), FaceError> {
        let data: Vec<f32> = crop.iter().map(|&v| f32::from(v) / 255.0).collect();
        let result = self.service.infer(InferRequest {
            model_id: Self::MODEL_ID,
            inputs: vec![TensorView {
                name: &self.input,
                shape: &[1, 256, 256, 3],
                data: &data,
            }],
            priority: self.priority,
            coalesce_key: None,
            cancel: cancel.clone(),
        })?;
        let output = |name: &str| {
            let found = result.outputs.iter().find(|t| t.name == name);
            found.map(|t| &t.data[..])
        };
        let points: Option<Landmarks478> = output(&self.points).and_then(|data| {
            let xyz = data.chunks_exact(3);
            let points: Vec<_> = xyz
                .map(|p| Point3N {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                })
                .collect();
            points.try_into().ok()
        });
        match (points, output(&self.presence)) {
            (Some(points), Some(&[logit])) => Ok((points, 1.0 / (1.0 + (-logit).exp()))),
            _ => Err(AiError::Runtime("bad landmark output".to_owned()).into()),
        }
    }
}

/// Cố ý không có `Debug` (REQ-M03-11).
#[derive(Clone, PartialEq)]
pub struct Face {
    /// Duy nhất trong một lần phân tích.
    pub face_id: FaceId,
    pub bbox: RectN,
    /// Điểm của detector.
    pub score: f32,
    /// `None` khi chưa chạy landmark.
    pub presence: Option<f32>,
    pub keypoints: Keypoints6,
    /// Chuẩn hóa theo khung O. `None` khi `too_small` hoặc vượt giới hạn số mặt.
    pub landmarks: Option<Landmarks478>,
    /// Ba thước đo theo px ảnh gốc; không có landmark thì lấy từ keypoint và hộp.
    pub iod_px: f32,
    pub face_w_px: f32,
    pub face_h_px: f32,
    pub pose: Pose,
    pub quality: FaceQuality,
    /// Số lượt landmark đã chạy: 0, 1 hoặc 2.
    pub roi_passes: u8,
}

struct Located {
    points: Landmarks478,
    presence: f32,
    roi: Roi,
    passes: u8,
}

/// Chạy landmark trên `roi`; chạy lại đúng một lần nếu ROI dựng từ landmark lệch xa.
fn locate(
    src: &dyn AnalysisSource,
    space: &AnalysisSpace,
    model: &dyn LandmarkModel,
    roi: Roi,
    cancel: &CancellationToken,
) -> Result<Located, FaceError> {
    let n = model.input_size();
    let run = |roi: Roi, passes: u8| -> Result<Located, FaceError> {
        let m = roi.crop_to_analysis(n, space);
        let crop = src.sample_affine(&m, n, n, cancel)?;
        let (mut points, presence) = model.landmarks(&crop, cancel)?;
        #[allow(clippy::cast_precision_loss)] // 256; cạnh ảnh < 2^24
        let depth = roi.side / n as f32 / space.width_px_full as f32;
        for p in points.iter_mut() {
            let PointN { x, y } = m.apply(p.xy());
            *p = Point3N {
                x,
                y,
                z: p.z * depth,
            };
        }
        Ok(Located {
            points,
            presence,
            roi,
            passes,
        })
    };
    let first = run(roi, 1)?;
    // Không có mặt thì landmark vô nghĩa, ROI dựng từ nó cũng vậy.
    if first.presence < PRESENCE_THRESHOLD {
        return Ok(first);
    }
    let next = roi_from_landmarks(&first.points, space);
    if roi.is_off(&next) {
        run(next, 2)
    } else {
        Ok(first)
    }
}

/// Dựng `Face` cho mọi phát hiện, diện tích giảm dần, kèm số mặt bị loại vì điểm có mặt < 0,5
/// (REQ-M03-05). Landmark chỉ chạy cho `max_landmark_faces` mặt lớn nhất có IOD ≥ 12 px
/// (REQ-M03-06); các mặt còn lại chỉ có hộp.
///
/// # Errors
/// [`FaceError::Cancelled`], lỗi của `src` hoặc của `model`.
pub fn landmark_faces(
    src: &dyn AnalysisSource,
    image: &AnalysisImage,
    model: &dyn LandmarkModel,
    mut dets: Vec<Detection>,
    max_landmark_faces: usize,
    cancel: &CancellationToken,
) -> Result<(Vec<Face>, u32), FaceError> {
    let space = &image.space;
    let area = |d: &Detection| d.bbox.w * d.bbox.h;
    dets.sort_by(|a, b| area(b).total_cmp(&area(a)));

    let mut faces: Vec<Face> = Vec::with_capacity(dets.len());
    let (mut located, mut rejected) = (0, 0);
    for d in dets {
        let mut roi = roi_from_detection(&d, space);
        let mut size = metrics::from_detection(&d, space);
        let mut found = None;
        if located < max_landmark_faces && size.iod_px >= MIN_IOD_PX {
            let l = locate(src, space, model, roi, cancel)?;
            if l.presence < PRESENCE_THRESHOLD {
                rejected += 1;
                continue;
            }
            located += 1;
            roi = l.roi;
            size = metrics::from_landmarks(&l.points, space);
            found = Some(l);
        }
        let points = found.as_ref().map(|l| &*l.points);
        let quality = quality::assess(image, &d.bbox, &roi, points, size.iod_px, size.pose.yaw_deg);
        faces.push(Face {
            face_id: face_id_of(&d.bbox).distinct_from(|id| faces.iter().any(|f| f.face_id == id)),
            bbox: d.bbox,
            score: d.score,
            presence: found.as_ref().map(|l| l.presence),
            keypoints: d.keypoints,
            roi_passes: found.as_ref().map_or(0, |l| l.passes),
            // IOD đo từ mống mắt có thể xuống dưới ngưỡng dù keypoint thì không.
            landmarks: found.filter(|_| !quality.too_small).map(|l| l.points),
            iod_px: size.iod_px,
            face_w_px: size.face_w_px,
            face_h_px: size.face_h_px,
            pose: size.pose,
            quality,
        });
    }
    Ok((faces, rejected))
}
