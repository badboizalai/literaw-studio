//! Contract (Approved, CHG-0028) — SPEC-M01 Mask engine. Nguồn sự thật = Rust (DEC-012); JSON Schema
//! `mask.schema.json` và TS types sinh bằng schemars / tauri-specta (gen-contracts).
//! Đích: `literaw-core::params::mask` (kiểu) · `literaw-core::mask` (traits CPU) ·
//! `literaw-gpu::nodes::mask` (struct WGSL, bytemuck).
#![forbid(unsafe_code)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MAX_MASKS: usize = 32; // REQ-P02-07
pub const MAX_COMPONENTS: usize = 15; // ngoài thành phần gốc (REQ-M01-01)
pub const MAX_POINTS_PER_STROKE: usize = 4096;
pub const MAX_STROKES_PER_COMPONENT: usize = 2000;
pub const MAX_COLOR_SAMPLES: usize = 5;
pub const STROKE_BUDGET_WARN: usize = 1_572_864; // 1,5 MiB
pub const STROKE_BUDGET_MAX: usize = 2_097_152; // 2 MiB (REQ-M01-18)

/// Toạ độ khung O chuẩn hóa [0,1]² (REQ-M01-02).
pub type UvO = [f32; 2];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
// Không `deny_unknown_fields`: serde không hỗ trợ cùng `flatten`, và trường lạ của bản mới phải giữ (REQ-M01-01);
// tài liệu vẫn lưu `masks: Vec<Value>` (P02) — kiểu này chỉ dùng để validate/đánh giá.
pub struct Mask {
    /// `^m[0-9a-z]{1,15}$` (phong bì P02).
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>, // ≤ 64 ký tự, do người dùng đặt
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>, // tên mặc định qua i18n (DEC-007)
    /// Thành phần gốc (giữ `type` của phong bì P02).
    #[serde(flatten)]
    pub base: Shape,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Component>, // ≤ 15
    #[serde(default)]
    pub refine: Refine,
    /// 0..=100 → σ = 0,02·(f/100)² ℓ (REQ-M01-12).
    #[serde(default)]
    pub feather: u8,
    #[serde(default)]
    pub invert: bool,
    /// 0..=100 (density của mask).
    #[serde(default = "d100")]
    pub opacity: u8,
    #[serde(default = "dtrue")]
    pub enabled: bool,
    #[serde(default)]
    pub adjust: LocalAdjust,
}
fn d100() -> u8 {
    100
}
fn dtrue() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    /// `raster` = kết quả "Gộp nét" (REQ-M01-18), α khởi đầu A₀ của các nét sau; không phải `type`
    /// riêng để giữ enum `mask_envelope` P02 (CHG-0028).
    Brush {
        #[serde(default)]
        strokes: Vec<Stroke>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raster: Option<RasterData>,
    },
    Linear {
        p0: UvO,
        p1: UvO,
    },
    Radial {
        c: UvO,
        rx: f32,
        ry: f32,
        angle_deg: f32,
        edge: f32,
    },
    Luminance {
        lo: f32,
        hi: f32,
        smooth: f32,
    },
    Color {
        samples: Vec<OklabSample>,
        range: f32,
        smooth: f32,
    },
    Ai {
        ai: AiRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        face_ref: Option<serde_json::Value>,
    }, // face_ref cấp mask (DEC-151)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
// Không `deny_unknown_fields` (dùng `flatten`) — xem `Mask`.
pub struct Component {
    /// `^c[0-9a-z]{1,15}$`
    pub cid: String,
    pub op: CombineOp,
    #[serde(flatten)]
    pub shape: Shape,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "d100")]
    pub opacity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CombineOp {
    Add,
    Subtract,
    Intersect,
}

