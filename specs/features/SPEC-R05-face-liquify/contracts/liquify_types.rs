// DRAFT — SPEC-R05 contract. Nguồn sự thật = Rust types (DEC-012); JSON Schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-retouch::liquify (MLS, số đo — CPU f64) + literaw-gpu::kernels::warp (resample WGSL).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror. Tham số số nguyên (DEC-078).
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

// ───────────────────── Tham số lớp (sidecar `retouch.layers[]`) ─────────────────────
/// `type:"liquify_face"` — một lớp/mặt, gắn `face_ref` (CHG-002). Giá trị −100..=100 (smile 0..=100).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyFaceParams {
    pub eye_size: i8, pub eye_distance: i8, pub face_width: i8, pub jaw_vline: i8, pub chin: i8,
    pub nose_width: i8, pub nose_length: i8, pub mouth_size: i8, pub smile: i8,
    pub protect_lines: bool, // mặc định true (REQ-R05-14)
}
/// `type:"liquify_manual"` — toàn ảnh; lưới dịch ngược 1/8 (warp-math.md §6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyManualParams {
    pub grid_w: u16, pub grid_h: u16,
    pub codec: String,  // "f16q64+zstd+base64url"
    pub data: String,   // ≤ 1 MiB
}

// ───────────────────── Trần tuyệt đối (liquify-models.md §3) — đổi chỉ qua CHG ─────────────────────
pub mod abs_caps {
    pub const EYE_SIZE: f32 = 0.15; pub const EYE_DISTANCE_IOD: f32 = 0.03; pub const FACE_WIDTH_W: f32 = 0.05;
    pub const JAW_VLINE_W: f32 = 0.05; pub const CHIN_H: f32 = 0.03; pub const NOSE_WIDTH: f32 = 0.12;
    pub const NOSE_LENGTH: f32 = 0.06; pub const MOUTH_SIZE: f32 = 0.10; pub const SMILE_MW: f32 = 0.04;
    pub const ID_DRIFT_MAX: f32 = 0.05;          // [ƯỚC LƯỢNG]
    pub const JACOBIAN_MIN: f32 = 0.25; pub const JACOBIAN_MAX: f32 = 4.0;
    pub const MANUAL_MAX_SHORT_EDGE: f32 = 0.15;
}
/// Trần theo level cho nguồn tự động (spec §6.1): [disp_max_pct, eye_pct, id_drift].
pub const LEVEL_CAPS: [[f32; 3]; 4] = [[0.0, 0.0, 0.0], [2.0, 3.0, 0.015], [4.0, 5.0, 0.025], [5.0, 6.0, 0.035]];

// ───────────────────── Số đo cho R06 (liquify-models.md §4) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Limited { Fold, Identity }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyMetrics {
    pub face_id: String,
    pub active: bool,
    pub eye_pct: [f32; 3],              // trái, phải, max abs
    pub eye_distance_pct: f32, pub face_width_pct: f32, pub jaw_pct: f32, pub chin_pct: f32,
    pub nose_width_pct: f32, pub nose_length_pct: f32, pub mouth_pct: f32, pub smile_pct: f32,
    pub disp_max_pct: f32,
    pub id_drift: f32, pub asym_pct: f32, pub embed_sim: Option<f32>,
    pub line_bend_max_px: f32, pub line_bend_count: u32,
    pub lambda_eff: f32, pub limited: Vec<Limited>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Caps { pub disp_max_pct: Option<f32>, pub eye_pct: Option<f32>, pub part_pct: Vec<(String, f32)>, pub id_drift: Option<f32> }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScaleResult { pub lambda: f32, pub before: LiquifyFaceParams, pub after: LiquifyFaceParams }

// ───────────────────── Lõi tính toán ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq)] pub struct V2 { pub x: f64, pub y: f64 }
pub struct FaceFrame { pub c: V2, pub x_hat: V2, pub y_hat: V2, pub w: f64, pub h: f64, pub iod: f64 }
pub struct ControlSet { pub p: Vec<V2>, pub q: Vec<V2> } // q = p + d; neo có q = p
pub struct FieldGrid { pub face_id: String, pub frame: FaceFrame, pub n: u16 /*65*/, pub u: Vec<[f32; 2]>, pub lambda_eff: f32, pub limited: Vec<Limited> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum MlsMode { Similarity, Rigid }

pub trait WarpField: Send + Sync {
    fn frame(&self, landmarks_px: &[V2], iris: [V2; 2]) -> Result<FaceFrame, LiquifyError>;
    fn controls(&self, frame: &FaceFrame, landmarks_px: &[V2], p: &LiquifyFaceParams) -> Result<ControlSet, LiquifyError>;
    fn solve(&self, frame: &FaceFrame, c: &ControlSet, mode: MlsMode, protect: Option<&LineSet>) -> Result<FieldGrid, LiquifyError>;
    fn metrics(&self, frame: &FaceFrame, landmarks_px: &[V2], field: &FieldGrid, manual: Option<&ManualGrid>, lines: &LineSet) -> LiquifyMetrics;
}
pub struct LineSet { pub segments: Vec<[V2; 2]> /*analysis px*/, pub analysis_to_export: f64 }
pub struct ManualGrid { pub w: u16, pub h: u16, pub u: Vec<[f32; 2]> }

// Hàm thuần (test trước — TC-UNIT-LIQ-002..011)
pub fn mls_similarity_inverse(c: &ControlSet, v: V2, eps: f64) -> V2 { unimplemented!() }
pub fn mls_rigid_inverse(c: &ControlSet, v: V2, eps: f64) -> V2 { unimplemented!() }
pub fn falloff(r: f64) -> f64 { 1.0 - { let t = ((r - 0.75) / 0.25).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) } }
pub fn jacobian_ok(grid: &FieldGrid, px_per_node: f64) -> bool { unimplemented!() }
pub fn procrustes_rms(p: &[V2], q: &[V2]) -> f64 { unimplemented!() }
pub fn scale_to_caps(params: &LiquifyFaceParams, caps: &Caps, metric_at_one: &LiquifyMetrics) -> ScaleResult { unimplemented!() }
pub fn detect_lines(luma: &[f32], w: u32, h: u32, person: &[f32], min_len_px: f32) -> Vec<[V2; 2]> { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum LiquifyError {
    #[error("no landmarks")] NoLandmarks,
    #[error("face profile")] FaceProfile,
    #[error("face too small")] FaceTooSmall,
    #[error("face unbound")] Unbound,
    #[error("manual grid too large")] ManualTooLarge,
    #[error("cancelled")] Cancelled,
    #[error("gpu: {0}")] Gpu(String),
}

// ───────────────────── GPU (WGSL, 48 B) ─────────────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WarpUniforms {
    pub origin: [f32; 2], pub x_hat: [f32; 2], pub scale: [f32; 2], // hệ mặt → nút lưới
    pub n: u32, pub filter: u32 /*0 bilinear, 1 lanczos2*/, pub manual_scale: [f32; 2], pub _pad: [f32; 2],
}
