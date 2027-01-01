// SPEC-R05 contract (Approved — CHG-0089, CHG-0093). Nguồn sự thật = Rust types (DEC-012); JSON Schema/TS sinh bằng gen-contracts.
// Crate đích: literaw-retouch::liquify (TPS, số đo — CPU f64) + literaw-gpu::nodes::retouch_liquify (resample WGSL).
// Không unwrap() trong code sản phẩm; lỗi qua thiserror. Tham số số nguyên (DEC-078).
#![allow(dead_code, unused_variables)]

use serde::{Deserialize, Serialize};
use schemars::JsonSchema;

const fn default_true() -> bool { true }

// ───────────────────── Tham số lớp (sidecar `retouch.layers[]`) ─────────────────────
/// `type:"liquify_face"` — một lớp/mặt, gắn `face_ref` (`literaw_io::sidecar::FaceRef`, DEC-151).
/// Giá trị −100..=100 (`smile` 0..=100); `protect_lines` mặc định `true` (REQ-R05-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyFaceParams {
    #[serde(default)] pub eye_size: i8,
    #[serde(default)] pub eye_distance: i8,
    #[serde(default)] pub face_width: i8,
    #[serde(default)] pub jaw_vline: i8,
    #[serde(default)] pub chin: i8,
    #[serde(default)] pub nose_width: i8,
    #[serde(default)] pub nose_length: i8,
    #[serde(default)] pub mouth_size: i8,
    #[serde(default)] pub smile: i8,
    #[serde(default = "default_true")] pub protect_lines: bool,
}

impl Default for LiquifyFaceParams {
    fn default() -> Self {
        Self {
            eye_size: 0, eye_distance: 0, face_width: 0, jaw_vline: 0, chin: 0,
            nose_width: 0, nose_length: 0, mouth_size: 0, smile: 0,
            protect_lines: true,
        }
    }
}

/// `type:"liquify_manual"` — toàn ảnh; lưới dịch ngược 1/8 (`warp-math.md` §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LiquifyManualParams {
    pub grid_w: u16, pub grid_h: u16,
    pub codec: String,  // "f16q64+zstd+base64url"
    pub data: String,   // ≤ 1 MiB (≤ 1_398_102 ký tự base64url)
}

// ───────────────────── Trần tuyệt đối (liquify-models.md §3) — đổi chỉ qua CHG ─────────────────────
pub mod abs_caps {
    pub const EYE_SIZE: f32 = 0.15; pub const EYE_DISTANCE_IOD: f32 = 0.03; pub const FACE_WIDTH_W: f32 = 0.05;
    pub const JAW_VLINE_W: f32 = 0.05; pub const CHIN_LC: f32 = 0.09; pub const NOSE_WIDTH: f32 = 0.12;
    pub const NOSE_LENGTH: f32 = 0.06; pub const MOUTH_SIZE: f32 = 0.10; pub const SMILE_MW: f32 = 0.04;
    pub const ID_DRIFT_MAX: f32 = 0.05;          // DEC-081
    pub const JACOBIAN_MIN: f32 = 0.25; pub const JACOBIAN_MAX: f32 = 4.0;
    pub const MANUAL_MAX_SHORT_EDGE: f32 = 0.15;
}
/// Trần theo level cho nguồn tự động (DEC-080, DEC-081, spec §6.1): [disp_max_pct (IOD), eye_pct, id_drift].
pub const LEVEL_CAPS: [[f32; 3]; 4] = [[0.0, 0.0, 0.0], [2.0, 3.0, 0.015], [4.0, 5.0, 0.025], [5.0, 6.0, 0.035]];

// ───────────────────── Số đo cho R06 (liquify-models.md §4) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Limited { Fold, Identity }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyMetrics {
    pub face_id: String,                // M03, 16 ký tự hex thường
    pub active: bool,
    pub eye_pct: [f32; 3],              // trái, phải, max abs
    pub eye_distance_pct: f32, pub face_width_pct: f32, pub jaw_pct: f32, pub chin_pct: f32,
    pub nose_width_pct: f32, pub nose_length_pct: f32, pub mouth_pct: f32, pub smile_pct: f32,
    pub disp_max_pct: f32,              // 100·max ‖q_i − p_i‖ / IOD (DEC-080)
    pub id_drift: f32, pub asym_pct: f32, pub embed_sim: Option<f32>, // None ở v1 (Q2)
    pub line_bend_max_px: f32, pub line_bend_count: u32,
    pub lambda_eff: f32, pub limited: Vec<Limited>,
}

