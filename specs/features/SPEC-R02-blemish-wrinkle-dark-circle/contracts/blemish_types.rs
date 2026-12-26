// SPEC-R02 v1. Rust types là nguồn sinh schema/TS khi triển khai (DEC-012).
// Crate đích: literaw-retouch::{blemish, skin::dark_circle} (CPU tham chiếu) + literaw-gpu/shaders/retouch (LoG WGSL).
// Heal dùng thẳng trait HealEngine của SPEC-M06 (heal_types.rs, REQ-M06-18), không có cổng riêng của R02.
#![allow(dead_code, unused_variables)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlemishKind {
    Acne,
    DarkSpot,
    Mole,
    Scar,
    FreckleField,
}

/// Đề xuất qua IPC, chỉ ở bộ nhớ phiên. Khi triển khai, Debug phải che tọa độ (REQ-R02-25).
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlemishProposal {
    pub id: String,      // blemish-rules.md §2
    pub face_id: String, // 16 hex thường (M03)
    pub x: f32,
    pub y: f32, // khung O, chuẩn hóa [0,1]
    pub r: f32, // đơn vị W_f
    pub kind: BlemishKind,
    pub score: f32,
    pub keep_default: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetectOptions {
    pub sensitivity: u8, /*0..=100*/
    pub keep_moles: bool,
    pub keep_freckles: bool,
}

/// Lớp `type:"blemish"`: một lớp mỗi mặt; `face_ref` và `ai` ở phong bì lớp (DEC-151).
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BlemishLayerParams {
    pub amount: u8,      // 0..=100, mặc định 100
    pub sensitivity: u8, // 0..=100, mặc định 50
    pub keep_moles: bool,
    pub keep_freckles: bool,
    pub spots: Vec<BlemishSpot>, // tối đa 1000
}
/// `selected = true`: đã áp, bắt buộc có `src`. `selected = false`: người dùng bỏ chọn rõ ràng.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BlemishSpot {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub kind: BlemishKind,
    pub selected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<SpotSource>,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpotSource {
    pub x: f32,
    pub y: f32,
} // tâm nguồn, khung O chuẩn hóa

/// Lớp `type:"dark_circle"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DarkCircleParams {
    pub amount: u8,
}

/// Mặc định tự động theo level và Context Profile (spec §6.1).
#[derive(Debug, Clone, PartialEq)]
pub struct R02Defaults {
    pub kinds: Vec<BlemishKind>,
    pub dark_circle: Option<u8>,
}
/// None: không tạo lớp R02 (level 0 hoặc `newborn`). `context_id` không biết dùng mặc định level.
pub fn level_defaults(level: u8, context_id: Option<&str>) -> Option<R02Defaults> {
    unimplemented!()
}

// ───────────── Lõi tính toán ─────────────
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disk {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
}

/// Chọn nguồn patch (REQ-R02-10). Hàm thuần, test trước (TC-UNIT-BLM-004).
/// `others` là mọi ứng viên của mặt trong lần dò, kể cả điểm không được chọn.
pub fn choose_source(
    target: Disk,
    skin: &[f32],
    protect: &[f32],
    others: &[Disk],
    w: u32,
    h: u32,
) -> Option<Disk> {
    unimplemented!()
}

#[derive(Debug, thiserror::Error)]
pub enum BlemishError {
    #[error("no face")]
    NoFace,
    #[error("face too small")]
    FaceTooSmall,
    #[error("no reference patch")]
    NoReference,
    #[error("cancelled")]
    Cancelled,
    #[error("heal engine: {0}")]
    Heal(String),
}

// Hoãn sau v1: WrinkleParams (FR-085), BlemishClassifier (IMP-AI-010), engine LaMa, điểm `manual`.
