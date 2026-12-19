//! SPEC-P06 — Phác thảo kiểu Tone curve (N09). Status: Approved (v0.2).
//! Vị trí: crates/literaw-color/src/curvespace.rs, crates/literaw-core/src/nodes/curve/*.rs,
//!         crates/literaw-core/src/params/validate.rs (nhánh curve),
//!         crates/literaw-app/src/develop/curve_commands.rs + crates/literaw-app/src/ipc/{commands,mod}.rs
//! Tham số người dùng: DevelopParams.curve (SPEC-P02 params/2, `literaw_core::params`) — KHÔNG thêm trường.
//! Hằng số v1 nằm trong `CurveConsts` (đóng băng trước Beta S8 — Q-P06-04); đổi giá trị ⇒ tăng `CURVE_IMPL_VERSION`.

use bytemuck::{Pod, Zeroable};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

use literaw_color::drt::DrtV1; // SPEC-P05
use literaw_core::params::{Curve, CurvePoints}; // SPEC-P02 params/2

pub const CURVE_IMPL_VERSION: &str = "crv-v1.0";
pub const LUT_SIZE: usize = 4096;
pub const MAX_POINTS: usize = 16;

#[derive(Debug, Clone, Copy)]
pub struct CurveConsts {
    /// Biên độ parametric (plan §2.5). Chuẩn v1; đóng băng trước Beta S8 (Q-P06-04).
    pub lambda: f64, // 0.2
    /// b = fade_k · lift/100 (plan §2.6). Chuẩn v1; đóng băng trước Beta S8 (Q-P06-04).
    pub fade_k: f64, // 0.20
}
pub const CURVE_CONSTS: CurveConsts = CurveConsts { lambda: 0.2, fade_k: 0.20 };

// ───────────── Không gian đường cong Π (REQ-P06-01/-02) — literaw-color::curvespace ─────────────
pub mod curvespace {
    use super::*;
    /// Trạng thái cần để giải ngược: hệ số tỉ lệ s ≥ 1 và phần dư âm r (≤ 0) trong không gian inset.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Residual { pub s: f32, pub r: [f32; 3] }
    /// x (working Rec.2020 linear) → q (sRGB-encoded display, mở rộng lẻ). Non-finite → 0.
    pub fn encode(drt: &DrtV1, x: [f32; 3]) -> ([f32; 3], Residual) { unimplemented!() }
    /// q' → x'. Kẹp w ∈ [0, y_max]; trả cờ `clamped`.
    pub fn decode(drt: &DrtV1, q: [f32; 3], res: Residual) -> ([f32; 3], bool) { unimplemented!() }
    /// Độ sáng cảm nhận vô hướng dùng chung P07/P08/P09: E(min(T(clamp(Y, 0, v_max)), y_max)), Y = Rec.2020 luminance.
    pub fn perceptual_luma(drt: &DrtV1, x: [f32; 3]) -> f32 { unimplemented!() }
    /// Nghịch đảo vô hướng Ψ⁻¹ cho SPEC-P09 (N10D): T⁻¹(min(E⁻¹(clamp(p, 0, 1)), y_max)).
    pub fn perceptual_luma_inv(drt: &DrtV1, p: f32) -> f32 { unimplemented!() }
}

