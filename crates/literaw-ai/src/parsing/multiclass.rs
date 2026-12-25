//! MediaPipe Selfie Multiclass 256² (6 lớp): suy luận toàn ảnh stretch + ROI mặt xoay
//! (SPEC-M04 REQ-M04-01/02/09, plan §2.3).
//!
//! **Lưu ý licence:** `mediapipe-selfie-multiclass-256` giữ `ship:false` và chưa có `approval`
//! trong `models/models.lock.json`. Module này luôn đi qua `ModelRegistry`/`LicenseGate` và không
//! bao giờ hạ chuẩn gate; đường release tự hạ về Reduced/Basic qua [`resolve_parsing_capability`].
#![forbid(unsafe_code)]

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{
    Capability, FaceParser, ParseError, ParseOptions, RoiWarpInput, SelfieSegmenter,
    fuse_probs_streaming_planar, mask_dimensions,
};
use crate::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceId, FaceSet,
        regions::{IRIS_LEFT_CENTER, IRIS_RIGHT_CENTER},
    },
    registry::ModelRegistry,
    runtime::{AiError, LockEntry, Precision, TensorOwned, TensorView},
    service::{InferRequest, InferenceService, Priority},
};

/// Cạnh đầu vào cố định của `mediapipe-selfie-multiclass-256` (plan §2.3).
pub const MULTICLASS_INPUT_SIZE: u32 = 256;
/// Số lớp đầu ra của Selfie Multiclass.
pub const MULTICLASS_NUM_CLASSES: usize = 6;
/// Thứ tự 6 kênh đầu ra NHWC `[1, 256, 256, 6]` (plan §2.3, `models.lock.json`).
pub const MULTICLASS_CLASSES: [&str; MULTICLASS_NUM_CLASSES] = [
    "background",
    "hair",
    "body_skin",
    "face_skin",
    "clothes",
    "others",
];

pub const CLASS_BACKGROUND: usize = 0;
pub const CLASS_HAIR: usize = 1;
pub const CLASS_BODY_SKIN: usize = 2;
pub const CLASS_FACE_SKIN: usize = 3;
pub const CLASS_CLOTHES: usize = 4;
pub const CLASS_OTHERS: usize = 5;

/// Khoảng `ai.parsing.max_parse_faces` (DEC-158, REQ-P02-31, REQ-M04-02).
pub const MIN_PARSE_FACES: u16 = 1;
pub const DEFAULT_PARSE_FACES: u16 = 8;
pub const MAX_PARSE_FACES: u16 = 16;

/// Dung sai kiểm tra tổng kênh xác suất đã softmax từ model (plan §2.3, TC-UNIT-PARSE-003).
pub const SOFTMAX_SUM_TOL: f32 = 1e-3;

/// Chỉ số landmark cằm trong 478 điểm MediaPipe (khớp `face::metrics` và `regions::NME34`).
const CHIN_LANDMARK: u16 = 152;
/// Dịch tâm ROI lên phía tóc theo chiều cao mặt (plan §2.3).
const ROI_UP_SHIFT_RATIO: f32 = 0.1;

const PIXEL_COUNT: usize = (MULTICLASS_INPUT_SIZE as usize) * (MULTICLASS_INPUT_SIZE as usize);
const OUTPUT_LEN: usize = PIXEL_COUNT * MULTICLASS_NUM_CLASSES;

/// Adapter cho `mediapipe-selfie-multiclass-256` (đầu vào `[1, 256, 256, 3]` chuẩn hóa `[0, 1]`,
/// đầu ra `[1, 256, 256, 6]` đã softmax trong model).
pub struct SelfieMulticlass {
    service: Arc<InferenceService>,
    input: String,
    output: String,
    priority: Priority,
}

impl SelfieMulticlass {
    pub const MODEL_ID: &'static str = "mediapipe-selfie-multiclass-256";

