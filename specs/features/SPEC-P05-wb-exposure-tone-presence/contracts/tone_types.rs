//! SPEC-P05 — Phác thảo kiểu WB / Exposure / HL / Tone / Presence / Vib-Sat / DRT v1. Status: Draft.
//! Vị trí: crates/literaw-core/src/nodes/{wb,exposure,tone,presence}.rs, crates/literaw-core/src/ops/{vibsat,skin}.rs,
//!         crates/literaw-core/src/stats/{awb,auto_tone}.rs, crates/literaw-color/src/drt.rs, crates/literaw-app/src/develop/wb_commands.rs
//! Tham số người dùng: DevelopParams.{wb, exposure, tone, presence, vibrance, saturation} (SPEC-P02 v1) — KHÔNG thêm trường.
//! Mọi hằng số "provisional" nằm trong `*Consts` để tinh chỉnh không đổi API; đổi giá trị ⇒ tăng IMPL_VERSION của node.

use bytemuck::{Pod, Zeroable};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use specta::Type;

use literaw_color::{CameraColorModel, Mat3f, Xy};                        // SPEC-P04
use literaw_params::{DevelopParams, Exposure, HlReconstruct, Presence, Tone, ToneMethod, Wb, WbMode}; // SPEC-P02

// ═════════════════════════════ White balance (N05) — plan §2 ═════════════════════════════
pub const TINT_TO_DUV: f64 = -1.0 / 3000.0;          // tint > 0 = magenta (Duv < 0) — Q-P05-05
pub const TEMP_RANGE: (u16, u16) = (2000, 50000);
pub const TINT_RANGE: (i16, i16) = (-150, 150);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum WbSource { AsShot, AsShotFallbackD65, Auto, Custom, Picker }

/// Kết quả giải WB cho 1 ảnh; `mul` đi vào ColorBaseParams.wb_mul (P04) — cache key ext (bit f32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WbResolved { pub mul: [f32; 3] /* G = 1 */, pub temp_k: f64, pub tint: f64, pub source: WbSource }

pub mod wb {
    use super::*;
    /// REQ-P05-02. Đơn điệu theo T (TC-UNIT-COLOR-002).
    pub fn multipliers_from_temp_tint(model: &CameraColorModel, temp_k: f64, tint: f64) -> [f32; 3] { unimplemented!() }
    /// REQ-P05-03: (temp, tint, converged). Không kẹp — caller kẹp + báo `clamped`.
    pub fn temp_tint_from_multipliers(model: &CameraColorModel, mul: [f32; 3]) -> (f64, f64, bool) { unimplemented!() }
    /// REQ-P05-01..05, -23. `auto` lấy từ AutoWbCache (tính nếu thiếu).
    pub fn resolve(p: &Wb, as_shot: Option<[f32; 3]>, model: &CameraColorModel, auto: &AutoWbCache) -> WbResolved { unimplemented!() }
    /// Lerp Amount theo mired (REQ-P05-22).
    pub fn lerp_temp_mired(t0: u16, t1: u16, a: f32) -> u16 { unimplemented!() }
}

#[derive(Debug, Clone, Copy)]
pub struct AwbConsts { pub p: f64 /* 6 */, pub dark_frac: f32 /* 2^-8 · p99 */, pub chroma_top: f32 /* 0.05 */, pub skin_cut: f32 /* 0.5 */ }
/// Cache theo khóa N04@L3 (deterministic, f64 tổng thứ tự cố định).
pub struct AutoWbCache { /* Mutex<LruCache<[u8;32], WbResolved>> */ }
pub fn auto_wb(l3_camera_native: &ImageF16View, clip_bits: &[u8], as_shot: [f32; 3], model: &CameraColorModel, k: &AwbConsts) -> WbResolved { unimplemented!() }

