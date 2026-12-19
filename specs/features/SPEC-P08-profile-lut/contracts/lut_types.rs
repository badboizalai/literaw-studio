//! Contract SPEC-P08 — Look/Profile LUT (N13). Kiểu Rust là nguồn (DEC-012).
//! Clean-room: Adobe Cube LUT Specification 1.0 (2013); Kasson, Nin, Plouffe, Hafner 1995 (tetrahedral).

pub const LOOK_IMPL_VERSION: &str = "look-v1.0";

pub struct LutLimits;
impl LutLimits {
    pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
    pub const MAX_LINE_BYTES: usize = 1024;
    pub const MIN_3D: u32 = 2;
    pub const MAX_3D: u32 = 129;
    pub const MAX_3D_NATIVE: u32 = 65; // > 65 ⇒ resample tetrahedral về 65³ (DEC-060)
    pub const MIN_1D: u32 = 2;
    pub const MAX_1D: u32 = 65_536;
    pub const HALD_MIN_LEVEL: u32 = 2;
    pub const HALD_MAX_LEVEL: u32 = 16;
    pub const GPU_CACHE_LUTS: usize = 4;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LutInputSpace {
    DisplaySrgb,        // mặc định cho .cube nhập và Hald
    DisplayRec709G24,
    SceneLogLiteraw,    // nội bộ (film sim/look dựng sẵn)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut1d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub data: Vec<[f32; 3]>, // len = size
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut3d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub data: Vec<[f32; 3]>, // len = size³, index = r + g*N + b*N²
}

#[derive(Clone, Debug, PartialEq)]
pub struct CubeFile {
    pub title: Option<String>,
    pub shaper: Option<Lut1d>,
    pub lut3d: Option<Lut3d>, // ít nhất một trong hai Some
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum LutError {
    #[error("lut invalid: {reason} (line {line:?})")]
    Invalid { reason: LutErrorReason, line: Option<u32> },
    #[error("hald invalid: {0}")]
    Hald(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LutErrorReason {
    TooLarge, LineTooLong, UnknownKeyword, DuplicateKeyword, SizeOutOfRange,
    CountMismatch, NonFinite, BadNumber, BadDomain, ConflictingDomain, MissingSize,
}

pub mod cube {
    use super::*;
    /// REQ-P08-01/02. Không panic; cấp phát ≤ 4× kích thước khai báo.
    pub fn parse(_bytes: &[u8]) -> Result<CubeFile, LutError> { unimplemented!() }
    /// REQ-P08-14. Số f32 shortest round-trip; LF.
    pub fn write(_f: &CubeFile) -> String { unimplemented!() }
}

pub mod hald {
    use super::*;
    /// REQ-P08-03. `pixels` RGB đã chuẩn hóa [0,1], ảnh vuông cạnh `side` = L³.
    pub fn from_image(_side: u32, _pixels: &[[f32; 3]]) -> Result<Lut3d, LutError> { unimplemented!() }
}

/// REQ-P08-05: tetrahedral, phá hòa r>g>b bằng `>=`. Affine-exact.
pub fn tetra(_l: &Lut3d, _e: [f32; 3]) -> [f32; 3] { unimplemented!() }
pub fn lerp1d(_l: &Lut1d, _e: [f32; 3]) -> [f32; 3] { unimplemented!() }
/// REQ-P08-04: N > 65 ⇒ đánh giá tetrahedral tại lưới 65³.
pub fn resample(_l: &Lut3d, _n: u32) -> Lut3d { unimplemented!() }

pub mod skin {
    /// DEC-037(2), DEC-058. Trả w ∈ [0,1]; chỉ phụ thuộc sắc độ (chuẩn hóa Y=0,18) trừ cổng w_L.
    /// Lab D50 (Bradford từ D65, tái dùng `literaw_color::{cat, measure}`).
    pub struct SkinBandConsts;
    impl SkinBandConsts {
        pub const H_LO: f32 = 20.0;
        pub const H_PEAK: f32 = 48.0;
        pub const H_HI: f32 = 75.0;
        pub const C_GATE: (f32, f32) = (4.0, 8.0);
        pub const C_FADE: (f32, f32) = (45.0, 60.0);
        pub const LP_GATE_LO: (f32, f32) = (0.05, 0.12);
        pub const LP_GATE_HI: (f32, f32) = (0.97, 1.0);
        pub const Y_NORM: f32 = 0.18;
    }
    pub fn protect_weight(_x_working: [f32; 3], _mask_ai: Option<f32>) -> f32 { unimplemented!() }
}

/// Bản ghi thư viện (index.json). id: `u_<16 hex>` (người dùng) | `b_<tên>` (dựng sẵn).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LutRecord {
    pub id: String,
    pub name: String,
    pub kind: LutKind,
    pub size3d: Option<u32>,
    pub size1d: Option<u32>,
    pub input_space: LutInputSpace,
    pub source_format: LutSourceFormat,
    pub builtin: bool,
    pub imported_at: Option<String>, // RFC 3339
    pub license_note: Option<String>, // bắt buộc với builtin
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LutKind { Lut1d, Lut3d, Shaper3d }

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LutSourceFormat { Cube, HaldPng, HaldTiff, Builtin }

/// `look.skin_protect_scope` (CHG-007). Trong mã nguồn sản phẩm tái dùng trực tiếp
/// `literaw_core::params::SkinProtectScope` (không định nghĩa trùng — DEC-012).
/// `Lut` = REQ-P08-10; `ColorStack` = REQ-P08-30 (trộn về đầu vào N11).
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SkinProtectScope { #[default] Lut, ColorStack }

/// Đã phân giải từ `look.*` + thư viện.
pub struct LookResolved {
    pub chain: Vec<(std::sync::Arc<CubeFile>, LutInputSpace)>, // film_sim trước, lut người dùng sau
    pub amount: f32,       // a = amount/100 ∈ [0,2]
    pub skin_protect: f32, // k = P/100 ∈ [0,1]
    pub skin_scope: SkinProtectScope, // CHG-007 / DEC-092; thiếu ⇒ Lut
}
impl LookResolved {
    pub fn is_identity(&self) -> bool { self.chain.is_empty() || self.amount == 0.0 }
    /// CPU tham chiếu cho `skin_scope = Lut` theo plan §2.2.
    pub fn apply(&self, _x: [f32; 3], _mask_ai: Option<f32>) -> [f32; 3] { unimplemented!() }
    /// CPU tham chiếu cho cả hai scope; khi `skin_scope = ColorStack`, trộn về `x11` theo REQ-P08-30.
    pub fn apply_with_color_stack(&self, _x13_in: [f32; 3], _x11_in: [f32; 3], _mask_ai: Option<f32>) -> [f32; 3] { unimplemented!() }
}

/// Khớp `LookParams` trong look_uniforms.wgsl (64 B).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LookParamsGpu {
    pub domain_min: [f32; 4],   // 0
    pub domain_max: [f32; 4],   // 16
    pub amount: f32,            // 32
    pub skin_k: f32,            // 36
    pub size3d: u32,            // 40
    pub size1d: u32,            // 44 (0 = không shaper)
    pub input_space: u32,       // 48 (0 srgb, 1 rec709_g24, 2 log)
    pub has_mask: u32,          // 52
    pub enabled: u32,           // 56
    pub skin_scope: u32,        // 60 (0 lut, 1 color_stack; REQ-P08-30)
}
const _: () = assert!(core::mem::size_of::<LookParamsGpu>() == 64);
