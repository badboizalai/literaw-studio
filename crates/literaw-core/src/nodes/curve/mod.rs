//! SPEC-P06 — Tone curve (N09): kiểu, hằng số và layout GPU. Thuật toán nằm ở các task sau.

use bytemuck::{Pod, Zeroable};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::params::Curve;

pub mod bake;
pub mod key;
pub mod lerp;
pub mod node;
pub mod parametric;
pub mod pchip;

pub use bake::{CurveResolved, lut_lookup};

pub const CURVE_IMPL_VERSION: &str = "crv-v1.0";
pub const LUT_SIZE: usize = 4096;
pub const MAX_POINTS: usize = 16;

#[derive(Debug, Clone, Copy)]
pub struct CurveConsts {
    /// Biên độ parametric (plan §2.5). Chuẩn v1; đóng băng trước Beta S8 (Q-P06-04).
    pub lambda: f64,
    /// b = fade_k · lift/100 (plan §2.6). Chuẩn v1; đóng băng trước Beta S8 (Q-P06-04).
    pub fade_k: f64,
}
pub const CURVE_CONSTS: CurveConsts = CurveConsts {
    lambda: 0.2,
    fade_k: 0.20,
};

/// Đồng nhất khi mọi mảng điểm rỗng, parametric = 0 và lift_blacks = 0 (REQ-P06-10).
/// splits không ảnh hưởng khi các hệ số a đều bằng 0.
#[must_use]
pub fn is_identity(c: &Curve) -> bool {
    let p = &c.parametric;
    c.rgb.is_empty()
        && c.r.is_empty()
        && c.g.is_empty()
        && c.b.is_empty()
        && p.highlights == 0
        && p.lights == 0
        && p.darks == 0
        && p.shadows == 0
        && c.lift_blacks == 0
}

/// Uniform 32 B; khớp `CurveParams` trong crates/literaw-gpu/shaders/color/curve.wgsl (naga: TC-UNIT-CRV-007).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CurveParamsGpu {
    /// (has_curve 0/1, clamp_count_enable 0/1, lut_size 4096, impl 1)
    pub flags: [u32; 4],
    /// (y_max, v_max, 0, 0)
    pub consts: [f32; 4],
}
const _: () = assert!(core::mem::size_of::<CurveParamsGpu>() == 32);

/// Mẫu đường cong cho UI (IPC `curve_sample`, REQ-P06-12). Derive `specta::Type` thêm ở task IPC.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CurveSamples {
    /// 257 giá trị F∘C_rgb∘P tại i/256.
    pub rgb: Vec<f32>,
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
}
