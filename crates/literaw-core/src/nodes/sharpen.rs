//! N10D sharpen (SPEC-P09) — khung kiểu theo contract `detail_types.rs` (DEC-012).
//! Thuật toán CPU/GPU nằm ở task sau.

pub const SHARPEN_IMPL: &str = "sh-v1.0";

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

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SharpenParamsGpu {
    pub sigma: f32,     // 0
    pub k: f32,         // 4
    pub tau: f32,       // 8
    pub mask_t: f32,    // 12
    pub mask_mu: f32,   // 16
    pub radius_px: u32, // 20 ⌈3σ⌉
    pub enabled: u32,   // 24
    // Tên khớp contract/WGSL (`_pad`), không đổi để giữ layout.
    #[allow(clippy::pub_underscore_fields)]
    pub _pad: u32, // 28
}
const _: () = assert!(core::mem::size_of::<SharpenParamsGpu>() == 32);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    // TC-UNIT-DET-005: layout Rust khớp uniform WGSL (crates/literaw-gpu/tests/detail_layout.rs).
    #[test]
    fn sharpen_params_gpu_layout() {
        assert_eq!(core::mem::size_of::<SharpenParamsGpu>(), 32);
        assert_eq!(offset_of!(SharpenParamsGpu, sigma), 0);
        assert_eq!(offset_of!(SharpenParamsGpu, k), 4);
        assert_eq!(offset_of!(SharpenParamsGpu, tau), 8);
        assert_eq!(offset_of!(SharpenParamsGpu, mask_t), 12);
        assert_eq!(offset_of!(SharpenParamsGpu, mask_mu), 16);
        assert_eq!(offset_of!(SharpenParamsGpu, radius_px), 20);
        assert_eq!(offset_of!(SharpenParamsGpu, enabled), 24);
        assert_eq!(offset_of!(SharpenParamsGpu, _pad), 28);
    }
}