/// Số đo đường thẳng nền cấp ảnh (cho liquify tay ngoài mặt; cấp vào R06 `GuardInputs.image_line_bend_count`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImageLiquifyMetrics {
    pub image_line_bend_max_px: f32,
    pub image_line_bend_count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Caps { pub disp_max_pct: Option<f32>, pub eye_pct: Option<f32>, pub part_pct: Vec<(String, f32)>, pub id_drift: Option<f32> }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScaleResult { pub lambda: f32, pub before: LiquifyFaceParams, pub after: LiquifyFaceParams }

// ───────────────────── Liquify tay IPC DTO (theo mẫu nét cọ M01) ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LiquifyBrushTool { Push, Pucker, Bloat, Reconstruct }

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LiquifyDab {
    pub x: f32, pub y: f32, pub dx: f32, pub dy: f32,
}

// ───────────────────── Lõi tính toán ─────────────────────
#[derive(Debug, Clone, Copy, PartialEq)] pub struct V2 { pub x: f64, pub y: f64 }
pub struct FaceFrame { pub c: V2, pub x_hat: V2, pub y_hat: V2, pub w: f64, pub h: f64, pub iod: f64 }
pub struct ControlSet { pub p: Vec<V2>, pub q: Vec<V2> } // q = p + d; neo có q = p
pub struct FieldGrid { pub face_id: String, pub frame: FaceFrame, pub n: u16 /*65*/, pub u: Vec<[f32; 2]>, pub lambda_eff: f32, pub limited: Vec<Limited> }

pub trait WarpField: Send + Sync {
    fn frame(&self, landmarks_px: &[V2], iris: [V2; 2]) -> Result<FaceFrame, LiquifyError>;
    fn controls(&self, frame: &FaceFrame, landmarks_px: &[V2], p: &LiquifyFaceParams) -> Result<ControlSet, LiquifyError>;
    fn solve(&self, frame: &FaceFrame, c: &ControlSet, protect: Option<&LineSet>) -> Result<FieldGrid, LiquifyError>;
    fn metrics(&self, frame: &FaceFrame, landmarks_px: &[V2], field: &FieldGrid, manual: Option<&ManualGrid>, lines: &LineSet) -> LiquifyMetrics;
}
pub struct LineSet { pub segments: Vec<[V2; 2]> /*analysis px*/, pub analysis_to_export: f64 }
pub struct ManualGrid { pub w: u16, pub h: u16, pub u: Vec<[f32; 2]> }

// Hàm thuần (test trước — TC-UNIT-LIQ-002..011)
pub struct Tps { /* hệ số TPS làm trơn của b(v) − v */ }
impl Tps {
    pub fn new(frame: &FaceFrame, c: &ControlSet) -> Self { unimplemented!() }
    pub fn displacement(&self, v: V2) -> V2 { unimplemented!() } // gồm falloff
}
/// Trường B-spline áp lên ảnh; `forward` = nghịch đảo số của `v + displacement(v)`.
pub struct FieldSpline { /* hệ số (n+2)² */ }
impl FieldSpline {
    pub fn new(grid: &FieldGrid) -> Self { unimplemented!() }
    pub fn displacement(&self, v: V2) -> V2 { unimplemented!() }
    pub fn forward(&self, p: V2) -> V2 { unimplemented!() }
}
pub fn falloff(r: f64) -> f64 { 1.0 - { let t = ((r - 0.75) / 0.25).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) } }
pub fn jacobian_ok(grid: &FieldGrid) -> bool { unimplemented!() } // 257² điểm, đạo hàm B-spline
pub fn procrustes_rms(p: &[V2], q: &[V2]) -> f64 { unimplemented!() }
pub fn scale_to_caps(params: &LiquifyFaceParams, caps: &Caps, measure: impl Fn(&LiquifyFaceParams) -> LiquifyMetrics) -> Result<ScaleResult, ScaleError> { unimplemented!() }
pub fn detect_lines(luma: &[f32], w: u32, h: u32, person_excl: &[f32], min_len_px: f32) -> Vec<[V2; 2]> { unimplemented!() }

#[derive(Debug, thiserror::Error)]
pub enum ScaleError { #[error("unknown part in caps: {0}")] UnknownPart(String) }

#[derive(Debug, thiserror::Error)]
pub enum LiquifyError {
    #[error("no landmarks")] NoLandmarks,
    #[error("face profile")] FaceProfile,
    #[error("face too small")] FaceTooSmall,
    #[error("face cut by frame")] FaceCutByFrame,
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
