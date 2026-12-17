//! DRAFT contract — SPEC-M05. Đích: `literaw-ai::seg`. Dùng lại kiểu của SPEC-M04
//! (`MaskSet`, `MaskPlane`, `MaskClass`, `Capability`, `AnalysisSource`, `FaceSet`).
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Bổ sung vào `MaskClass` của M04 (append-only, giữ mã u8 cũ trong LRMK).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegClass { Person, Subject, Sky /* Background = 1 − Subject, dẫn xuất */ }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegTask { Subject, Sky, PersonSeg }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegSource { Segmenter, Multiclass, Model, Classic }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SegOptions {
    /// ≤ 6 ROI thân người (REQ-M05-02).
    pub max_person_rois: u8,
    /// Ép đường cổ điển (test/so sánh); mặc định false.
    pub force_classic: bool,
}
impl Default for SegOptions { fn default() -> Self { Self { max_person_rois: 6, force_classic: false } } }

#[derive(Debug, Clone)]
pub struct SegPlaneMeta { pub class: SegClass, pub source: SegSource, pub confidence: f32, pub low_confidence: bool, pub suggestion_only: bool }

/// Kết quả ghi vào `MaskSet` (plane toàn cục) + metadata.
pub struct SegResult { pub planes: Vec<(SegPlaneMeta, std::sync::Arc<[u8]>)>, pub mask_w: u32, pub mask_h: u32, pub models: Vec<String>, pub impl_version: u32 }

#[derive(Debug, thiserror::Error)]
pub enum SegError {
    #[error("model required: {0}")] ModelRequired(String), // → E_MODEL_REQUIRED
    #[error("ai failed: {0}")] AiFailed(String),           // → E_AI_FAILED
    #[error("cancelled")] Cancelled,                        // → E_CANCELLED
}

pub struct CancelToken; // = CancellationToken của F04/M02

/// Điều phối task → A05. Không tự chọn provider (M02 làm).
pub trait SceneSegmenter: Send + Sync {
    fn run(&self, task: SegTask, opts: &SegOptions, cancel: &CancelToken) -> Result<SegResult, SegError>;
}

/// `classic_sky` (contracts/sky-classic.md §2). Tất định, CPU.
pub trait SkyDetector: Send + Sync {
    /// `oklab` = ảnh analysis (W×H) Oklab f32. Trả xác suất trời f32 ∈ [0,1] + confidence.
    fn detect(&self, oklab: &[[f32; 3]], w: u32, h: u32) -> (Vec<f32>, f32);
}

/// `classic_focus_saliency` (contracts/sky-classic.md §3).
pub trait SaliencyFallback: Send + Sync {
    fn subject(&self, oklab: &[[f32; 3]], w: u32, h: u32) -> (Vec<f32>, f32);
}

/// Khóa đĩa theo DEC-033 — KHÔNG gồm provider_class (khác REQ-M02-20; spec Q7).
pub fn disk_key(analysis_ctx_hash: &[u8; 32], models: &[&str], options_hash: &[u8; 32], impl_version: u32) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"A05");
    h.update(&impl_version.to_le_bytes());
    h.update(analysis_ctx_hash);
    for m in models { h.update(m.as_bytes()); h.update(b";"); }
    h.update(options_hash);
    *h.finalize().as_bytes()
}
