// SPEC-R04 v0.2 — hợp đồng cho các task đang Todo. Nguồn sự thật = Rust types (DEC-012); JSON Schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-retouch::features (CPU tham chiếu) + literaw-gpu/shaders/retouch (WGSL).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror. Tham số sidecar: số nguyên (DEC-078).
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

// ───────────────────── Tham số lớp (sidecar `retouch.layers[]`) ─────────────────────
/// `type:"eye_enhance"` — REQ-R04-03..06.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EyeEnhanceParams {
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub brighten: u8, // 0..=100 — lòng trắng + mống mắt
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub vessel: u8,   // 0..=100 — khử mạch đỏ lòng trắng
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub detail: u8,   // 0..=100 — làm nét mi/mống mắt
}
/// `type:"teeth_whiten"` — REQ-R04-07..08.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TeethWhitenParams {
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub amount: u8,
}
/// `type:"lip_color"` — REQ-R04-10. Không bao giờ do ret_apply_auto tạo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LipColorParams {
    #[schemars(range(min = -100, max = 100), extend("default" = 0))]
    pub saturation: i8, // -100..=100 → C × (1 + 0,4·s)
    #[schemars(range(min = -100, max = 100), extend("default" = 0))]
    pub hue: i8,        // -100..=100 → Δh = 20°·s
    #[schemars(range(min = 0, max = 100), extend("default" = 0))]
    pub gloss: u8,      // 0..=100
}

/// Mặc định theo level (spec §6.1). Level 0 không tạo lớp.
pub fn level_defaults(level: u8) -> Option<(EyeEnhanceParams, TeethWhitenParams)> {
    let (brighten, vessel, detail, amount) = match level {
        1 => (10, 25, 0, 15),
        2 => (20, 40, 15, 25),
        3 => (30, 50, 25, 35),
        _ => return None,
    };
    Some((EyeEnhanceParams { brighten, vessel, detail }, TeethWhitenParams { amount }))
}
/// Trần tự động theo level (R06 `limit`, nguồn auto/preset/sync/natural) — [brighten, vessel, detail, teeth].
pub const AUTO_CAP: [[u8; 4]; 4] = [[0, 0, 0, 0], [20, 40, 15, 25], [35, 60, 30, 40], [50, 70, 40, 55]];

// ───────────────────── Hằng ứng viên Oklab (trần Lab D50 ở feature-color-math.md §5) — đổi chỉ qua CHG ─────────────────────
pub mod caps {
    pub const SCLERA_L_MAX_OK: f32 = 0.931;   // ↔ L* 92
    pub const SCLERA_DL_MAX_OK: f32 = 0.103;  // ↔ ΔL* +12
    pub const SCLERA_C_FLOOR_ABS: f32 = 0.006;
    pub const SCLERA_C_FLOOR_REL: f32 = 0.35;
    pub const VESSEL_MAX_REMOVAL: f32 = 0.8;  // ≥ 20 % còn lại
    pub const IRIS_DL_MAX_OK: f32 = 0.069;     // ↔ ΔL* +8
    pub const IRIS_CONTRAST_KEEP: f32 = 0.85;
    pub const TEETH_L_MAX_OK: f32 = 0.931;    // ↔ L* 92 (BR-013)
    pub const TEETH_DL_MAX_OK: f32 = 0.086;   // ↔ ΔL* +10
    pub const TEETH_B_FLOOR_ABS: f32 = 0.006;
    pub const TEETH_B_FLOOR_REL: f32 = 0.35;
    pub const LIP_C_GAIN: f32 = 0.4;          // ×[0,6; 1,4]
    pub const LIP_HUE_MAX_DEG: f32 = 20.0;
}

