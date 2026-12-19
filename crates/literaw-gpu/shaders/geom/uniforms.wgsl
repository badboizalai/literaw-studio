// SPEC-P10 uniform layout (N02 vignette, N17 warp). Khớp VignetteParamsGpu (48 B), WarpParamsGpu (192 B) trong literaw-core::geom.

struct VignetteParams {
    center: vec2<f32>,   // 0
    r_norm: f32,         // 8
    v: f32,              // 12
    k: vec4<f32>,        // 16
    enabled: u32,        // 32
    _pad0: u32, _pad1: u32, _pad2: u32, // 36
};

struct WarpParams {
    crop_center: vec2<f32>,  // 0
    crop_half: vec2<f32>,    // 8
    out_size: vec2<f32>,     // 16
    cos_t: f32,              // 24
    sin_t: f32,              // 28
    h_inv: mat3x3<f32>,      // 32 (48 B)
    orient_inv: vec4<f32>,   // 80
    o_center: vec2<f32>,     // 96
    c_center: vec2<f32>,     // 104
    dist_coef: vec4<f32>,    // 112
    tca_r: vec4<f32>,        // 128
    tca_b: vec4<f32>,        // 144
    r_norm: f32,             // 160
    dist_s: f32,             // 164
    s_auto: f32,             // 168
    dist_model: u32,         // 172
    tca_model: u32,          // 176
    filter_mode: u32,        // 180
    support: f32,            // 184
    src_w_h: u32,            // 188
};