// IPC DTO (SPEC-F04 bổ sung; tauri-specta sinh TS)
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TempTint { pub temp_k: u16, pub tint: i16 }
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WbInfo { pub as_shot: TempTint, pub as_shot_valid: bool, pub auto: Option<TempTint> }
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WbPickRequest { pub session_id: String, pub x: f32 /* toạ độ ảnh gốc px */, pub y: f32, pub radius: u8 /* 1..=8, mặc định 2 */ }
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WbPickResponse { pub patch: serde_json::Value /* {wb:{mode:"picker",temp_k,tint}} — ParamPatch P02 */, pub clamped: bool, pub valid_fraction: f32 }
// Lỗi: E_INVALID_ARG{path:"wb_pick", reason:"clipped_or_dark"|"out_of_bounds"} (key common.error.wb_pick_clipped)

// ═════════════════════════════ Exposure (N07, fused vào color_base) — plan §2/REQ-P05-08 ═════════════════════════════
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaseEv { pub dng_baseline: f32, pub dcp_offset: f32, pub profile_offset: f32, pub camera_table: f32 }
impl BaseEv { pub fn total(&self) -> f32 { self.dng_baseline + self.dcp_offset + self.profile_offset + self.camera_table } }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureResolved { pub gain: f32 /* 2^(ev+base) */, pub base_ev: BaseEv }
pub fn resolve_exposure(p: &Exposure, base: BaseEv) -> ExposureResolved { unimplemented!() }

// ═════════════════════════════ Highlight reconstruction — giai đoạn H trong N04 (plan §3) ═════════════════════════════
/// Trait do SPEC-P03 (T-P03-09) gọi ở cuối N04; P05 hiện thực. Không gian: camera × wb_ref (as-shot).
pub trait HighlightStage: Send + Sync {
    fn impl_version(&self) -> u32;
    /// Dựng trường toàn ảnh (opposed: ĉ 1/4 res). Gọi 1 lần / khóa N04-pre-H; `None` cho off/clip.
    fn build_field(&self, ctx: &HlCtx, quarter_res: &ImageF16View, clip_bits_quarter: &[u8]) -> Option<HlField>;
    /// Áp lên tile (CPU ref). GPU: hl_apply.wgsl cùng công thức.
    fn apply_tile(&self, ctx: &HlCtx, field: Option<&HlField>, tile: &mut ImageF32TileMut, clip_bits: &[u8]);
}
pub struct HlCtx { pub method: HlReconstruct /* off|clip|opposed */, pub clip_level: [f32; 3] /* 0.995·wb_ref */, pub max_gain: f32 /* 8 = +3 EV */ }
pub struct HlField { pub w: u32, pub h: u32, pub chroma: Vec<[half::f16; 4]> /* ĉ RGB, A unused */ }
pub fn highlight_stage(method: HlReconstruct) -> Box<dyn HighlightStage> { unimplemented!() }
#[derive(Debug, Clone, Copy)]
pub struct HlConsts { pub ring_lo: f32 /* 0.25 */, pub ring_hi: f32 /* 0.9 */, pub blend_lo: f32 /* 0.95 */, pub max_gain: f32 /* 8.0 */ }

// ═════════════════════════════ Tone vùng (N08) — plan §4 ═════════════════════════════
pub const GREY: f32 = 0.1845;
pub const Y_REC2020: [f32; 3] = [0.2627, 0.6780, 0.0593];

