//! SPEC-P08 T-P08-01: kiểu LUT và `LookParamsGpu` (khớp `struct LookParams` trong look.wgsl).
//! Clean-room: Adobe Cube LUT Specification 1.0 (2013); Kasson et al. 1995 (tetrahedral).

/// Giới hạn cứng của parser/resampler LUT (SPEC-P08 plan §2).
pub struct LutLimits;
impl LutLimits {
    pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
    pub const MAX_LINE_BYTES: usize = 1024;
    pub const MIN_3D: u32 = 2;
    pub const MAX_3D: u32 = 129;
    /// > 65 ⇒ resample tetrahedral về 65³ (DEC-060).
    pub const MAX_3D_NATIVE: u32 = 65;
    pub const MIN_1D: u32 = 2;
    pub const MAX_1D: u32 = 65_536;
    pub const HALD_MIN_LEVEL: u32 = 2;
    pub const HALD_MAX_LEVEL: u32 = 16;
    pub const GPU_CACHE_LUTS: usize = 4;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut1d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// len = size.
    pub data: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lut3d {
    pub size: u32,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// len = size³, index = r + g*N + b*N².
    pub data: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CubeFile {
    pub title: Option<String>,
    pub shaper: Option<Lut1d>,
    /// Ít nhất một trong hai là `Some`.
    pub lut3d: Option<Lut3d>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum LutError {
    #[error("lut invalid: {reason:?} (line {line:?})")]
    Invalid {
        reason: LutErrorReason,
        line: Option<u32>,
    },
    #[error("hald invalid: {0}")]
    Hald(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LutErrorReason {
    TooLarge,
    LineTooLong,
    UnknownKeyword,
    DuplicateKeyword,
    SizeOutOfRange,
    CountMismatch,
    NonFinite,
    BadNumber,
    BadDomain,
    ConflictingDomain,
    MissingSize,
}

/// Khớp `LookParams` trong `shaders/color/look.wgsl` (64 B).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LookParamsGpu {
    /// 0
    pub domain_min: [f32; 4],
    /// 16
    pub domain_max: [f32; 4],
    /// 32
    pub amount: f32,
    /// 36
    pub skin_k: f32,
    /// 40
    pub size3d: u32,
    /// 44 (0 = không shaper)
    pub size1d: u32,
    /// 48 (0 srgb, 1 rec709_g24, 2 log)
    pub input_space: u32,
    /// 52
    pub has_mask: u32,
    /// 56
    pub enabled: u32,
    /// 60 (0 lut, 1 color_stack; REQ-P08-30)
    pub skin_scope: u32,
}

const _: () = assert!(core::mem::size_of::<LookParamsGpu>() == 64);