    /// Đọc tên và kiểm tra shape tensor từ `entry` trong `models.lock.json`.
    ///
    /// # Errors
    /// [`ParseError::Ai`] (`AiError::Lock`) khi `io` thiếu hoặc không khớp shape `[1,256,256,3]` →
    /// `[1,256,256,6]`.
    pub fn new(
        service: Arc<InferenceService>,
        entry: &LockEntry,
        priority: Priority,
    ) -> Result<Self, ParseError> {
        let bad = || AiError::Lock(format!("{}: unexpected io", entry.id));
        let io = entry.io.as_ref().ok_or_else(bad)?;
        let ([input], [output]) = (&io.inputs[..], &io.outputs[..]) else {
            return Err(bad().into());
        };
        let s = i64::from(MULTICLASS_INPUT_SIZE);
        let c = i64::try_from(MULTICLASS_NUM_CLASSES).map_err(|_| bad())?;
        if input.shape != [1, s, s, 3] || output.shape != [1, s, s, c] {
            return Err(bad().into());
        }
        Ok(Self {
            service,
            input: input.name.clone(),
            output: output.name.clone(),
            priority,
        })
    }

    /// Khởi tạo qua [`ModelRegistry::resolve`] (bắt buộc qua `LicenseGate`, REQ-M04-01).
    /// Khi `ship: false` hoặc chưa có `approval`, trả `Err(ParseError::Ai(AiError::Gate(_)))`.
    ///
    /// # Errors
    /// [`ParseError::Ai`] khi bị gate chặn, thiếu file model, lỗi toàn vẹn hoặc sai I/O lock.
    pub fn from_registry(
        service: Arc<InferenceService>,
        registry: &ModelRegistry,
        priority: Priority,
    ) -> Result<Self, ParseError> {
        let resolved = registry.resolve(Self::MODEL_ID, Precision::Fp32)?;
        Self::new(service, &resolved.entry, priority)
    }
}

/// Xác định cấp năng lực parsing hiệu lực theo `ModelRegistry`/`LicenseGate` (REQ-M04-01,
/// REQ-M04-09, plan §2.2). Khi Multiclass bị gate chặn (`ship: false`), tự hạ về `Reduced` (nếu
/// Segmenter sẵn sàng), `Basic` (nếu có mặt có landmark) hoặc `None`.
#[must_use]
pub fn resolve_parsing_capability(
    registry: &ModelRegistry,
    has_face_landmarks: bool,
    max_capability: Capability,
) -> Capability {
    if max_capability >= Capability::Full
        && registry
            .resolve(SelfieMulticlass::MODEL_ID, Precision::Fp32)
            .is_ok()
    {
        return Capability::Full;
    }
    if max_capability >= Capability::Reduced
        && registry
            .resolve(SelfieSegmenter::MODEL_ID, Precision::Fp32)
            .is_ok()
    {
        return Capability::Reduced;
    }
    if max_capability >= Capability::Basic && has_face_landmarks {
        return Capability::Basic;
    }
    Capability::None
}

fn find_output<'a>(
    outputs: &'a [TensorOwned],
    name: &str,
    len: usize,
) -> Result<&'a [f32], AiError> {
    outputs
        .iter()
        .find(|t| t.name == name && t.data.len() == len)
        .map(|t| &t.data[..])
        .ok_or_else(|| AiError::Runtime(format!("bad output {name}")))
}

/// Kiểm tra đầu ra NHWC đã là xác suất softmax hợp lệ: mọi phần tử hữu hạn trong
/// `[-tol, 1 + tol]` và tổng theo kênh tại mỗi pixel = `1 ± tol` (plan §2.3, TC-UNIT-PARSE-003).
///
/// # Errors
/// [`ParseError::Ai`] nếu tensor rỗng, sai bội số `channels`, có giá trị ngoài khoảng hoặc tổng
/// kênh lệch quá `tol`.
pub fn validate_softmax_probs(probs: &[f32], channels: usize, tol: f32) -> Result<(), ParseError> {
    if channels == 0 || probs.is_empty() || !probs.len().is_multiple_of(channels) {
        return Err(AiError::Runtime("invalid multiclass probability tensor length".into()).into());
    }
    for px in probs.chunks_exact(channels) {
        let mut sum = 0.0f32;
        for &v in px {
            if !v.is_finite() || v < -tol || v > 1.0 + tol {
                return Err(AiError::Runtime(
                    "multiclass output contains non-probability value".into(),
                )
                .into());
            }
            sum += v;
        }
        if (sum - 1.0).abs() > tol {
            return Err(
                AiError::Runtime("multiclass output channel sum deviates from 1.0".into()).into(),
            );
        }
    }
    Ok(())
}