// ───────────── PCHIP (REQ-P06-03) ─────────────
#[derive(Debug, Clone, PartialEq)]
pub struct Pchip { xs: Vec<f64>, ys: Vec<f64>, ds: Vec<f64> }
impl Pchip {
    /// `pts` đã qua validate P02 (x tăng nghiêm ngặt, 2..=16 điểm, trong [0,1]). Rỗng ⇒ None (đồng nhất).
    pub fn new(pts: &CurvePoints) -> Option<Self> { unimplemented!() }
    pub fn eval(&self, x: f64) -> f64 { unimplemented!() }
    pub fn is_non_decreasing_data(&self) -> bool { unimplemented!() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CurveError {
    #[error("max_items")] TooManyPoints,
    #[error("single_point")] SinglePoint,
    #[error("strictly_increasing")] NotStrictlyIncreasing,
    #[error("out_of_range")] OutOfRange,
    #[error("non_finite")] NonFinite,
}
/// Kiểm tra dùng trong `literaw_core::params::validate` (REQ-P06-04); không từ chối y giảm (Q-P06-02).
/// Trả (index điểm lỗi đầu tiên nếu là lỗi phần tử, lỗi); ánh xạ sang `ParamError` ở `validate.rs`.
pub fn check_points(pts: &CurvePoints) -> Result<(), (usize, CurveError)> { unimplemented!() }

// ───────────── Parametric (REQ-P06-05) ─────────────
#[derive(Debug, Clone, PartialEq)]
pub struct ParametricCurve { inner: Option<Pchip> /* None khi mọi a = 0 */ }
impl ParametricCurve {
    /// Nhận `i16` khớp `literaw_core::params::Parametric` (dải đã validate: -100..=100).
    pub fn new(highlights: i16, lights: i16, darks: i16, shadows: i16, splits: [f32; 3], k: &CurveConsts) -> Self { unimplemented!() }
    pub fn eval(&self, q: f64) -> f64 { unimplemented!() }
}

// ───────────── Resolve + bake (REQ-P06-06/-07/-10) ─────────────
#[derive(Debug, Clone, PartialEq)]
pub struct CurveResolved {
    pub parametric: ParametricCurve,
    pub rgb: Option<Pchip>,
    pub ch: [Option<Pchip>; 3],
    pub fade_b: f64,
}
impl CurveResolved {
    pub fn from_params(c: &Curve, k: &CurveConsts) -> Self { unimplemented!() }
    /// true ⇒ node N09 bị bỏ qua (REQ-P06-10).
    pub fn is_identity(&self) -> bool { unimplemented!() }
    /// L_c(q) = C_c(F(C_rgb(P(q)))) — f64 tham chiếu.
    pub fn eval_channel(&self, c: usize, q: f64) -> f64 { unimplemented!() }
    /// 3 × 4096 f32, thứ tự [R..., G..., B...].
    pub fn bake(&self) -> Box<[f32; 3 * LUT_SIZE]> { unimplemented!() }
}
/// Tra LUT với nội suy/ngoại suy tuyến tính (plan §2.7) — CPU reference cho WGSL.
pub fn lut_lookup(lut: &[f32], channel: usize, q: f32) -> f32 { unimplemented!() }

// ───────────── Amount lerp_points (REQ-P06-11) ─────────────
pub fn lerp_points(a: &CurvePoints, b: &CurvePoints, t: f32) -> CurvePoints { unimplemented!() }

// ───────────── IPC (REQ-P06-12) — tauri-specta (DEC-162: không dùng #[specta::specta]) ─────────────
#[derive(Debug, Clone, Serialize, Deserialize, Type, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurveSamples {
    /// 257 giá trị F∘C_rgb∘P tại i/256.
    pub rgb: Vec<f32>,
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
}
// Đăng ký trong `crates/literaw-app/src/ipc/commands.rs` (collect_commands! tại ipc/mod.rs), bọc `ipc_guard`.
// DTO đầu vào `CurveSampleInput` (cùng cấu trúc `literaw_core::params::Curve`, derive `specta::Type` trong literaw-app).
// #[tauri::command] pub async fn curve_sample(curve: CurveSampleInput) -> Result<CurveSamples, IpcError>

// ───────────── GPU (bytemuck) — khớp contracts/curve_uniforms.wgsl ─────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct CurveParamsGpu {
    /// (has_curve 0/1, clamp_count_enable 0/1, lut_size 4096, impl 1)
    pub flags: [u32; 4],
    /// (y_max, v_max, 0, 0) — M_in/T dùng chung DrtParams (binding của Mega-Pass)
    pub consts: [f32; 4],
} // size 32
const _: () = assert!(core::mem::size_of::<CurveParamsGpu>() == 32);
