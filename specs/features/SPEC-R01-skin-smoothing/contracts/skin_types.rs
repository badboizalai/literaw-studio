// SPEC-R01 v1. Rust types là nguồn sinh schema/TS khi triển khai (DEC-012).
// Crate đích: literaw-retouch::skin (CPU tham chiếu) + literaw-gpu/shaders/retouch (WGSL).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror.
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

// ───────────────────── Tham số lớp (sidecar `retouch.layers[]`) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkinMode { Highpass, Freqsep, NeutralGray, Ai } // Ai: chỉ đọc và render fallback, không có backend v1.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DnbScale { Fine, Medium, Coarse } // σ_R = 0,015 / 0,03 / 0,06 · W_f

/// Lớp `type:"skin_smooth"` (REQ-R01-04..07). Các mức phần trăm là u8 0–100.
/// Decoder yêu cầu mode, amount và texture cho lớp chuẩn. Các trường tùy chọn thiếu
/// dùng giá trị Default bên dưới; đọc bí danh cũ theo plan §5 trước khi validate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkinSmoothParams {
    pub mode: SkinMode,
    pub amount: u8,        // 0..=100, s = amount/100
    pub texture: u8,       // 0..=100, g_P = 1 − s·(1 − texture/100)
    pub dnb: u8,           // 0..=100, cường độ chế độ C (g = 0,9·dnb/100)
    pub fs_low: u8,        // 0..=100 (chế độ B)
    pub fs_high: u8,       // 0..=100 (chế độ B)
    pub fs_radius: f32,    // 0,5..=2,0, bước 0,05
    pub dnb_scale: DnbScale,
    pub dnb_burn: u8,      // 0..=100, w_db khi D_eff > 0
    pub dnb_contour: u8,   // 0..=100, p
}
impl Default for SkinSmoothParams {
    fn default() -> Self { // = level 2 (REQ-R01-08, spec §6.1)
        Self { mode: SkinMode::Highpass, amount: 35, texture: 70, dnb: 30, fs_low: 80, fs_high: 60,
               fs_radius: 1.0, dnb_scale: DnbScale::Medium, dnb_burn: 70, dnb_contour: 50 }
    }
}

/// Lớp `type:"dnb_manual"` (REQ-R01-18). Mặc định skin_only = true khi thiếu trường.
/// Dùng codec lrs1 và raster M01 qua adapter core, với r = radius, feather/100,
/// flow_pct/100, density = 1, erase = auto_mask = false, pressure = None.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DnbManualParams { pub skin_only: bool, pub strokes: Vec<DnbStroke> }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DnbStroke { pub sign: DnbSign, pub flow_pct: f32 /*0,5..=10*/, pub radius: f32 /*(0, 0,25], theo cạnh dài khung O*/, pub feather: u8, pub pts: String }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DnbSign { Dodge, Burn }

/// Mặc định theo retouch level (Concept §4.2). level 0 ⇒ None (không tạo lớp).
pub fn level_defaults(level: u8, ctx_smoothing_pct: Option<u8>) -> Option<SkinSmoothParams> { unimplemented!() }
pub const LEVEL_CAP: [u8; 4] = [0, 20, 35, 50];
pub const TRS_MIN: [f32; 4] = [1.00, 0.75, 0.55, 0.40];

// ───────────────────── Số đo cho R06 (skin-common.md §5) ─────────────────────
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkinMetrics {
    pub face_id: String,
    pub trs: f32, pub trs_reliable: bool,
    pub entropy_ratio: f32, pub chroma_var_ratio: f32, pub uneven_reduction: f32,
    pub mean_dl: f32,                      // Oklab
    pub mean_dlab: [f32; 3],               // ΔL*, Δh_ab (°), ΔC*ab — Lab D50
    pub face_neck_de: Option<[f32; 2]>,    // trước, sau
    pub smoothing_pct: u8, pub level_effective: u8, pub mode: Option<SkinMode>,
    // R02
    pub blemish_healed: u32, pub heal_area_pct: f32, pub wrinkle_factor: f32, pub dark_circle_dl: f32,
    // R03
    pub tone_preset: Option<String>, pub tone_amount: u8,
}

// ───────────────────── Lõi tính toán ─────────────────────
/// Dải thô của ROI chuẩn dùng chung giữa các mức render (skin-common.md §4).
pub struct BandSet {
    pub face_id: String, pub w_f_px: f32, pub roi: Roi, pub scale: f32,
    pub b1: Vec<u16>, pub b2: Vec<u16>, pub r: Vec<u16>, pub h_s: Vec<u16>, // Bit-pattern f16.
    pub sigma_t: f32, pub sigma_m: f32, pub sigma_d: f32,
}
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Roi { pub x: u32, pub y: u32, pub w: u32, pub h: u32 }

pub trait SkinSmoother: Send + Sync {
    fn prepare(&self, l: &[f32], w: u32, h: u32, skin: &[f32], w_f_px: f32, p: &SkinSmoothParams) -> Result<BandSet, SkinError>;
    /// ΔL cho một tile (đã có halo). Chế độ đã phân giải sang A/B/C trước khi gọi.
    fn delta_l(&self, bands: &BandSet, l_tile: &[f32], skin_tile: &[f32], roi: Roi, p: &SkinSmoothParams) -> Result<Vec<f32>, SkinError>;
}
pub trait SkinMetricsProvider: Send + Sync { fn metrics(&self, face_id: &str) -> Result<SkinMetrics, SkinError>; }

// Hàm thuần (test trước — TC-UNIT-SKIN-001..005)
pub fn normalized_gaussian(x: &[f32], s: &[f32], w: u32, h: u32, sigma_px: f32) -> Vec<f32> { unimplemented!() }
pub fn robust_sigma(x: &[f32], weight: &[f32]) -> f32 { unimplemented!() } // 1,4826·MAD
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 { let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn trs(p_in: &[f32], p_out: &[f32], alpha_cheek: &[f32]) -> f32 { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum SkinError {
    #[error("no face")] NoFace,
    #[error("face too small")] FaceTooSmall,
    #[error("mask low confidence")] LowConfidence,
    #[error("cancelled")] Cancelled,
    #[error("gpu: {0}")] Gpu(String),
}

// ───────────────────── GPU (WGSL, 64 B, WGSL dùng năm u32 scalar liên tiếp cho padding) ─────────────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinSmoothUniforms {
    pub s: f32, pub g_p: f32, pub w_low: f32, pub w_high: f32,
    pub g_dnb: f32, pub sigma_t: f32, pub sigma_m: f32, pub sigma_d: f32,
    pub opacity: f32, pub roi_scale: f32, pub mode: u32, pub _pad: [u32; 5],
}