impl FaceParser for SelfieMulticlass {
    fn model_id(&self) -> &'static str {
        Self::MODEL_ID
    }

    fn classes(&self) -> &'static [&'static str] {
        &MULTICLASS_CLASSES
    }

    fn infer(&self, rgb8_256: &[u8], cancel: &CancellationToken) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        if rgb8_256.len() != PIXEL_COUNT * 3 {
            return Err(AiError::Runtime("multiclass expects 256x256 RGB8 input".into()).into());
        }
        let data: Vec<f32> = rgb8_256.iter().map(|&v| f32::from(v) / 255.0).collect();
        let s = i64::from(MULTICLASS_INPUT_SIZE);
        let result = self.service.infer(InferRequest {
            model_id: Self::MODEL_ID,
            inputs: vec![TensorView {
                name: &self.input,
                shape: &[1, s, s, 3],
                data: &data,
            }],
            priority: self.priority,
            coalesce_key: None,
            cancel: cancel.clone(),
        })?;
        let raw = find_output(&result.outputs, &self.output, OUTPUT_LEN)?;
        // Output đã qua softmax trong model (F03, plan §2.3) → kiểm tra và dùng trực tiếp.
        validate_softmax_probs(raw, MULTICLASS_NUM_CLASSES, SOFTMAX_SUM_TOL)?;
        Ok(raw.iter().map(|&v| v.clamp(0.0, 1.0)).collect())
    }
}

