//! SPEC-M03 — Hợp đồng face detection + landmarks. Status: Approved (CHG-0032).
//! Vị trí: crates/literaw-ai/src/face/{mod,detector,landmarks,analyzer,anchors,nms,roi}.rs
//! `AnalysisSource` hiện thực ở crates/literaw-core/src/analysis/ (core → ai; ai không phụ thuộc core).
//! Dùng InferenceService/ModelRegistry của SPEC-M02 (contracts/ai_runtime.rs). Không phải mã biên dịch được.

use tokio_util::sync::CancellationToken;

// ───────────────────── Không gian toạ độ ─────────────────────
/// "Analysis space" = khung O của GeomMap P10: đã khử méo ống kính + áp orientation, TRƯỚC phối cảnh/crop (SPEC-M03 Q8).
/// Toạ độ chuẩn hóa: x ∈ [0,1] theo chiều rộng, y ∈ [0,1] theo chiều cao (gốc trên-trái, y xuống).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalysisSpace { pub width_px_full: u32, pub height_px_full: u32, pub orientation: u8 /*EXIF 1..8 đã áp*/, pub lens_profile_hash: [u8; 32] }

#[derive(Debug, Clone, Copy, PartialEq)] pub struct PointN { pub x: f32, pub y: f32 }            // chuẩn hóa
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Point3N { pub x: f32, pub y: f32, pub z: f32 } // z tương đối, thang theo chiều rộng
#[derive(Debug, Clone, Copy, PartialEq)] pub struct RectN { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

/// Ảnh phân tích A01: sRGB 8-bit, RGB interleaved, cạnh dài ≤ L_A (2048). Không phụ thuộc DevelopParams.
/// `ctx_hash` = literaw_core::graph::analysis_ctx_hash (P02, đã merge).
pub struct AnalysisImage { pub w: u32, pub h: u32, pub rgb8: Vec<u8>, pub space: AnalysisSpace, pub exposure_gain: f32, pub ctx_hash: [u8; 32] }

/// Nguồn ảnh cho crop độ phân giải cao (pyramid P11) — để landmark lấy mẫu từ mức phù hợp.
pub trait AnalysisSource: Send + Sync {
    fn analysis_image(&self, long_edge: u32, cancel: &CancellationToken) -> Result<AnalysisImage, FaceError>;
    /// Crop 256² theo affine (crop px → analysis chuẩn hóa), tự chọn mức pyramid (plan §2.4).
    fn sample_affine(&self, m: &Affine2, out_w: u32, out_h: u32, cancel: &CancellationToken) -> Result<Vec<u8>, FaceError>;
}
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Affine2 { pub m: [[f32; 3]; 2] } // [x';y'] = M·[x;y;1]

// ───────────────────── Kết quả ─────────────────────
/// Thứ tự MediaPipe (xác minh F03/T-M03-02): 0 mắt phải, 1 mắt trái, 2 đỉnh mũi, 3 giữa miệng, 4 tai phải, 5 tai trái (theo chủ thể).
#[derive(Debug, Clone, Copy)] pub struct Keypoints6(pub [PointN; 6]);
pub const LANDMARK_COUNT: usize = 478;  // 468 mesh + 10 iris
#[derive(Debug, Clone)] pub struct Landmarks478(pub Box<[Point3N; LANDMARK_COUNT]>);

#[derive(Debug, Clone, Copy, Default)]
pub struct FaceQuality { pub too_small: bool, pub profile: bool, pub occluded_partial: bool, pub low_light: bool, pub cut_by_frame: bool }

#[derive(Debug, Clone, Copy)] pub struct Pose { pub roll_deg: f32, pub yaw_deg: f32, pub pitch_deg: f32 } // ước lượng ±10°

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub struct FaceId(pub u64); // từ vị trí; KHÔNG phải danh tính

#[derive(Debug, Clone)]
pub struct Face {
    pub face_id: FaceId,
    pub bbox: RectN,
    pub score: f32,                       // detector
    pub presence: Option<f32>,            // landmark face flag (None nếu không chạy landmark)
    pub keypoints: Keypoints6,
    pub landmarks: Option<Landmarks478>,  // None nếu too_small hoặc vượt max_landmark_faces
    pub iod_px: f32,                      // trên ảnh gốc
    pub face_w_px: f32, pub face_h_px: f32,
    pub pose: Pose,
    pub quality: FaceQuality,
    pub roi_passes: u8,                   // 1 hoặc 2
}

