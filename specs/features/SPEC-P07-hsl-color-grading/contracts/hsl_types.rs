//! SPEC-P07 — Phác thảo kiểu HSL 8 dải (N11) + Color grading (N12). Status: Approved.
//! Vị trí: crates/literaw-core/src/nodes/{hsl,grading}/*.rs, crates/literaw-app/src/develop/color_sample_commands.rs
//! Tham số người dùng: DevelopParams.{hsl, vibrance, saturation, grading} (SPEC-P02 params/2, literaw_core::params) — KHÔNG thêm trường.
//! Hằng số provisional trong `HslConsts`/`GradingConsts`; đổi ⇒ tăng HSL_IMPL_VERSION / CG_IMPL_VERSION.

use bytemuck::{Pod, Zeroable};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

use literaw_core::params::{Grading, Hsl, HslBand, Wheel}; // SPEC-P02 (params/2)

pub const HSL_IMPL_VERSION: &str = "hsl-v1.0";
pub const CG_IMPL_VERSION: &str = "cg-v1.1";

/// Thứ tự dải cố định = thứ tự trường schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Band { Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta }
pub const BAND_HSV_DEG: [f64; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 270.0, 300.0];

#[derive(Debug, Clone, Copy)]
pub struct HslConsts {
    pub hue_frac: f64,   // 0.3 — dịch tối đa = 0.3·gap (REQ-P07-05)
    pub lum_ev: f64,     // 1.0 — E_L (REQ-P07-07)
    pub gate_lo: f64,    // 0.01 — g_C (REQ-P07-04)
    pub gate_hi: f64,    // 0.04
}
pub const HSL_CONSTS: HslConsts = HslConsts { hue_frac: 0.3, lum_ev: 1.0, gate_lo: 0.01, gate_hi: 0.04 };

/// Tâm dải OkLCh (độ) tính f64 lúc khởi tạo từ BAND_HSV_DEG (REQ-P07-02) — KHÔNG chép hằng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandCenters { pub c: [f64; 8], pub gap_pos: [f64; 8], pub gap_neg: [f64; 8] }
impl BandCenters { pub fn compute() -> Self { unimplemented!() } }

/// Trọng số 8 dải (chưa nhân g_C); Σ = 1 (REQ-P07-03).
pub fn band_weights(c: &BandCenters, hue_deg: f64) -> [f64; 8] { unimplemented!() }
pub fn chroma_gate(k: &HslConsts, chroma: f64) -> f64 { unimplemented!() }

#[derive(Debug, Clone, PartialEq)]
pub struct HslResolved { pub h: [f64; 8], pub s: [f64; 8], pub l: [f64; 8], pub vibrance: f64, pub saturation: f64 }
impl HslResolved {
    pub fn from_params(hsl: &Hsl, vibrance: i16, saturation: i16) -> Self { unimplemented!() }
    pub fn is_identity(&self) -> bool { unimplemented!() }
    /// N11 CPU tham chiếu cho 1 pixel Rec.2020 linear: vibsat (P05) → H/S/L.
    pub fn apply(&self, c: &BandCenters, k: &HslConsts, rgb: [f32; 3]) -> [f32; 3] { unimplemented!() }
}

// ───────────── Grading (N12) ─────────────
#[derive(Debug, Clone, Copy)]
pub struct GradingConsts { pub kappa: f64 /* 0.15 */, pub lum_ev: f64 /* 0.5 */, pub tau_min: f64 /* 0.22 */, pub tau_span: f64 /* 0.2 */ }
pub const GRADING_CONSTS: GradingConsts = GradingConsts { kappa: 0.15, lum_ev: 0.5, tau_min: 0.22, tau_span: 0.2 };

/// (m_s, m_m, m_h), Σ = 1 (REQ-P07-12).
pub fn zone_masks(lp: f64, blending: i16, balance: i16, k: &GradingConsts) -> [f64; 3] { unimplemented!() }
/// Vector đơn vị Oklab (a,b) của vòng sắc HSV tiêu chuẩn (REQ-P07-13).
pub fn wheel_dir(hue_deg: f64) -> [f64; 2] { unimplemented!() }

