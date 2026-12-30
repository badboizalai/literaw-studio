//! SPEC-M06 — kiểu hợp đồng Heal / Clone / Remove (v1).
//! Clean-room: Pérez et al. 2003; Wexler et al. 2007; Barnes et al. 2009.
//! Khung O lưu theo EXIF nguồn; cặp toạ độ chuẩn hóa theo từng trục, bán kính và offset theo cạnh dài.

use serde::{Deserialize, Serialize};

pub const MAX_OPS: usize = 1_000;
pub const MAX_RADIUS_L: f32 = 0.25;
pub const MAX_REMOVE_AREA_FRAC: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealMode { Heal, Clone, Remove }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoveEngine { Classic }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HealShape {
    /// Chấm tròn: tâm (khung O, chuẩn hóa), bán kính theo ℓ.
    Spot { c: [f32; 2], r: f32 },
    /// Nét cọ: chuỗi `lrs1` của M01 (contracts/stroke-encoding.md), bán kính theo ℓ.
    Stroke { strokes: Vec<String>, r: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePicked { Auto, Manual }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HealSource {
    /// Offset nguồn − đích, khung O chuẩn hóa theo ℓ (độc lập độ phân giải).
    pub offset: [f32; 2],
    pub picked: SourcePicked,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HealOp {
    pub id: String,             // ULID
    pub mode: HealMode,
    pub shape: HealShape,
    pub feather: f32,           // 0..=100
    pub opacity: f32,           // 0..=1
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<HealSource>,   // bắt buộc với Heal/Clone
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<RemoveEngine>, // bắt buộc với Remove
}

/// Ảnh ROI RGB tuyến tính f32, 3 kênh xen kẽ, trong không gian của đầu vào node.
pub struct RoiImage { pub w: u32, pub h: u32, pub px: Vec<f32> }
/// Alpha đích (profile feather × opacity) cùng kích thước ROI.
pub struct RoiAlpha { pub w: u32, pub h: u32, pub a: Vec<f32> }

#[derive(Debug, thiserror::Error)]
pub enum HealError {
    #[error("invalid argument: {path}: {reason}")]
    InvalidArg { path: String, reason: String, max: Option<f64> },
    #[error("cancelled")]
    Cancelled,
    #[error("out of memory")]
    Oom,
}

pub struct SourcePickParams<'a> {
    pub op_id: &'a str,
    pub center_px: [f32; 2],
    pub radius_px: f32,
    /// Vùng cấm (đích của thao tác khác, protect M04), alpha ≥ 0,5 = cấm.
    pub forbidden: Option<&'a RoiAlpha>,
}

pub struct PoissonParams { pub rel_tol: f64, pub max_vcycles: u32 }
impl Default for PoissonParams {
    fn default() -> Self { Self { rel_tol: 1e-4, max_vcycles: 20 } }
}

pub struct ClassicInpaintParams {
    pub patch: u32,          // 7
    pub coarse_hole_r: u32,  // 3 px
    pub em_iters_coarse: u32,// 10
    pub em_iters_fine: u32,  // 4
    pub pm_iters: u32,       // 4
    pub gamma: f32,          // 1.3
    pub block: u32,          // 64 — khối cố định, lịch Jacobi
}

pub trait CancelToken { fn is_cancelled(&self) -> bool; }

/// API thuần dùng chung với R02 (REQ-M06-18).
pub trait HealEngine {
    fn pick_source(&self, img: &RoiImage, p: &SourcePickParams, cancel: &dyn CancelToken)
        -> Result<[f32; 2], HealError>;
    fn clone(&self, img: &RoiImage, alpha: &RoiAlpha, offset_px: [f32; 2]) -> Result<RoiImage, HealError>;
    fn heal(&self, img: &RoiImage, alpha: &RoiAlpha, offset_px: [f32; 2], p: &PoissonParams,
            cancel: &dyn CancelToken) -> Result<RoiImage, HealError>;
    fn remove_classic(&self, img: &RoiImage, hole: &RoiAlpha, op_id: &str, p: &ClassicInpaintParams,
                      cancel: &dyn CancelToken) -> Result<RoiImage, HealError>;
}

// P02 sở hữu HealEnvelope, HEAL_IMPL_VERSION và các hàm heal_op_keys,
// heal_patch_key, heal_dirty_ops trong literaw_core::graph::registry.