#[derive(Debug, Clone)]
pub struct FaceSet {
    pub faces: Vec<Face>,                 // sắp theo diện tích giảm dần
    pub space: AnalysisSpace,
    pub rejected_count: u32,
    pub models: Vec<String>,              // "id@version"
    pub precision: super_ai::Precision, pub provider_class: super_ai::ProviderClass,
    pub impl_version: u32,                // tăng khi đổi pre/post → cache miss
    pub timings_ms: FaceTimings,
}
#[derive(Debug, Clone, Copy, Default)] pub struct FaceTimings { pub analysis: f32, pub detect: f32, pub landmarks: f32, pub total: f32 }
// Placeholder — dùng kiểu thật của SPEC-M02 contracts/ai_runtime.rs (Precision, ProviderClass); chỉ metadata, không vào khóa cache (DEC-069).
mod super_ai { #[derive(Debug, Clone, Copy)] pub enum Precision { Fp32, Fp16 } #[derive(Debug, Clone, Copy)] pub enum ProviderClass { Gpu, Cpu } }

// ───────────────────── Tùy chọn ─────────────────────
#[derive(Debug, Clone)]
pub struct FaceOptions {
    pub det_threshold: f32,          // 0.5
    pub nms_iou: f32,                // 0.3
    pub presence_threshold: f32,     // 0.5
    pub analysis_long_edge: u32,     // 2048
    pub group_mode: bool,            // P3 + giới hạn landmark hiệu lực = 32 (REQ-M03-14)
    pub max_landmark_faces: u8,      // ai.face.max_landmark_faces: 16, 1..=32 (REQ-P02-31, Q5)
    pub min_face_iod_px: f32,        // 12.0 (ảnh gốc)
    pub second_roi_pass: bool,       // true
}

// ───────────────────── Traits ─────────────────────
pub struct Detection { pub bbox: RectN, pub score: f32, pub keypoints: Keypoints6 }

/// Một lượt detector trên 1 ảnh/tile đã letterbox. Hiện thực: BlazeFaceShort (128², input [-1,1] — F03); BlazeFaceFull (192²) chỉ sau feature `face-full-range`, dev_only (Q4).
pub trait FaceDetector: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn input_size(&self) -> u32;
    /// `tiles`: ảnh RGB8 đã resize về input_size² + transform tile→analysis; batch nếu model hỗ trợ.
    fn detect(&self, tiles: &[DetTile<'_>], cancel: &CancellationToken) -> Result<Vec<Detection>, FaceError>;
}
pub struct DetTile<'a> { pub rgb8: &'a [u8], pub to_analysis: Affine2, pub touches_image_edge: [bool; 4] }

pub trait LandmarkModel: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn input_size(&self) -> u32; // 256
    /// `crop`: RGB8 256² lấy qua AnalysisSource::sample_affine, chuẩn hóa [0,1] (F03); trả 478 điểm theo pixel crop + presence (đã sigmoid).
    fn landmarks(&self, crop: &[u8], cancel: &CancellationToken) -> Result<(Box<[Point3N; LANDMARK_COUNT]>, f32), FaceError>;
}

/// Điều phối: A01 → đa tỉ lệ → NMS → ROI → landmark (×2) → FaceSet; dùng AiResultCache (M02).
pub trait FaceAnalyzer: Send + Sync {
    fn analyze(&self, src: &dyn AnalysisSource, opts: &FaceOptions, cancel: &CancellationToken) -> Result<FaceSet, FaceError>;
}

// ───────────────────── Hàm thuần (test trước) ─────────────────────
pub fn ssd_anchors_short_range() -> Vec<PointN> { unimplemented!() } // 896; so anchors_128.bin reference
pub fn decode_blazeface(reg: &[f32], scores: &[f32], anchors: &[PointN], input: u32, thr: f32) -> Vec<Detection> { unimplemented!() }
pub fn weighted_nms(dets: Vec<Detection>, iou: f32) -> Vec<Detection> { unimplemented!() }
pub fn roi_from_detection(d: &Detection, scale: f32 /*1.5*/) -> (Affine2 /*crop→analysis*/, f32 /*side*/) { unimplemented!() }
pub fn roi_from_landmarks(lm: &[Point3N; LANDMARK_COUNT], scale: f32) -> (Affine2, f32) { unimplemented!() }
pub fn face_id_of(b: &RectN) -> FaceId { unimplemented!() }
pub fn match_faces(old: &[(FaceId, RectN)], new: &FaceSet, min_iou: f32 /*0.5*/) -> Vec<(FaceId, Option<FaceId>)> { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    #[error(transparent)] Ai(#[from] AiErrorLite),    // E_MODEL_REQUIRED / E_MODEL_INTEGRITY / E_AI_FAILED
    #[error("no face")] NoFace,                        // E_NO_FACE (chỉ ở command cần mặt; analyze() trả FaceSet rỗng)
    #[error("cancelled")] Cancelled,                   // E_CANCELLED
    #[error("source")] Source(String),                 // E_AI_FAILED{reason:'source'}
}
#[derive(Debug, thiserror::Error)] #[error("ai")] pub struct AiErrorLite;

// Bất biến:
// 1. analyze() không đọc DevelopParams (kiểu không có tham số đó) ⇒ cache ổn định khi kéo slider.
// 2. CPU: hai lần chạy cho FaceSet bit-identical (không HashMap iteration trong đường kết quả).
// 3. Landmark không bao giờ được Debug-log ở mức > trace và trace bị tắt trong release.