#[derive(Debug, Clone, PartialEq)]
pub struct GradingResolved { pub tint: [[f64; 2]; 4] /* S,M,H,G: (s/100)·dir */, pub lum: [f64; 4], pub blending: i16, pub balance: i16 }
impl GradingResolved {
    pub fn from_params(g: &Grading) -> Self { unimplemented!() }
    pub fn is_identity(&self) -> bool { unimplemented!() }
    pub fn apply(&self, k: &GradingConsts, rgb: [f32; 3]) -> [f32; 3] { unimplemented!() }
}

// ───────────── Amount (REQ-P07-16) ─────────────
pub fn lerp_wheel(a: &Wheel, b: &Wheel, t: f32) -> Wheel { unimplemented!() }

// ───────────── IPC (REQ-P07-10/-11) — tauri-specta ─────────────
#[derive(Debug, Clone, Serialize, Deserialize, Type, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ColorSample {
    pub oklch: [f32; 3],          // (L, C, h°)
    pub band_weights: [f32; 8],   // đã nhân g_C; thứ tự enum Band
    pub zone_weights: [f32; 3],   // (shadows, mids, highlights) theo grading hiện tại
    pub source_xy: [f32; 2],      // toạ độ ảnh nguồn sau map_view_to_source (P10)
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HslChannel { H, S, L }
/// Trả JSON Merge Patch `{hsl:{<band>:{<ch>: v}}}`; thuần, không trạng thái. Trả `{}` khi max(band_weights) < 0.1 (Q-P07-06).
pub fn hsl_tat_patch(sample: &ColorSample, channel: HslChannel, delta: i16, current: &Hsl) -> serde_json::Value { unimplemented!() }
// Lỗi: E_INVALID_ARG{path:"color_sample", reason:"out_of_bounds"|"radius"} (radius 0..=8)
// Đăng ký IPC (DEC-162): crates/literaw-app/src/ipc/commands.rs + ipc/mod.rs (plain #[tauri::command], ipc_guard_with_request).

// ───────────── Đo da (plan §2.12) ─────────────
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Type)]
pub struct SkinShift { pub d_hue_deg: f32, pub d_chroma: f32, pub de00_p95: f32, pub pixels: u32 }

// ───────────── GPU (bytemuck) — khớp contracts/hsl_uniforms.wgsl ─────────────
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HslParamsGpu {
    pub centers: [[f32; 4]; 2],
    pub gap_pos: [[f32; 4]; 2],
    pub gap_neg: [[f32; 4]; 2],
    pub hue: [[f32; 4]; 2],   // D_k chưa nhân trọng số: (h_k/100)·0.3·gap±  (độ)
    pub sat: [[f32; 4]; 2],   // s_k/100
    pub lum: [[f32; 4]; 2],   // E_L·l_k/100
    pub consts: [f32; 4],     // (gate_lo, gate_hi, has_hsl, has_vibsat)
    pub vibsat: [f32; 4],     // (vibrance/100, saturation/100, 0, 0) — phản chiếu VibSatParams.vs.xy (SPEC-P05 color/common.wgsl)
} // 6 mảng × 32 B + 2 × 16 B = 224
const _: () = assert!(core::mem::size_of::<HslParamsGpu>() == 224);

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GradingParamsGpu {
    pub tint_sm: [f32; 4],    // (κ·T_s.a, κ·T_s.b, κ·T_m.a, κ·T_m.b)
    pub tint_hg: [f32; 4],    // (κ·T_h.a, κ·T_h.b, κ·T_g.a, κ·T_g.b)
    pub lum: [f32; 4],        // λ_L·(l_s, l_m, l_h, l_g)/100
    pub masks: [f32; 4],      // (c_s, c_h, τ, has_grading)
    pub lp: [f32; 4],         // (y_max, v_max, 0, 0) cho perceptual_luma
    pub _pad: [f32; 4],
} // size 96
const _: () = assert!(core::mem::size_of::<GradingParamsGpu>() == 96);
