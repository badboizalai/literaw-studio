//! SPEC-P10 geometry (N17, D4, crop) — khung kiểu theo contract `geom_types.rs` (DEC-012).
//! Ánh xạ S↔C↔O↔P↔V, fit/rotate crop và orientation nằm ở các task sau (T-P10-02…).

use crate::optics::LensResolved;

pub mod crop;
pub mod frames;
pub mod map;
pub mod orientation;

pub const GEOM_IMPL: &str = "geo-v1.0";

pub struct GeomConsts;
impl GeomConsts {
    pub const MATCH_THRESHOLD: f32 = 0.8;
    pub const MATCH_TIE_EPS: f32 = 0.02;
    pub const CROP_TOLERANCE: f32 = 0.96;
    /// chốt Q-P10-06 (UX rà soát trước khi mở cờ geom.perspective)
    pub const PERSPECTIVE_MAX_DEG: f64 = 30.0;
    /// chốt Q-P10-06
    pub const DEFAULT_F35_MM: f64 = 28.0;
    pub const DIAG_35MM: f64 = 43.27;
    pub const VIGNETTE_GAIN_MIN: f32 = 0.125;
    pub const VIGNETTE_GAIN_MAX: f32 = 8.0;
    pub const AUTO_CA_RANGE: (f32, f32) = (0.998, 1.002);
    pub const AUTO_CA_STEP: f32 = 1e-5;
    pub const NEWTON_MAX_ITERS: u32 = 8;
    pub const NEWTON_TOL_PX: f64 = 1e-4;
    pub const W_MIN: f64 = 1e-3;
    pub const LANCZOS_A: f32 = 3.0;
    pub const LANCZOS_MAX_RADIUS_PX: f32 = 12.0;
    pub const FIT_EDGE_SAMPLES: u32 = 64;
    pub const DB_MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
}

/// Nhóm D4. m = ma trận ±1 (hoán vị) trên tọa độ tâm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orientation {
    pub m: [[i8; 2]; 2],
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
    specta::Type,
)]
#[serde(rename_all = "camelCase")]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub angle_deg: f64,
}

/// Bản đồ tổng hợp S ↔ C ↔ O ↔ P ↔ V (plan §2.2).
/// `out_size` là kích thước đầu ra cuối cùng đã tính `out_scale` từ resize P12 (DEC-046, Q-P10-09).
pub struct GeomMap {
    pub src_size: (u32, u32),
    pub out_size: (u32, u32),
    pub out_scale: f64,
    pub lens: Option<LensResolved>,
    pub orient: Orientation,
    pub h: [[f64; 3]; 3],
    pub h_inv: [[f64; 3]; 3],
    pub crop: CropRect,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VignetteParamsGpu {
    pub center: [f32; 2], // 0  tâm S (px)
    pub r_norm: f32,      // 8
    pub v: f32,           // 12
    pub k: [f32; 4],      // 16 (k1,k2,k3,_)
    pub enabled: u32,     // 32
    // Tên khớp contract/WGSL (`_pad`), không đổi để giữ layout.
    #[allow(clippy::pub_underscore_fields)]
    pub _pad: [u32; 3], // 36
}
const _: () = assert!(core::mem::size_of::<VignetteParamsGpu>() == 48);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WarpParamsGpu {
    pub crop_center: [f32; 2], // 0   khung P (px)
    pub crop_half: [f32; 2],   // 8
    pub out_size: [f32; 2],    // 16
    pub cos_t: f32,            // 24
    pub sin_t: f32,            // 28
    pub h_inv: [[f32; 4]; 3],  // 32  mat3x3 (cột, đệm 16 B) → 48 B
    pub orient_inv: [f32; 4],  // 80  ma trận 2×2 (a,b,c,d) P/O → C
    pub o_center: [f32; 2],    // 96
    pub c_center: [f32; 2],    // 104
    pub dist_coef: [f32; 4],   // 112 (a,b,c,_) | (k1,_,_,_) | (k1,k2,_,_)
    pub tca_r: [f32; 4],       // 128 (b,c,v,_) | (k,_,_,_)
    pub tca_b: [f32; 4],       // 144
    pub r_norm: f32,           // 160
    pub dist_s: f32,           // 164
    pub s_auto: f32,           // 168
    pub dist_model: u32,       // 172 0 none,1 ptlens,2 poly3,3 poly5
    pub tca_model: u32,        // 176 0 none,1 linear,2 poly3
    pub filter_mode: u32,      // 180 0 bilinear,1 lanczos3
    pub support: f32,          // 184 bán kính Lanczos tối đa (px S)
    pub src_w_h: u32,          // 188 (W_S | H_S << 16) — chỉ để kẹp biên
}
const _: () = assert!(core::mem::size_of::<WarpParamsGpu>() == 192);
