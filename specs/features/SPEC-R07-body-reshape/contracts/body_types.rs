// DRAFT — SPEC-R07 contract. Nguồn sự thật = Rust types (DEC-012); JSON Schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-retouch::body (mô hình, số đo — CPU f64); warp GPU dùng chung literaw-gpu::kernels::warp (R05).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror. Tham số số nguyên (DEC-078). Toạ độ khung O chuẩn hóa (DEC-061).
#![allow(dead_code, unused_variables)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// ───────────────────── Guides (tham số người dùng nhập; KHÔNG phải keypoint model) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NormPoint { pub x: f32, pub y: f32 } // ∈ [0,1], khung O, theo cạnh dài

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContourSource { Mask, Manual }

/// body-models.md §1.1
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BodyGuides {
    pub shoulder_mid: NormPoint,
    pub ankle_mid: NormPoint,
    pub waist_s: f32, // (0,15 .. hip_s)
    pub hip_s: f32,   // (waist_s .. 0,75]
    pub waist_l: f32, pub waist_r: f32, // đơn vị B
    pub hip_l: f32, pub hip_r: f32,
    pub contour_source: ContourSource,
}

// ───────────────────── Tham số lớp (sidecar `retouch.layers[]`, type:"liquify_body") ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyBodyParams {
    pub waist: i8,      // −100..=100 (âm = thon)
    pub hips: i8,       // −100..=100
    pub legs_long: u8,  // 0..=100
    pub protect_lines: bool, // mặc định true
}
pub const MAX_BODY_LAYERS: usize = 8;

// ───────────────────── Trần tuyệt đối (body-models.md §5) — đổi chỉ qua CHG ─────────────────────
pub mod body_caps {
    pub const WAIST_W: f32 = 0.06; // tỉ lệ w_waist
    pub const HIP_W: f32 = 0.06;   // tỉ lệ w_hip
    pub const LEG_L: f32 = 0.05;   // tỉ lệ ℓ_leg
    pub const MAX_AXIS_TILT_DEG: f32 = 35.0;
    pub const MIN_B_SHORT_EDGE: f32 = 0.25;
    pub const JACOBIAN_MIN: f32 = 0.25;
    pub const JACOBIAN_MAX: f32 = 4.0;
    pub const OOB_TOL_PX: f32 = 0.5;
}

// ───────────────────── Số đo cho R06 (body-models.md §4) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BodyLimited { Fold, Frame }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BodyMetrics {
    pub layer_id: String,
    pub waist_pct: f32, pub hips_pct: f32, pub legs_pct: f32,
    pub disp_max_pct: f32,
    pub line_bend_max_px: f32, pub line_bend_count: u32,
    pub lambda_eff: f32,
    pub limited: Vec<BodyLimited>,
    pub oob_px: u32,
    pub disabled_reason: Option<String>, // key i18n `retouch.body.info_*`
}

/// Trần ngữ cảnh do R06 truyền vào (`liquify_max_pct.body`, %).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BodyCaps { pub body_pct: f32 }

#[derive(Debug, thiserror::Error)]
pub enum BodyError {
    #[error("guides không hợp lệ")] InvalidGuides,
    #[error("quá {MAX_BODY_LAYERS} lớp thân")] TooManyLayers,
    #[error("pose model không khả dụng")] ModelUnavailable,
}

/// REQ-R07-16: λ ∈ [0,1] lớn nhất để mọi số đo ≤ caps (dạng đóng vì d tuyến tính theo λ).
pub trait BodyScale {
    fn scale_to_caps(&self, metrics: &BodyMetrics, caps: BodyCaps) -> f32;
}
