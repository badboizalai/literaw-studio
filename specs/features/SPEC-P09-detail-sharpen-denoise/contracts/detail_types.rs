//! Contract SPEC-P09 — Detail: N04N denoise classic + N10D sharpen. Kiểu Rust là nguồn (DEC-012).
//! Clean-room: Starck & Murtagh (à trous B3, η_j); Foi et al. 2008 (Poisson-Gauss).

pub const DENOISE_IMPL: &str = "dn-v1.2";
pub const SHARPEN_IMPL: &str = "sh-v1.0";

pub struct DenoiseConsts;
impl DenoiseConsts {
    pub const SCALES: usize = 4;   // Y, tại L0
    pub const SCALES_C: usize = 6; // C₁, C₂, tại L0 (CHG-0055)
    pub const B3: [f32; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    /// std nhiễu trắng đơn vị qua à trous B3 2D, thang 1..6.
    pub const ETA: [f32; 6] = [0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102];
    pub const K_Y: f32 = 3.0;  // tạm (S-P09-1)
    pub const K_C: f32 = 5.0;  // tạm (CHG-0047)
    pub const G_LUMA: [f32; 4] = [1.0, 0.8, 0.5, 0.25];
    pub const H_CHROMA: [f32; 6] = [1.0, 1.5, 2.0, 2.5, 2.5, 2.5];     // HQ, Markesteijn, RGB (CHG-0055)
    pub const H_CHROMA_RCD: [f32; 6] = [1.0, 2.0, 3.0, 3.0, 3.0, 3.0]; // RCD (CHG-0055)
    pub const R_DETAIL_MAX: f32 = 0.5;
    pub const HALO_PX: u32 = 126; // tổng bán kính 2+4+8+16+32+64 = 126 (khớp SPEC-P02 N04N halo_px_at_l0)
    pub const LEVEL_NOISE_FACTOR: f32 = 0.5; // std ×0,5 mỗi mức pyramid (xác nhận bằng test)
    // ước lượng
    pub const EST_BINS: usize = 32;
    pub const EST_MIN_SAMPLES: usize = 500;
    pub const EST_MIN_BINS: usize = 4;
    pub const EST_CLIP_FRAC: f32 = 0.95;
    pub const Q25_HALF_NORMAL: f32 = 0.3186;
}

pub struct SharpenConsts;
impl SharpenConsts {
    pub const K_PER_100: f32 = 1.5;
    pub const TAU0: f32 = 0.005;
    pub const TAU1: f32 = 0.045;
    pub const MASK_T0: f32 = 0.004;
    pub const MASK_T1: f32 = 0.056;
    pub const MASK_RAMP: f32 = 5.0;
    pub const GAIN_MIN: f32 = 0.25;
    pub const GAIN_MAX: f32 = 4.0;
    pub const MIN_SIGMA_PREVIEW: f32 = 0.5;
}

/// σ_c²(μ) = a_c μ + b_c (đơn vị chuẩn hóa sau N01). Cache theo (source hash, DENOISE_IMPL).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NoiseModel {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub wb: [f32; 3],          // d_c (ColorData::wb_as_shot từ cam_mul P01, chuẩn hóa d_G = 1)
    pub valid_bins: [u8; 3],
    pub fallback: bool,
    pub impl_version: String,
}

pub fn estimate_noise(_rgb_l0_crop: &[[f32; 3]], _w: u32, _h: u32, _white: f32, _wb: [f32; 3]) -> NoiseModel { unimplemented!() }

/// w − (1−r)·clamp(w, −T, T)
#[inline] pub fn shrink(w: f32, t: f32, r: f32) -> f32 { w - (1.0 - r) * w.clamp(-t, t) }

/// Giá trị đầu vào lấy từ `literaw_core::params::Denoise` (SPEC-P02: `luma/luma_detail/chroma` ∈ 0..=100).
pub struct DenoiseResolved {
    pub k_y: f32,     // 3·luma/100
    pub k_c: f32,     // 5·chroma/100
    pub retain: f32,  // 0,5·luma_detail/100
    pub h_chroma: [f32; 6], // H_CHROMA_RCD khi N04 dùng RCD, còn lại H_CHROMA (CHG-0055)
    pub level: u32,
    pub model: NoiseModel,
}
impl DenoiseResolved {
    pub fn is_identity(&self) -> bool { self.k_y == 0.0 && self.k_c == 0.0 }
    pub fn apply_cpu(&self, _img: &mut [[f32; 3]], _w: u32, _h: u32) { unimplemented!() }
}

/// Giá trị đầu vào lấy từ `literaw_core::params::Sharpen` (SPEC-P02: `amount` 0..=150, `radius` 0.5..=3.0, `detail`/`mask` 0..=100).
pub struct SharpenResolved {
    pub sigma: f32,   // radius / 2^L
    pub k: f32,       // 1,5·amount/100
    pub tau: f32,
    pub mask_t: f32,
    pub mask_mu: f32,
}
impl SharpenResolved {
    pub fn from_params(_amount: u32, _radius: f32, _detail: u32, _mask: u32, _level: u32) -> Option<Self> {
        unimplemented!() // None ⇒ skipped (amount 0 hoặc σ_L < 0,5)
    }
    pub fn apply_cpu(&self, _img: &mut [[f32; 3]], _w: u32, _h: u32) { unimplemented!() }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DenoiseParamsGpu {
    pub a: [f32; 4],        // 0   (rgb, _)
    pub b: [f32; 4],        // 16
    pub wb: [f32; 4],       // 32
    pub g_luma: [f32; 4],   // 48  (đã dịch theo level)
    pub h_chroma: [f32; 4], // 64
    pub k_y: f32,           // 80
    pub k_c: f32,           // 84
    pub retain: f32,        // 88
    pub level_noise: f32,   // 92  (0,5^L)
    pub scale: u32,         // 96  thang đang xử lý (1..6)
    pub dilation: u32,      // 100
    pub h_chroma_coarse: [f32; 2], // 104 thang 5, 6 (đã dịch theo level)
}
const _: () = assert!(core::mem::size_of::<DenoiseParamsGpu>() == 112);

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SharpenParamsGpu {
    pub sigma: f32,   // 0
    pub k: f32,       // 4
    pub tau: f32,     // 8
    pub mask_t: f32,  // 12
    pub mask_mu: f32, // 16
    pub radius_px: u32, // 20 ⌈3σ⌉
    pub enabled: u32, // 24
    pub _pad: u32,    // 28
}
const _: () = assert!(core::mem::size_of::<SharpenParamsGpu>() == 32);
