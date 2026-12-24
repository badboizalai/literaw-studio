//! SPEC-M04 — Hợp đồng face/skin parsing Track A. Status: Approved (CHG-0052).
//! Vị trí: crates/literaw-ai/src/parsing/{mod,types,format,multiclass,segmenter,fuse,polygon}.rs
//!         crates/literaw-core/src/analysis/parsing/{mod,classic,teeth,compose,confidence,service,node}.rs
//!         crates/literaw-core/src/analysis/mask_refine.rs (A04 CPU) ; crates/literaw-gpu/shaders/mask/*.wgsl
//! Dùng: SPEC-M01 (EdgeAwareSmoother, JointBilateral, RenderRegion), SPEC-M02 (InferenceService, AiResultCache),
//!       SPEC-M03 (FaceSet, AnalysisSource, Affine2, regions). Không phải mã biên dịch được.

use std::{collections::BTreeMap, sync::Arc};
use tokio_util::sync::CancellationToken;

// Kiểu mượn từ M03 (face_types.rs)
pub struct FaceSet; pub struct AnalysisImage; pub struct FaceId(pub u64);
pub trait AnalysisSource {}
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Affine2 { pub m: [[f32; 3]; 2] }

// ───────────────────── Lớp & cấp ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum MaskClass {
    FaceSkin = 1, BodySkin, Neck, SkinAll /*dẫn xuất*/, Hair, Clothes, Others, Person,
    EyeL, EyeR, IrisL, IrisR, ScleraL /*dẫn xuất*/, ScleraR /*dẫn xuất*/, BrowL, BrowR,
    LipUpper, LipLower, MouthInner, Teeth, UnderEyeL, UnderEyeR, Nostrils, Protect /*dẫn xuất*/,
}
impl MaskClass { pub fn is_derived(self) -> bool { unimplemented!() } pub fn is_per_face(self) -> bool { unimplemented!() } }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability { None = 0, Basic = 1, Reduced = 2, Full = 3 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskSource { Multiclass, Segmenter, Polygon, Classic, Heuristic }

// ───────────────────── Dữ liệu ─────────────────────
/// Cố ý không có `Debug` trên dữ liệu pixel trong mã thật (REQ-M04-18).
/// R8 tuyến tính α = v/255; to_analysis: plane px → analysis space chuẩn hóa (pre-crop).
#[derive(Debug, Clone)]
pub struct MaskPlane {
    pub w: u32, pub h: u32, pub to_analysis: Affine2, pub data: Arc<[u8]>,
    pub confidence: f32, pub low_confidence: bool, pub source: MaskSource,
}
#[derive(Debug, Clone)]
pub struct FaceMasks { pub face_id: FaceId, pub planes: BTreeMap<MaskClass, MaskPlane> }

#[derive(Debug, Clone)]
pub struct MaskSet {
    pub capability: Capability,
    pub faceset_hash: [u8; 32],                   // khác FaceSet hiện tại ⇒ cache miss (REQ-M04-12)
    pub mask_w: u32, pub mask_h: u32,             // cạnh dài = min(cạnh gốc, 4096)
    pub global: BTreeMap<MaskClass, MaskPlane>,
    pub faces: Vec<FaceMasks>,                    // cùng thứ tự FaceSet (diện tích giảm dần)
    pub face_owner: Option<MaskPlane>,            // u8 = chỉ số mặt sở hữu face_skin; 255 = không
    pub models: Vec<String>,                      // "id@version"
    pub impl_version: u32,
}
impl MaskSet {
    /// Lớp dẫn xuất (SkinAll, Sclera*, Protect) tính khi gọi. None nếu cấp hiện tại không có lớp.
    pub fn plane(&self, class: MaskClass, face: Option<&FaceId>) -> Option<std::borrow::Cow<'_, MaskPlane>> { unimplemented!() }
    pub fn to_bytes(&self) -> Vec<u8> { unimplemented!() }                       // định dạng LRMK v1 (mask-format.md §4)
    pub fn from_bytes(b: &[u8]) -> Result<Self, ParseError> { unimplemented!() }  // kiểm giới hạn, không panic
}

#[derive(Debug, Clone)]
pub struct ParseOptions {
    pub max_parse_faces: u16,          // mặc định 8, khoảng 1..=16 (DEC-158, REQ-P02-31)
    pub classes: Option<Vec<MaskClass>>, // None = tất cả theo cấp
    pub max_capability: Capability,      // param `ai.parsing.capability`: auto|full → Full, lite → Reduced; test ép Basic
    pub global_weight: f32,            // w_G = 0.25
    pub roi_scale_face_h: f32,         // 3.0
    pub mask_long_edge: u32,           // 4096
}

// ───────────────────── Traits ─────────────────────
/// Selfie Multiclass (6 lớp). Trả xác suất NHWC 256²×6 (softmax nằm trong model — F03).
pub trait FaceParser: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn classes(&self) -> &'static [&'static str]; // ["background","hair","body_skin","face_skin","clothes","others"]
    fn infer(&self, rgb8_256: &[u8], cancel: &CancellationToken) -> Result<Vec<f32>, ParseError>;
}
/// Selfie Segmenter 2 lớp (cấp Reduced). Trả xác suất người 256².
pub trait PersonSegmenter: Send + Sync {
    fn model_id(&self) -> &'static str;
    fn infer(&self, rgb8: &[u8], w: u32, h: u32, cancel: &CancellationToken) -> Result<Vec<f32>, ParseError>;
}

