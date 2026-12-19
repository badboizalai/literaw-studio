// SPEC-P09 uniform structs — khớp DenoiseParamsGpu (112 B) và SharpenParamsGpu (32 B) trong literaw-core.
// Nguồn: specs/features/SPEC-P09-detail-sharpen-denoise/contracts/detail_uniforms.wgsl

struct DenoiseParams {
    a: vec4<f32>,          // 0
    b: vec4<f32>,          // 16
    wb: vec4<f32>,         // 32
    g_luma: vec4<f32>,     // 48
    h_chroma: vec4<f32>,   // 64
    k_y: f32,              // 80
    k_c: f32,              // 84
    retain: f32,           // 88
    level_noise: f32,      // 92
    scale: u32,            // 96
    dilation: u32,         // 100
    _pad0: u32,            // 104
    _pad1: u32,            // 108
};

struct SharpenParams {
    sigma: f32,            // 0
    k: f32,                // 4
    tau: f32,              // 8
    mask_t: f32,           // 12
    mask_mu: f32,          // 16
    radius_px: u32,        // 20
    enabled: u32,          // 24
    _pad: u32,             // 28
};
