// SPEC-R03 contract. Rust types là nguồn sự thật (DEC-012).
// Crate đích: literaw-retouch::tone (CPU tham chiếu) + literaw-gpu/shaders/retouch (WGSL).
// Trọng số: literaw_color::skin::protect_weight(x_working, Some(alpha_skin)) của SPEC-P08.
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

const fn default_keep_flush() -> u8 { 40 }
const fn default_apply_to() -> ApplyTo { ApplyTo::AllSkin }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TonePreset { Keep, CoolWhite, WarmWhite, Cream, Honey }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApplyTo { AllSkin, FaceOnly }

/// Lớp `type:"skin_even"` (REQ-R03-02..04).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinEvenParams {
    #[schemars(range(max = 100))]
    pub amount: u8,
    #[serde(default = "default_keep_flush")]
    #[schemars(range(max = 100))]
    pub keep_flush: u8,
    #[serde(default)]
    #[schemars(range(max = 100))]
    pub body_match: u8,
}
/// Lớp `type:"skin_redness"` (REQ-R03-05).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinRednessParams {
    #[schemars(range(max = 100))]
    pub amount: u8,
    #[serde(default = "default_keep_flush")]
    #[schemars(range(max = 100))]
    pub keep_flush: u8,
}
/// Lớp `type:"skin_tone"` (REQ-R03-06..09).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkinToneParams {
    pub preset: TonePreset,
    #[schemars(range(max = 100))]
    pub amount: u8,
    #[serde(default = "default_apply_to")]
    pub apply_to: ApplyTo,
}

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

/// Ứng viên Oklab trước kiểm trần Lab D50 (TC-UNIT-SKIN-074/075).
pub fn apply_tone_lch(l: f32, c: f32, h_deg: f32, w: f32, a: f32, p: PresetDef) -> (f32, f32, f32) { unimplemented!() }
/// Ước lượng A hiệu lực ban đầu. Candidate phải được đo lại theo tone-presets.md §2.
pub fn effective_amount(requested: f32, predicted_mean_dl_star_at_1: f32, caps: &ToneCaps) -> f32 { unimplemented!() }
