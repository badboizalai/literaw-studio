// DRAFT — SPEC-R03 contract. Rust types là nguồn sự thật (DEC-012).
// Crate đích: literaw-retouch::tone (CPU tham chiếu) + literaw-gpu::kernels::tone (WGSL).
// protect_weight: dùng literaw_color::skin::protect_weight của SPEC-P08 (DEC-058) — KHÔNG định nghĩa lại.
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TonePreset { Keep, CoolWhite, WarmWhite, Cream, Honey }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplyTo { AllSkin, FaceOnly }

/// Lớp `type:"skin_even"` (REQ-R03-02..04).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkinEvenParams { pub amount: u8, pub keep_flush: u8, pub body_match: u8 }
/// Lớp `type:"skin_redness"` (REQ-R03-05).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkinRednessParams { pub amount: u8, pub keep_flush: u8 }
/// Lớp `type:"skin_tone"` (REQ-R03-06..09).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkinToneParams { pub preset: TonePreset, pub amount: u8, pub apply_to: ApplyTo }

/// Hàng bảng preset (tone-presets.md §1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetDef { pub dl_x100: f32, pub dh_deg: f32, pub kappa: f32, pub highlight_soft: f32 }
pub fn preset_def(p: TonePreset) -> PresetDef { unimplemented!() }

/// Trần (tone-presets.md §2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneCaps { pub max_dh_ab: f32 /*4*/, pub c_ratio: (f32, f32) /*(0,85; 1,10)*/, pub max_mean_dl_star: f32 /*min(6, ctx)*/, pub c_floor_ok: f32 /*0,030*/, pub c_mean_floor_ab: f32 /*12*/ }

/// Tham chiếu màu theo mặt (ROI giảm mẫu, cache — skin-common.md §4).
#[derive(Debug, Clone, PartialEq)]
pub struct SkinColorStats { pub face_id: String, pub a_r: f32, pub b_r: f32, pub sigma_a: f32, pub l_face_med: f32, pub q90_l: f32, pub neck: Option<[f32; 3]> }
pub trait SkinColorRef: Send + Sync { fn stats(&self, face_id: &str) -> Result<SkinColorStats, ToneError>; }

/// Hàm thuần (test trước — TC-UNIT-SKIN-074/075).
pub fn apply_tone_lch(l: f32, c: f32, h_deg: f32, w: f32, a: f32, p: PresetDef) -> (f32, f32, f32) { unimplemented!() }
/// A hiệu lực sau khi kẹp ΔL* theo Context Profile.
pub fn effective_amount(requested: f32, predicted_mean_dl_star_at_1: f32, caps: &ToneCaps) -> f32 { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum ToneError {
    #[error("no face")] NoFace,
    #[error("body mask unavailable")] BodyMaskUnavailable,
    #[error("context blocked")] CtxBlocked,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinToneUniforms { // 48 B
    pub u_even: f32, pub keep_flush: f32, pub body_match: f32, pub rho_red: f32,
    pub a_tone: f32, pub dl: f32, pub dh_rad: f32, pub kappa: f32,
    pub hl_soft: f32, pub q90: f32, pub a_r: f32, pub b_r: f32,
}
