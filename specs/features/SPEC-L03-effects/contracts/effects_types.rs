//! Hợp đồng v1 — SPEC-L03 N16. Sketch, không biên dịch trong repo spec.
//! Kiểu params có nguồn tại crates/literaw-core/src/params/mod.rs và sinh schema P02.
//! Chỉ ba lá đánh dấu «delta CHG» được bổ sung sau khi CHG liên spec được duyệt.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub grain: Grain,
    pub vignette: EffVignette,
    pub glow: Glow,
    pub halation: Halation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Grain {
    pub amount: i16,    // 0..100, mặc định 0
    pub size: i16,      // 0..100, mặc định 25
    pub roughness: i16, // 0..100, mặc định 50
    pub seed: u32,      // delta CHG; 0 = FastHash, Amount: discrete, preset: never
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EffVignette {
    pub amount: i16,     // −100..100, mặc định 0
    pub midpoint: i16,   // 0..100, mặc định 50
    pub feather: i16,    // 0..100, mặc định 50
    pub roundness: i16,  // −100..100, mặc định 0
    pub highlights: i16, // delta CHG; 0..100, mặc định 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlowMode {
    #[default]
    Bloom,
    Orton,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Glow {
    pub amount: i16,    // 0..100, mặc định 0
    pub radius: i16,    // 0..100, mặc định 30
    pub threshold: i16, // 0..100, mặc định 70
    pub mode: GlowMode, // delta CHG; mặc định bloom
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Halation {
    pub amount: i16, // 0..100, mặc định 0
    pub radius: i16, // 0..100, mặc định 40
}

/// Uniform N16, 96 byte; test so offset/kích thước WGSL qua naga.
#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct EffectsUniform {
    pub enable_mask: u32,     // bit 0 glow, 1 halation, 2 vignette, 3 grain
    pub grain_seed: u32,
    pub grain_cell_px: f32,   // c
    pub grain_kappa: f32,     // κ cho footprint hiện tại
    pub grain_w: [f32; 4],    // w0..w2 (0 ở octave bỏ), A
    pub view_size_px: [f32; 2], // W_V, H_V ở L0
    pub vignette_s: [f32; 2],
    pub vignette_q: f32,
    pub vignette_m: f32,
    pub vignette_w: f32,
    pub vignette_a: f32,
    pub vignette_h: f32,
    pub glow_gain: f32,
    pub glow_mode: u32, // 0 bloom, 1 orton
    pub halation_gain: f32,
    pub halation_tint: [f32; 4],
}

/// Lưới V dựng theo miền S ở L0. Node giữ cache lưới riêng với đầu ra per-tile.
pub struct ViewCoordMap {
    pub data: Vec<[f32; 2]>, // VIEW_COORD_GRID² điểm (px L0 khung V)
    pub view_size_px: [f32; 2],
}

pub const VIEW_COORD_GRID: u32 = 129;
pub const HALATION_THRESHOLD: i16 = 80;
