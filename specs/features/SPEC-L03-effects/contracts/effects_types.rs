//! Contract (Draft) — SPEC-L03 N16 effects. Nguồn thật: `crates/literaw-pipeline/src/nodes/n16_effects/`
//! và mở rộng `DevelopParams.effects` của SPEC-P02 (qua CHG). Không biên dịch trong repo spec.

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct EffectsParams {
    pub grain: GrainParams,
    pub vignette: VignetteParams,
    pub glow: GlowParams,
    pub halation: HalationParams,
    pub rays: RaysParams,     // mới (CHG P02)
    pub leak: LeakParams,     // mới (CHG P02)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GrainParams {
    pub amount: f32,    // 0..100, x-literaw.amount = lerp
    pub size: f32,      // 0..100, mặc định 25
    pub roughness: f32, // 0..100, mặc định 50
    #[serde(default)]
    pub seed: u32,      // mới; 0 = từ fast_hash; x-literaw.amount = discrete, preset class = never (không mang seed qua ảnh)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum VignetteStyle { #[default] Exposure, Paint }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VignetteParams {
    pub amount: f32,     // −100..100
    pub midpoint: f32,   // 0..100 (50)
    pub feather: f32,    // 0..100 (50)
    pub roundness: f32,  // −100..100 (0)
    #[serde(default)] pub style: VignetteStyle,   // mới, discrete
    #[serde(default)] pub highlights: f32,        // mới, 0..100 (0), lerp
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlowMode { #[default] Bloom, Orton }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GlowParams {
    pub amount: f32,     // 0..100
    pub radius: f32,     // 0..100 (30)
    pub threshold: f32,  // 0..100 (70)
    #[serde(default)] pub mode: GlowMode,  // mới, discrete
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HalationParams {
    pub amount: f32,     // 0..100
    pub radius: f32,     // 0..100 (40)
    #[serde(default = "d80")] pub threshold: f32, // mới, 0..100 (80)
}
fn d80() -> f32 { 80.0 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RaysParams {
    pub amount: f32,     // 0..100 (0)
    pub length: f32,     // 0..100 (50)
    pub threshold: f32,  // 0..100 (75)
    pub decay: f32,      // 0..100 (50)
    pub x: f32,          // 0..1 khung O chuẩn hóa cạnh dài (0.5) — preset class opt_in? → never (vị trí theo ảnh), xem L01 amount-rules
    pub y: f32,          // 0..1 (0.2)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum LeakBlend { #[default] Screen, Add }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LeakParams {
    pub amount: f32,                 // 0..100
    pub texture_id: Option<String>,  // "builtin:<name>" | "k_<16hex>"
    pub blend: LeakBlend,
    pub rotation: u16,               // 0|90|180|270
    pub flip: bool,
    pub scale: f32,                  // 0.5..2 (1)
    pub offset_x: f32,               // −1..1 (0)
    pub offset_y: f32,               // −1..1 (0)
}

/// Uniform GPU cho N16 (std140, 16 B căn). Kích thước kiểm bằng test `size_of`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct EffectsUniform {
    pub enable_mask: u32,      // bit0 glow, 1 halation, 2 rays, 3 leak, 4 vignette, 5 grain
    pub grain_seed: u32,
    pub grain_cell_px: f32,    // c
    pub grain_kappa: f32,      // κ cho level hiện tại
    pub grain_w: [f32; 4],     // w0..w2, A
    pub grain_octaves: u32,
    pub vignette_style: u32,
    pub vignette_q: f32,
    pub vignette_m: f32,
    pub vignette_w: f32,
    pub vignette_a: f32,
    pub vignette_h: f32,
    pub _pad0: f32,
    pub vignette_s: [f32; 2],
    pub view_size_px: [f32; 2], // W_V, H_V ở L0
    pub glow_gain: f32,
    pub glow_mode: u32,
    pub halation_gain: f32,
    pub rays_gain: f32,
    pub halation_tint: [f32; 4],
    pub leak_alpha: f32,
    pub leak_blend: u32,
    pub leak_rot_flip: u32,
    pub leak_scale: f32,
    pub leak_offset: [f32; 2],
    pub _pad1: [f32; 2],
}

/// Lưới tọa độ khung V trên miền N16 (REQ-L03-03).
pub struct ViewCoordMap {
    pub grid: u32,                  // 129
    pub data: Vec<[f32; 2]>,        // grid² điểm (px L0 khung V)
    pub view_size_px: [f32; 2],
    pub key: u64,                   // hash(geometry, lens.distortion, orientation, dims)
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LeakTextureInfo {
    pub id: String,
    pub builtin: bool,
    pub name_key: Option<String>,   // effects.leak.texture.<name> khi builtin
    pub file_name: Option<String>,  // khi người dùng thêm (chỉ tên, không đường dẫn)
    pub width: u32,
    pub height: u32,
}

pub const LEAK_USER_MAX_DIM: u32 = 8192;
pub const LEAK_USER_MAX_BYTES: u64 = 64 << 20;
pub const LEAK_STORE_MAX_DIM: u32 = 2048;
pub const LEAK_BUILTIN_DIM: u32 = 1024;
pub const RAYS_SAMPLES: u32 = 48;
pub const VIEW_COORD_GRID: u32 = 129;