#[derive(Debug, Clone, Copy)]
pub struct ToneConsts {
    pub amp_h: f32 /* 1.5 EV */, pub amp_s: f32 /* 2.0 */, pub amp_w: f32 /* 1.0 */, pub amp_b: f32 /* 1.5 */, pub kappa_max: f32 /* 0.5 */,
    pub w_h: (f32, f32) /* ss(-1,3) */, pub w_s: (f32, f32) /* 1-ss(-5,0) */, pub w_w: (f32, f32) /* ss(2,7) */, pub w_b: (f32, f32) /* 1-ss(-8,-3) */,
    pub phi: (f32, f32) /* 1-ss(2,6) */, pub gain_clamp_log2: f32 /* 8 */,
    pub guided_r_rel: f32 /* 0.015 */, pub guided_eps: f32 /* 0.25 EV² */,
    pub llf_k: u32 /* 8 */, pub llf_sigma_r: f32 /* 1.0 */, pub llf_range: (f32, f32) /* (-12, 10) */,
}
pub const TONE_CONSTS_V1: ToneConsts = ToneConsts {
    amp_h: 1.5, amp_s: 2.0, amp_w: 1.0, amp_b: 1.5, kappa_max: 0.5,
    w_h: (-1.0, 3.0), w_s: (-5.0, 0.0), w_w: (2.0, 7.0), w_b: (-8.0, -3.0), phi: (2.0, 6.0), gain_clamp_log2: 8.0,
    guided_r_rel: 0.015, guided_eps: 0.25, llf_k: 8, llf_sigma_r: 1.0, llf_range: (-12.0, 10.0),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneMethodResolved { Guided, Llf }
/// REQ-P05-12: auto ⇒ Guided ở mọi Quality (Q-P05-10).
pub fn resolve_method(m: ToneMethod) -> ToneMethodResolved { unimplemented!() }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneResolved { pub a_h: f32, pub a_s: f32, pub a_w: f32, pub a_b: f32, pub kappa: f32, pub method: ToneMethodResolved }
impl ToneResolved {
    pub fn from_params(t: &Tone, k: &ToneConsts) -> Self { unimplemented!() }
    pub fn is_identity(&self) -> bool { self.a_h == 0.0 && self.a_s == 0.0 && self.a_w == 0.0 && self.a_b == 0.0 && self.kappa == 0.0 }
    /// Δ_hs(B) — dùng chung guided & LLF.
    pub fn delta_hs(&self, base: f32, k: &ToneConsts) -> f32 { unimplemented!() }
    /// ℓ1 → ℓ3 (whites/blacks/contrast, điểm).
    pub fn pointwise(&self, l1: f32, k: &ToneConsts) -> f32 { unimplemented!() }
}
/// Φ(u) của contrast (plan §4.3) — C¹, Φ(u)=u (u≤2), 4 (u≥6).
pub fn contrast_phi(u: f32, lo: f32, hi: f32) -> f32 { unimplemented!() }

/// Lưới hệ số fast-guided toàn ảnh (cache key "N08coef"/"N10clar"), plan §4.2 / §11.
pub struct GuidedCoefGrid { pub s: u32, pub w: u32, pub h: u32, pub ab: Vec<[f32; 2]> }
pub fn guided_coefs(l: &ImageF32View, r_px: f32, eps: f32) -> GuidedCoefGrid { unimplemented!() }

// ═════════════════════════════ Presence (N10) — plan §5 ═════════════════════════════
#[derive(Debug, Clone, Copy)]
pub struct PresenceConsts {
    pub tex_sigma1_rel: f32 /* 0.0002 */, pub tex_ratio: f32 /* 4 */, pub tex_edge_tau: f32 /* 0.25 EV */, pub tex_pos_gain: f32 /* 1.5 */,
    pub clar_r_rel: f32 /* 0.025 */, pub clar_eps: f32 /* 0.25 */, pub clar_mid_sigma: f32 /* 2.5 EV */, pub clar_gain: f32 /* 0.8 */,
    pub haze_patch_rel: f32 /* 0.0075 */, pub haze_refine_r_rel: f32 /* 0.02 */, pub haze_eps: f32 /* 1e-3 */, pub haze_omega: f32 /* 0.95 */,
    pub haze_t0: f32 /* 0.1 */, pub haze_neg_veil: f32 /* 0.5 */, pub haze_top_frac: f32 /* 0.001 */, pub haze_norm_pct: f32 /* 99.5 */,
    pub skin_protect_factor: f32 /* 0.5 — chỉ phần dương (Q-P05-08) */, pub gain_clamp_log2: f32 /* 4 */,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresenceResolved { pub k_tex: f32, pub k_clar: f32, pub dehaze: f32, pub skin_protect: bool }
impl PresenceResolved { pub fn from_params(p: &Presence, k: &PresenceConsts) -> Self { unimplemented!() } pub fn is_identity(&self) -> bool { unimplemented!() } }
/// Thống kê dehaze theo ảnh (L3), cache theo input key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HazeStats { pub norm_s: f32, pub atmos: [f32; 3] }

// ═════════════════════════════ Vibrance / Saturation + skin weight — plan §6 (N11 do P07 lắp) ═════════════════════════════
pub mod skin {
    /// Band Oklab provisional (Q-P05-09, IMP-COL-008 hiệu chỉnh).
    #[derive(Debug, Clone, Copy)]
    pub struct SkinBand { pub h_center_deg: f32 /* 58 */, pub h_core: f32 /* 14 */, pub h_edge: f32 /* 34 */,
                          pub c_lo: (f32, f32) /* (0.015, 0.03) */, pub c_hi: (f32, f32) /* (0.16, 0.22) */,
                          pub l_lo: (f32, f32) /* (0.25, 0.35) */, pub l_hi: (f32, f32) /* (1.1, 1.3) */ }
    pub const SKIN_BAND_V1: SkinBand = SkinBand { h_center_deg: 58.0, h_core: 14.0, h_edge: 34.0, c_lo: (0.015, 0.03), c_hi: (0.16, 0.22), l_lo: (0.25, 0.35), l_hi: (1.1, 1.3) };
    pub fn weight_oklch(l: f32, c: f32, h_deg: f32, b: &SkinBand) -> f32 { unimplemented!() }
}
pub mod vibsat {
    use super::skin::SkinBand;
    #[derive(Debug, Clone, Copy)]
    pub struct VibSatConsts { pub c_ref: f32 /* 0.25 */, pub vib_pow: f32 /* 1.5 */, pub vib_skin_protect: f32 /* 0.8 */ }
    /// Thứ tự: vibrance → saturation. rgb working Rec.2020 tuyến tính → rgb. L, h giữ.
    pub fn apply(rgb: [f32; 3], vibrance: i16, saturation: i16, k: &VibSatConsts, skin: &SkinBand) -> [f32; 3] { unimplemented!() }
}

// ═════════════════════════════ DRT v1 — plan §7 (literaw-color::drt) ═════════════════════════════
pub mod drt {
    pub const IMPL_VERSION: &str = "drt-v1.0";
    #[derive(Debug, Clone, Copy)]
    pub struct DrtV1 { pub c: f64 /* 1.4 */, pub inset: [f64; 3] /* 0.12 ×3 */, pub grey: f64 /* 0.1845 */, pub y_max: f64 /* 1 − 2^-10 */ }
    pub const DRT_V1: DrtV1 = DrtV1 { c: 1.4, inset: [0.12, 0.12, 0.12], grey: 0.1845, y_max: 1.0 - 1.0 / 1024.0 };
    impl DrtV1 {
        pub fn k_pow_c(&self) -> f64 { self.grey.powf(self.c - 1.0) * (1.0 - self.grey) }   // ⇒ T(grey) = grey
        pub fn m_in(&self) -> [[f64; 3]; 3] { unimplemented!() }                             // (1−s_c)·e_c + s_c·wᵀ
        pub fn m_in_inv(&self) -> [[f64; 3]; 3] { unimplemented!() }
    }
    /// Scene-linear Rec.2020 → display-linear Rec.2020 ∈ [~0, ~1]. Âm ⇒ 0 trước curve.
    pub fn forward(x: [f32; 3], d: &DrtV1) -> [f32; 3] { unimplemented!() }
    /// Nghịch đảo giải tích (N06-RGB, N09 decode). y kẹp [0, y_max].
    pub fn inverse(y: [f32; 3], d: &DrtV1) -> [f32; 3] { unimplemented!() }
    pub fn gpu_params(d: &DrtV1) -> super::DrtParamsGpu { unimplemented!() }
}

// ═════════════════════════════ Auto tone v0 — plan §8 ═════════════════════════════
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AutoToneRequest { pub session_id: String, pub include_wb: bool }
/// Trả ParamPatch (P02) chỉ chứa exposure.ev, tone.{highlights,shadows,whites,blacks,contrast} (+ wb.mode=auto nếu include_wb).
pub fn auto_tone(l3_working_ev0: &ImageF16View, clip_bits: &[u8], faces: &[[f32; 4]], k: &AutoToneConsts) -> serde_json::Value { unimplemented!() }
#[derive(Debug, Clone, Copy)]
pub struct AutoToneConsts { pub key_gain: f32 /* 0.85 */, pub ev_clamp: f32 /* 3 */, pub center_sigma: f32 /* 0.35 */, pub face_weight: f32 /* 3 */, pub bins: u32 /* 1024 */ }

// ═════════════════════════════ Struct GPU (bytemuck) — khớp contracts/tone_uniforms.wgsl ═════════════════════════════
// mat3x3<f32> uniform = 3 × vec4 (48 B). Test offset bằng naga reflect (TC-UNIT-TONE-005).
#[repr(C)] #[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct DrtParamsGpu { pub m_in: [[f32; 4]; 3], pub m_in_inv: [[f32; 4]; 3], pub curve: [f32; 4] /* c, k^c, 1/c, k */, pub misc: [f32; 4] /* grey, y_max, version, 0 */ }   // 128 B

#[repr(C)] #[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HlParamsGpu { pub clip_level: [f32; 4] /* RGB, min */, pub ring: [f32; 4] /* lo, hi, blend_lo, max_gain */, pub field_size: [u32; 4] /* w, h, scale(4), method */, pub roi_origin: [u32; 4] }   // 64 B

#[repr(C)] #[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ToneParamsGpu {
    pub amps: [f32; 4],       // a_h, a_s, a_w, a_b
    pub w_hs: [f32; 4],       // h_lo, h_hi, s_lo, s_hi
    pub w_wb: [f32; 4],       // w_lo, w_hi, b_lo, b_hi
    pub contrast: [f32; 4],   // kappa, phi_lo, phi_hi, gain_clamp_log2
    pub luma: [f32; 4],       // Y coeff R, G, B, grey
    pub grid: [f32; 4],       // coef grid: inv_w, inv_h, s, level_scale
    pub roi: [u32; 4],        // roi origin x, y (toạ độ level), full w, h
}                             // 112 B

#[repr(C)] #[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct PresenceParamsGpu {
    pub k: [f32; 4],          // k_tex, k_clar, dehaze d, skin_protect (0|1)
    pub tex: [f32; 4],        // sigma1_px, sigma2_px, edge_tau, gain_clamp_log2
    pub clar: [f32; 4],       // mid_sigma, protect_factor, _, _
    pub haze: [f32; 4],       // norm_s, omega, t0, neg_veil
    pub atmos: [f32; 4],      // A_r, A_g, A_b, _
    pub skin: [f32; 4],       // h_center_rad, h_core_rad, h_edge_rad, _
    pub skin_c: [f32; 4],     // c_lo0, c_lo1, c_hi0, c_hi1
    pub skin_l: [f32; 4],     // l_lo0, l_lo1, l_hi0, l_hi1
    pub grid: [f32; 4],       // inv_w, inv_h, s, level_scale
    pub roi: [u32; 4],
}                             // 160 B

#[repr(C)] #[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct VibSatParamsGpu { pub vs: [f32; 4] /* vib/100, sat/100, c_ref, vib_pow */, pub protect: [f32; 4] /* vib_skin_protect, _, _, _ */ }   // 32 B — nhúng vào uniform N11 (P07)

// ─────────── kiểu ảnh dùng chung (định nghĩa thật ở literaw-core::image) ───────────
pub struct ImageF16View; pub struct ImageF32View; pub struct ImageF32TileMut;