/// SDF anti-alias raster; tham số theo IOD (plan §2.4).
pub struct PolygonStyle { pub dilate_iod: f32, pub feather_iod: f32 }
pub trait PolygonRasterizer {
    fn raster(&self, poly: &[[f32; 2]] /*local px*/, style: &PolygonStyle, iod_local_px: f32, w: u32, h: u32) -> Vec<u8>;
    fn circle(&self, c: [f32; 2], r: f32, feather: f32, w: u32, h: u32) -> Vec<u8>;
}

/// Tinh biên: joint bilateral M01 (không guided filter — RISK-018), chạy nhiều plane chung trọng số (plan §2.6).
/// Kết quả từng plane phải bằng `JointBilateral::smooth` (TC-UNIT-PARSE-004); GPU WGSL khớp CPU (TC-INT-PARSE-005).
pub fn joint_bilateral_multi(planes: &mut [&mut [f32]], guide_oklab: &[[f32; 3]], w: u32, h: u32, sigma_s_px: f32) { unimplemented!() }

/// Skin cổ điển (cấp Reduced/Basic) — mẫu từ skin_sample_patches của chính mặt.
#[derive(Debug, Clone, Copy)]
pub struct SkinColorModel { pub mu_ab: [f32; 2], pub sigma_ab: [[f32; 2]; 2], pub l_lo: f32, pub l_hi: f32, pub k: f32, pub from_fixed_ycbcr: bool }
pub trait ClassicSkinModel {
    fn fit(&self, oklab_samples: &[[f32; 3]]) -> Option<SkinColorModel>; // None nếu < 200 mẫu hợp lệ
    fn prob(&self, m: &SkinColorModel, oklab: &[[f32; 3]]) -> Vec<f32>;
}

/// Điều phối A03.
pub trait PersonParsingService: Send + Sync {
    fn capability(&self) -> Capability; // theo gate M02 + model sẵn có
    fn parse(&self, src: &dyn AnalysisSource, img: &AnalysisImage, faces: &FaceSet, opts: &ParseOptions, cancel: &CancellationToken) -> Result<MaskSet, ParseError>;
}

/// A04: lấy mask ở level/tile đích (song tuyến + joint bilateral), halo tự tính, không seam.
pub struct RenderRegion { pub level: u8, pub x: u32, pub y: u32, pub w: u32, pub h: u32 } // của M01 (`mask::coord`)
pub trait MaskRefine: Send + Sync {
    fn mask_at(&self, set: &MaskSet, class: MaskClass, face: Option<&FaceId>, region: RenderRegion, cancel: &CancellationToken) -> Result<Vec<u8>, ParseError>;
    fn halo_px(&self, level: u8) -> u32;
}

// ───────────────────── Hàm thuần (test trước) ─────────────────────
pub fn fuse_probs(global: &[f32], rois: &[(&[f32], &[f32] /*weight map*/)], w_g: f32, c: usize) -> Vec<f32> { unimplemented!() } // Σ_c = 1
pub fn roi_weight(r_inf: f32) -> f32 { unimplemented!() } // smoothstep(1, 0.8, r)
pub fn face_skin_compose(p_fs: &[f32], protect: &[f32], p_hair: &[f32]) -> Vec<f32> { unimplemented!() }
pub fn teeth_prob(oklab: &[[f32; 3]], mouth_inner: &[u8]) -> Vec<f32> { unimplemented!() }
pub fn plane_confidence(alpha: &[u8], maxprob: Option<&[f32]>, face_quality_factor: f32) -> f32 { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("ai")] Ai,              // E_MODEL_REQUIRED | E_MODEL_INTEGRITY | E_AI_FAILED (map từ AiError M02)
    #[error("no face")] NoFace,     // E_NO_FACE (chỉ task face_parts)
    #[error("cancelled")] Cancelled,
    #[error("bad cache")] BadCache, // cache hỏng → miss, không lộ ra UI
}

// Bất biến:
// 1. Không hàm nào nhận DevelopParams ⇒ chỉnh develop không đổi MaskSet.
// 2. fuse_probs: mọi pixel Σ_c P = 1 ± 1e-5, P ∈ [0,1].
// 3. face_skin ≤ 1 − protect (từng pixel) ⇒ leakage polygon = 0 theo định nghĩa (leakage đo thực tế do polygon lệch nhãn).
// 4. CPU: parse() hai lần ⇒ to_bytes() bit-identical.