// ───────────────────── Số đo cho R06 (feature-color-math.md §6) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapHit { ScleraLMax, ScleraCFloor, IrisContrast, TeethLMax, TeethBFloor, Gamut }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FeatureSkip { TeethNotVisible, AiLowConfidence, FaceProfile, FaceTooSmall }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FeatureLayer { EyeEnhance, TeethWhiten, LipColor }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeatureNotice {
    pub face_id: String,
    #[serde(rename = "type")]
    pub layer: FeatureLayer,
    pub reason: FeatureSkip,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeatureMetrics {
    pub face_id: String,
    pub sclera_l_star: Option<[f32; 2]>, pub sclera_dl_star: Option<f32>, pub sclera_c_ratio: Option<f32>,
    pub redness_reduction: Option<f32>,
    pub iris_dl_star: Option<f32>, pub iris_contrast_ratio: Option<f32>,
    pub teeth_l_star: Option<[f32; 2]>, pub teeth_l95: Option<f32>,
    pub teeth_b_star: Option<[f32; 2]>, pub yellow_reduction: Option<f32>,
    pub teeth_vs_sclera_dl: Option<f32>,
    pub lip_dh: Option<f32>, pub lip_c_ratio: Option<f32>,
    pub cap_hits: Vec<CapHit>,
}

// ───────────────────── Lõi tính toán ─────────────────────
/// Thống kê vùng của một mặt (cache; không phụ thuộc slider) — feature-color-math.md §2.
pub struct FeatureStats {
    pub face_id: String, pub iod_px: f32,
    pub sclera: Option<RegionStats>, pub iris: Option<RegionStats>,
    pub teeth: Option<RegionStats>, pub lips: Option<RegionStats>,
    pub iris_lambda_lut: [f32; 101], // λ ứng viên theo brighten 0..=100 (REQ-R04-04)
    pub vesselness: Vec<u16>,        // plane V f16 trên ROI mắt
}
#[derive(Debug, Clone, Copy, Default)]
pub struct RegionStats { pub l_med: f32, pub a_med: f32, pub b_med: f32, pub c_med: f32, pub sigma_a: f32, pub sigma_d: f32, pub p97_l: f32, pub area_px: f32 }

pub trait FeatureRetoucher: Send + Sync {
    fn prepare(&self, oklab_roi: &[[f32; 3]], w: u32, h: u32, masks: &FeatureMasks, iod_px: f32) -> Result<FeatureStats, FeatureError>;
    /// Áp lớp trên ROI hoặc tile Oklab đã có halo và hiệu lực lớp đã kiểm ở ROI chung (§5).
    /// Opacity chuẩn hóa 0..=1. Trả số pixel chạm trần theo loại.
    fn apply(&self, stats: &FeatureStats, tile: &mut [[f32; 3]], masks: &FeatureMasks, eye: Option<&EyeEnhanceParams>,
             teeth: Option<&TeethWhitenParams>, lip: Option<&LipColorParams>, opacity: [f32; 3]) -> Result<Vec<(CapHit, u32)>, FeatureError>;
}
pub struct FeatureMasks<'a> { pub sclera: &'a [f32], pub iris: &'a [f32], pub eye: &'a [f32], pub teeth: &'a [f32], pub mouth_inner: &'a [f32], pub lips: &'a [f32] }

// Hàm thuần (test trước — TC-UNIT-EYE-001..005, TC-UNIT-TEETH-001, TC-UNIT-LIP-001)
pub fn soft_clip(x: f32, knee: f32, ceil: f32) -> f32 {
    if x <= knee { x } else { knee + (ceil - knee) * ((x - knee) / (ceil - knee)).tanh() }
}
pub fn frangi_vesselness(a: &[f32], w: u32, h: u32, sigmas_px: &[f32]) -> Vec<f32> { unimplemented!() }
pub fn gamut_map_chroma(l: f32, a: f32, b: f32) -> (f32, f32, f32) { unimplemented!() } // 12 bước nhị phân

#[derive(Debug, thiserror::Error)]
pub enum FeatureError {
    #[error("cancelled")] Cancelled,
    #[error("gpu: {0}")] Gpu(String),
}

// ───────────────────── GPU (WGSL, 64 B) ─────────────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FeatureUniforms {
    pub s_brighten: f32, pub s_vessel: f32, pub s_detail: f32, pub s_teeth: f32,
    pub lip_sat: f32, pub lip_hue_rad: f32, pub lip_gloss: f32, pub iris_lambda: f32,
    pub sclera_c_floor: f32, pub teeth_b_floor: f32, pub iod_px: f32, pub p97_l: f32,
    pub opacity_eye: f32, pub opacity_teeth: f32, pub opacity_lip: f32, pub flags: u32,
}
