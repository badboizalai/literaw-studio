// DRAFT — SPEC-R02 contract. Rust types là nguồn sự thật (DEC-012); schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-retouch::blemish (CPU tham chiếu) + literaw-gpu::kernels::blemish (LoG/Frangi WGSL).
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlemishKind { Acne, DarkSpot, Mole, Scar, FreckleField, Manual }

/// Đề xuất (IPC; chỉ điểm chọn/bỏ chọn thủ công được lưu sidecar).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BlemishProposal {
    pub id: String,          // blake3(faceId ‖ x,y lượng tử 1e-4 ‖ kind)[..12]
    pub face_id: String,
    pub x: f32, pub y: f32,  // analysis space chuẩn hóa [0,1]
    pub r: f32,              // đơn vị W_f
    pub kind: BlemishKind,
    pub score: f32,
    pub keep_default: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DetectOptions { pub sensitivity: u8 /*0..=100*/, pub keep_moles: bool, pub keep_freckles: bool, pub face_ids: Option<Vec<String>> }

/// Lớp `type:"blemish"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BlemishLayerParams {
    pub amount: u8,                   // 0..=100
    pub sensitivity: u8,
    pub keep_moles: bool, pub keep_freckles: bool,
    pub engine: HealEngine,
    pub spots: Vec<BlemishSpot>,      // chỉ điểm chọn hoặc bỏ chọn thủ công
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BlemishSpot { pub id: String, pub x: f32, pub y: f32, pub r: f32, pub kind: BlemishKind, pub selected: bool, pub user: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HealEngine { Patch, Lama }

/// Lớp `type:"wrinkle"`: r_w = amount/100·(1 − keep/100), kẹp 0,9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WrinkleParams { pub amount: u8, pub keep: u8 }
/// Lớp `type:"dark_circle"`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DarkCircleParams { pub amount: u8 }

pub fn wrinkle_factor(p: &WrinkleParams) -> f32 { ((p.amount as f32 / 100.0) * (1.0 - p.keep as f32 / 100.0)).min(0.9) }

// ───────────── Cổng ─────────────
pub trait BlemishDetector: Send + Sync {
    fn detect(&self, face: &FaceCtx, opts: &DetectOptions, cancel: &CancellationToken) -> Result<Vec<BlemishProposal>, BlemishError>;
}
/// Bộ phân loại tùy chọn (IMP-AI-010); chỉ tồn tại khi qua LicenseGate.
pub trait BlemishClassifier: Send + Sync {
    fn classify(&self, patches32: &[[f32; 32 * 32 * 3]]) -> Result<Vec<(BlemishKind, f32)>, BlemishError>;
}
/// Cổng tới engine heal của SPEC-M06 (đề xuất). Tất định; hỗ trợ tile + halo.
pub trait SkinHealPort: Send + Sync {
    fn heal_disk(&self, target: Disk, source: Disk, engine: HealEngine, tile: TileRef) -> Result<HealPatch, BlemishError>;
}
#[derive(Debug, Clone, Copy)] pub struct Disk { pub cx: f32, pub cy: f32, pub r: f32 }
pub struct FaceCtx; pub struct TileRef; pub struct HealPatch; pub struct CancellationToken;

/// Chọn nguồn patch (REQ-R02-10) — hàm thuần, test trước (TC-UNIT-BLM-004).
pub fn choose_source(target: Disk, skin: &[f32], protect: &[f32], others: &[Disk], w: u32, h: u32) -> Option<Disk> { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum BlemishError {
    #[error("no face")] NoFace,
    #[error("face too small")] FaceTooSmall,
    #[error("no reference patch")] NoReference,
    #[error("cancelled")] Cancelled,
    #[error("heal engine: {0}")] Heal(String),
}