/// REQ-M01-10 — đại số xác suất.
#[inline]
pub fn combine(op: CombineOp, a: f32, b: f32) -> f32 {
    let r = match op {
        CombineOp::Add => a + b - a * b,
        CombineOp::Subtract => a * (1.0 - b),
        CombineOp::Intersect => a * b,
    };
    r.clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    /// Bán kính đơn vị ℓ (theo cạnh dài khung O), (0, 0.25].
    pub r: f32,
    /// 0..=1: phần vành mềm (REQ-M01-08).
    pub feather: f32,
    /// (0, 1].
    pub flow: f32,
    /// (0, 1] — trần α trong một nét.
    pub density: f32,
    #[serde(default)]
    pub erase: bool,
    #[serde(default)]
    pub auto_mask: bool,
    #[serde(default)]
    pub pressure: PressureMap,
    /// `lrs1:<base64url>` — contracts/stroke-encoding.md.
    pub pts: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PressureMap {
    #[default]
    None,
    Size,
    Flow,
    SizeFlow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RasterData {
    pub w: u32,
    pub h: u32,
    pub fmt: String,  /* "r8" */
    pub data: String, /* "zst1:" */
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OklabSample {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AiCapability {
    Full,
    Lite,
    Cpu,
}

/// Tham chiếu mask AI (M04 `mask-format.md` §6, M05 `ipc-seg.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AiRef {
    /// 'face_parts' | 'person' (M04) | 'subject' | 'sky' | 'person_seg' (M05)
    pub task: String,
    pub classes: Vec<String>,
    /// `id@version` khớp models.lock (DEC-001); `classic@<impl>` cho đường cổ điển.
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<AiCapability>,
    // `face_ref` không nằm ở đây: thuộc cấp mask (anh em `ai`) — DEC-151, REQ-P13-28.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maskset_hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct Refine {
    #[serde(default)]
    pub contrast: f32, /* 0..1 */
    #[serde(default)]
    pub smooth: f32, /* 0..1 */
}

/// FR-072. Mọi trường mặc định trung tính (= identity, REQ-M01-14).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LocalAdjust {
    pub exposure: f32, // −4..=4 EV
    pub contrast: i16,
    pub highlights: i16,
    pub shadows: i16,
    pub whites: i16,
    pub blacks: i16, // −100..=100
    pub temp: i16,
    pub tint: i16,
    pub saturation: i16, // −100..=100
    pub texture: i16,
    pub clarity: i16,
    pub dehaze: i16, // −100..=100
    pub sharpness: u8,
    pub noise: u8, // 0..=100
    pub color: Option<ColorTint>,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ColorTint {
    pub h: f32, /* 0..360 */
    pub s: f32, /* 0..1 */
}

// ---------- Traits (CPU tham chiếu; GPU hiện thực cùng hợp đồng) ----------

/// Vùng render: level pyramid (P11) + ROI pixel ở lưới khung S của level đó.
#[derive(Debug, Clone, Copy)]
pub struct RenderRegion {
    pub level: u8,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Ánh xạ S(level) → O chuẩn hóa (bọc `GeomMap` P10, REQ-P10-15).
pub trait CoordMap: Send + Sync {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> UvO;
    fn o_pixel_size(&self) -> [u32; 2]; // W_O, H_O ở L0
}

/// Ảnh guide trung tính (Oklab f32) — độc lập develop (REQ-M01-09).
pub trait GuideSource: Send + Sync {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError>;
}

/// Cầu nối plane AI (M04/M05 `mask_at`). `None` = chưa sẵn sàng (REQ-M01-13).
pub trait MaskSource: Send + Sync {
    fn mask_at(
        &self,
        ai: &AiRef,
        face_ref: Option<&serde_json::Value>,
        region: RenderRegion,
    ) -> Result<Option<Vec<u8>>, MaskError>;
}

pub trait StrokeRasterizer {
    /// Raster R16 (0..=65535) của danh sách nét theo đúng thứ tự (REQ-M01-08).
    fn rasterize(
        &self,
        strokes: &[Stroke],
        region: RenderRegion,
        map: &dyn CoordMap,
        guide: Option<&dyn GuideSource>,
    ) -> Result<Vec<u16>, MaskError>;
}

/// Làm mượt giữ biên — mặc định 1.0 joint bilateral, không guided filter (DEC-067/RISK-018, spec Q6).
pub trait EdgeAwareSmoother {
    fn smooth(&self, alpha: &mut [f32], guide: &[[f32; 3]], w: u32, h: u32, strength: f32);
}

pub trait MaskEval {
    /// α f32 ∈ [0,1] của một mask ở vùng render, sau toàn bộ chuỗi REQ-M01-11.
    /// `n14_input` cần cho thành phần luminance/color (Rec.2020 linear).
    fn evaluate(
        &self,
        mask: &Mask,
        region: RenderRegion,
        n14_input: &[[f32; 3]],
    ) -> Result<MaskEvalOut, MaskError>;
}
pub struct MaskEvalOut {
    pub alpha: Vec<f32>,
    pub pending_ai: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum MaskError {
    #[error("invalid argument at {path}: {reason}")]
    InvalidArg {
        path: String,
        reason: String,
        max: Option<u64>,
    },
    #[error("mask not found: {0}")]
    NotFound(String),
    #[error("stroke decode: {0}")]
    StrokeDecode(String),
    #[error("out of memory")]
    Oom,
}

// ---------- Struct GPU (WGSL, bytemuck; offset kiểm bằng naga test) ----------
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DabGpu {
    pub c: [f32; 2], // khung O, đơn vị ℓ
    pub r_eff: f32,  // ℓ
    pub flow_eff: f32,
    pub density: f32,
    pub feather: f32,
    pub stroke_idx: u32,
    pub flags: u32,      // bit0 erase, bit1 auto_mask
    pub c_ref: [f32; 4], // Oklab (w = 0)
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaskGpuParams {
    pub kind: u32, // 0 linear 1 radial 2 luminance 3 color 4 raster-tex
    pub op: u32,   // 0 add 1 subtract 2 intersect
    pub invert: u32,
    pub opacity: f32,
    pub p: [f32; 8], // tham số theo kind (p0,p1 | c,rx,ry,cos,sin,f | lo,hi,s | r,s,n)
    pub samples: [[f32; 4]; 5],
}