/// Co giãn song tuyến ảnh RGB8 `(w × h)` về `256 × 256` RGB8 (**stretch**, không letterbox —
/// REQ-M04-02, plan §2.3).
///
/// # Errors
/// [`ParseError::Ai`] khi kích thước bằng 0 hoặc độ dài buffer không khớp `w * h * 3`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // chỉ số pixel trong phạm vi w, h ≤ 8192 và giá trị đã kẹp [0, 255]
pub fn stretch_rgb8_256(rgb8: &[u8], w: u32, h: u32) -> Result<Vec<u8>, ParseError> {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| AiError::Runtime("multiclass image size overflow".into()))?;
    if w == 0 || h == 0 || rgb8.len() != expected {
        return Err(AiError::Runtime("multiclass invalid rgb8 dimensions".into()).into());
    }
    if w == MULTICLASS_INPUT_SIZE && h == MULTICLASS_INPUT_SIZE {
        return Ok(rgb8.to_vec());
    }

    let mut out = vec![0u8; PIXEL_COUNT * 3];
    let dst_s = MULTICLASS_INPUT_SIZE as f32;
    let width_f = w as f32;
    let height_f = h as f32;
    let max_x = w - 1;
    let max_y = h - 1;

    for dy in 0..MULTICLASS_INPUT_SIZE {
        let sy = ((dy as f32 + 0.5) * height_f / dst_s - 0.5).clamp(0.0, max_y as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(max_y);
        let fy = sy - y0 as f32;
        let wy0 = 1.0 - fy;

        for dx in 0..MULTICLASS_INPUT_SIZE {
            let sx = ((dx as f32 + 0.5) * width_f / dst_s - 0.5).clamp(0.0, max_x as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(max_x);
            let fx = sx - x0 as f32;
            let wx0 = 1.0 - fx;

            let i00 = ((y0 * w + x0) as usize) * 3;
            let i10 = ((y0 * w + x1) as usize) * 3;
            let i01 = ((y1 * w + x0) as usize) * 3;
            let i11 = ((y1 * w + x1) as usize) * 3;
            let o = ((dy * MULTICLASS_INPUT_SIZE + dx) as usize) * 3;

            for c in 0..3 {
                let top = f32::from(rgb8[i00 + c]) * wx0 + f32::from(rgb8[i10 + c]) * fx;
                let bot = f32::from(rgb8[i01 + c]) * wx0 + f32::from(rgb8[i11 + c]) * fx;
                out[o + c] = (top * wy0 + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Ok(out)
}

/// Hình vuông ROI xoay theo `−roll` của một khuôn mặt (px khung O gốc, plan §2.3).
/// Cố ý không có `Debug`: tọa độ mặt không được lọt vào log (REQ-M04-18).
#[derive(Clone, Copy, PartialEq)]
pub struct FaceParseRoi {
    pub center_px: [f32; 2],
    pub side_px: f32,
    /// Góc đường mắt phải → mắt trái trên ảnh (`-roll_rad`); xoay crop theo góc này làm mặt thẳng.
    pub angle_rad: f32,
}

impl FaceParseRoi {
    /// Dựng ROI từ mặt có landmark (plan §2.3):
    /// tâm = trung điểm(tâm mắt, cằm) dịch lên `0.1 · face_h` theo trục mặt,
    /// cạnh `S = roi_scale_face_h · face_h` (mặc định `3.0 · face_h`), xoay `−roll`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // cạnh ảnh < 2^24
    pub fn from_face(face: &Face, space: &AnalysisSpace, roi_scale_face_h: f32) -> Option<Self> {
        let landmarks = face.landmarks.as_deref()?;
        if !face.face_h_px.is_finite()
            || face.face_h_px <= 1.0
            || !roi_scale_face_h.is_finite()
            || roi_scale_face_h <= 0.0
            || space.width_px_full == 0
            || space.height_px_full == 0
        {
            return None;
        }
        let w = space.width_px_full as f32;
        let h = space.height_px_full as f32;
        let at = |idx: u16| {
            let p = landmarks[usize::from(idx)];
            [p.x * w, p.y * h]
        };

        let eye_l = at(IRIS_LEFT_CENTER);
        let eye_r = at(IRIS_RIGHT_CENTER);
        let eye_mid = [
            f32::midpoint(eye_l[0], eye_r[0]),
            f32::midpoint(eye_l[1], eye_r[1]),
        ];
        let chin = at(CHIN_LANDMARK);
        let mid = [
            f32::midpoint(eye_mid[0], chin[0]),
            f32::midpoint(eye_mid[1], chin[1]),
        ];

        let angle_rad = -face.pose.roll_deg.to_radians();
        let (sin, cos) = angle_rad.sin_cos();
        // Trục "lên" của mặt (ngược trục +v từ mắt xuống cằm) = [sin, -cos].
        let shift = ROI_UP_SHIFT_RATIO * face.face_h_px;
        let center_px = [mid[0] + shift * sin, mid[1] - shift * cos];
        let side_px = (roi_scale_face_h * face.face_h_px).max(1.0);

        Some(Self {
            center_px,
            side_px,
            angle_rad,
        })
    }

    /// Affine từ pixel crop `crop × crop` sang không gian analysis chuẩn hóa `[0, 1]²`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // 256; cạnh ảnh < 2^24
    pub fn crop_to_analysis(&self, crop: u32, space: &AnalysisSpace) -> Affine2 {
        let k = self.side_px / crop.max(1) as f32;
        let (sin, cos) = self.angle_rad.sin_cos();
        let half = self.side_px * 0.5;
        let [cx, cy] = self.center_px;
        let w = space.width_px_full.max(1) as f32;
        let h = space.height_px_full.max(1) as f32;
        Affine2 {
            m: [
                [k * cos / w, -k * sin / w, (cx - half * (cos - sin)) / w],
                [k * sin / h, k * cos / h, (cy - half * (sin + cos)) / h],
            ],
        }
    }
}

/// Kết quả suy luận của một lượt ROI mặt (256²×6 xác suất NHWC).
/// Cố ý không có `Debug` (REQ-M04-18).
pub struct RoiProbMap {
    pub face_id: FaceId,
    pub crop_to_analysis: Affine2,
    pub crop_size: u32,
    pub probs: Vec<f32>,
}

/// Kết quả thô (chưa tinh biên) của lượt toàn ảnh + tối đa `max_parse_faces` lượt ROI.
/// Cố ý không có `Debug` (REQ-M04-18).
pub struct MulticlassPassResult {
    pub global_probs: Vec<f32>,
    pub global_size: u32,
    pub rois: Vec<RoiProbMap>,
    pub mask_w: u32,
    pub mask_h: u32,
    pub space: AnalysisSpace,
}

impl MulticlassPassResult {
    /// Hợp nhất lượt toàn ảnh + các ROI sang 6 plane `f32` ở kích thước `(dst_w, dst_h)` (ví dụ
    /// lưới 1/4 cho `joint_bilateral_quarter` hoặc lưới mask đầy đủ), kiểm `cancel` từng hàng.
    ///
    /// # Errors
    /// [`ParseError::Cancelled`] khi bị hủy.
    pub fn fuse_planar(
        &self,
        dst_w: u32,
        dst_h: u32,
        global_weight: f32,
        cancel: &CancellationToken,
    ) -> Result<Vec<Vec<f32>>, ParseError> {
        let roi_inputs: Vec<RoiWarpInput<'_>> = self
            .rois
            .iter()
            .map(|r| RoiWarpInput {
                probs: &r.probs,
                size: r.crop_size,
                crop_to_analysis: r.crop_to_analysis,
            })
            .collect();
        fuse_probs_streaming_planar(
            &self.global_probs,
            self.global_size,
            self.global_size,
            &roi_inputs,
            dst_w,
            dst_h,
            global_weight,
            MULTICLASS_NUM_CLASSES,
            cancel,
        )
    }
}

/// Chạy suy luận Multiclass: (a) một lượt toàn ảnh **stretch** 256² và (b) tối đa
/// `opts.max_parse_faces.clamp(1, 16)` lượt ROI xoay thẳng cho các mặt có landmark lớn nhất theo
/// diện tích (REQ-M04-02, plan §2.3). Kiểm tra `cancel` trước và sau mỗi lượt để hủy ≤ 200 ms.
///
/// # Errors
/// [`ParseError::Cancelled`] khi bị hủy; [`ParseError::Ai`] khi lỗi nguồn ảnh hoặc suy luận.
pub fn infer_multiclass(
    parser: &dyn FaceParser,
    src: &dyn AnalysisSource,
    img: &AnalysisImage,
    faces: &FaceSet,
    opts: &ParseOptions,
    cancel: &CancellationToken,
) -> Result<MulticlassPassResult, ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }

    // (a) Lượt toàn ảnh stretch 256² (không letterbox).
    let global_rgb = stretch_rgb8_256(&img.rgb8, img.w, img.h)?;
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    let global_probs = parser.infer(&global_rgb, cancel)?;
    validate_softmax_probs(&global_probs, MULTICLASS_NUM_CLASSES, SOFTMAX_SUM_TOL)?;

    // Chọn tối đa `max_parse_faces` (kẹp 1..=16) mặt có landmark, diện tích giảm dần.
    let limit = usize::from(opts.max_parse_faces.clamp(MIN_PARSE_FACES, MAX_PARSE_FACES));
    let mut selected: Vec<(usize, f32)> = faces
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.landmarks.is_some())
        .map(|(i, f)| (i, f.bbox.w * f.bbox.h))
        .collect();
    selected.sort_by(|(ia, aa), (ib, ab)| ab.total_cmp(aa).then_with(|| ia.cmp(ib)));
    selected.truncate(limit);

    // (b) Lượt ROI xoay thẳng qua AnalysisSource::sample_affine.
    let mut rois = Vec::with_capacity(selected.len());
    for (idx, _) in selected {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let face = &faces.faces[idx];
        let Some(roi) = FaceParseRoi::from_face(face, &img.space, opts.roi_scale_face_h) else {
            continue;
        };
        let crop_to_analysis = roi.crop_to_analysis(MULTICLASS_INPUT_SIZE, &img.space);
        let crop_rgb = src.sample_affine(
            &crop_to_analysis,
            MULTICLASS_INPUT_SIZE,
            MULTICLASS_INPUT_SIZE,
            cancel,
        )?;
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let probs = parser.infer(&crop_rgb, cancel)?;
        validate_softmax_probs(&probs, MULTICLASS_NUM_CLASSES, SOFTMAX_SUM_TOL)?;
        rois.push(RoiProbMap {
            face_id: face.face_id,
            crop_to_analysis,
            crop_size: MULTICLASS_INPUT_SIZE,
            probs,
        });
    }

    let (mask_w, mask_h) = mask_dimensions(&img.space, opts.mask_long_edge);
    Ok(MulticlassPassResult {
        global_probs,
        global_size: MULTICLASS_INPUT_SIZE,
        rois,
        mask_w,
        mask_h,
        space: img.space,
    })
}
