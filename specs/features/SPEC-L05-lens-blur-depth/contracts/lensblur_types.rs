// DRAFT — SPEC-L05 contract. Nguồn sự thật = Rust types (DEC-012); JSON Schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-core::params::lens_blur (tham số), literaw-pipeline::depth (DepthProvider), literaw-gpu::kernels::lens_blur (WGSL).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror.
#![allow(dead_code, unused_variables)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FocusMode { #[default] Subject, Point }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DepthSource { #[default] Layers, AiDepth }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApertureShape { #[default] Circle, Blades }

/// Section `lens_blur` của DevelopParams (schema-extension.md §1). amount = 0 ⇒ bỏ N15B (bit-identical).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LensBlurParams {
    pub amount: f32,              // 0..100
    pub focus_mode: FocusMode,
    pub focus_x: f32, pub focus_y: f32, // 0..1 khung O (DEC-061)
    pub focal_range: f32,         // 0..100
    pub depth_source: DepthSource,
    pub bg_near: f32,             // 0..100
    pub gradient_mask_id: Option<String>, // tham chiếu mask linear M01
    pub focus_strokes: Option<String>,    // lrs1 (DEC-062)
    pub blur_strokes: Option<String>,     // lrs1
    pub shape: ApertureShape,
    pub blades: u8,               // 5..=9
    pub blade_rotation: f32,      // 0..360 độ
    pub highlight_boost: f32,     // 0..100
    pub highlight_threshold: f32, // 0..100
    pub feather_px: f32,          // 0..8 (@ cạnh dài 6000, tỉ lệ)
}

pub mod consts {
    pub const R_MAX_FRAC_LONG_EDGE: f32 = 0.025; // [ƯỚC LƯỢNG] DEC-124 (đề xuất)
    pub const LAYERS_K: u32 = 8;                 // [ƯỚC LƯỢNG]
    pub const SHARP_COC_PX: f32 = 0.5;
    pub const NORM_WEIGHT_MIN: f32 = 1e-3;
    pub const HIGHLIGHT_GAIN_MAX: f32 = 4.0;
}

/// Uniform WGSL (64 B; kiểm offset bằng naga reflect).
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LensBlurUniforms {
    pub r_max_px: f32, pub amount: f32, pub focal_range: f32, pub d_focus: f32,
    pub highlight_gain: f32, pub highlight_threshold: f32, pub feather_px: f32, pub blade_rotation_rad: f32,
    pub blades: u32, pub shape: u32, pub layer_k: u32, pub image_w: u32,
    pub image_h: u32, pub tile_x: u32, pub tile_y: u32, pub _pad: u32,
}

/// Bản đồ độ sâu tương đối (analysis space khung O), chỉ trong bộ nhớ/cache.
pub struct DepthMap { pub w: u32, pub h: u32, pub data: Vec<u16> /* R16 unorm, 0 = gần */ }

#[derive(Debug, thiserror::Error)]
pub enum DepthError {
    #[error("model độ sâu không khả dụng")] ModelUnavailable,
    #[error("chưa có mask chủ thể")] SubjectPending,
    #[error("không có chủ thể/gradient/nét")] NoDepthHint,
}

/// depth-sources.md — `layers` luôn có; `ai` chỉ khi LicenseGate cho phép (DEC-121 đề xuất).
pub trait DepthProvider {
    fn source(&self) -> DepthSource;
    fn cache_key(&self, p: &LensBlurParams) -> [u8; 32];
    fn depth(&self, p: &LensBlurParams) -> Result<DepthMap, DepthError>;
}
