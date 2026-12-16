// Contract SPEC-P10 — N02 vignette (CFA) + N17 warp. Khớp VignetteParamsGpu (48 B), WarpParamsGpu (192 B).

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
    filter: u32,             // 180
    support: f32,            // 184
    src_w_h: u32,            // 188
};

// REQ-P10-07
fn vignette_gain(p: VignetteParams, px: vec2<f32>) -> f32 {
    if (p.enabled == 0u || p.v == 0.0) { return 1.0; }
    let r = length(px - p.center) / p.r_norm;
    let r2 = r * r;
    let vv = 1.0 + p.k.x * r2 + p.k.y * r2 * r2 + p.k.z * r2 * r2 * r2;
    return clamp(pow(max(vv, 0.125), -p.v), 0.125, 8.0);
}

// REQ-P10-04: r_u → r_d với cường độ s.
fn distort_radius(w: WarpParams, ru: f32) -> f32 {
    var rd = ru;
    let c = w.dist_coef;
    if (w.dist_model == 1u) { rd = ru * (c.x * ru * ru * ru + c.y * ru * ru + c.z * ru + 1.0 - c.x - c.y - c.z); }
    else if (w.dist_model == 2u) { rd = ru * (1.0 - c.x + c.x * ru * ru); }
    else if (w.dist_model == 3u) { rd = ru * (1.0 + c.x * ru * ru + c.y * ru * ru * ru * ru); }
    return ru + w.dist_s * (rd - ru);
}

// REQ-P10-05: hệ số bán kính TCA cho kênh (coef = tca_r | tca_b).
fn tca_scale(w: WarpParams, coef: vec4<f32>, ru: f32) -> f32 {
    if (w.tca_model == 1u) { return coef.x; }
    if (w.tca_model == 2u) { return coef.x * ru * ru + coef.y * ru + coef.z; }
    return 1.0;
}

// V → P → O → C (px). Trả w (thành phần đồng nhất) trong .z để kiểm hợp lệ.
fn warp_v_to_c(w: WarpParams, v: vec2<f32>) -> vec3<f32> {
    let d = ((v + vec2<f32>(0.5)) / w.out_size - vec2<f32>(0.5)) * 2.0 * w.crop_half;
    let q = w.crop_center + vec2<f32>(w.cos_t * d.x - w.sin_t * d.y, w.sin_t * d.x + w.cos_t * d.y);
    let hq = w.h_inv * vec3<f32>(q - w.o_center, 1.0);
    let o = hq.xy / hq.z;                                  // tọa độ quanh tâm O
    let c = vec2<f32>(w.orient_inv.x * o.x + w.orient_inv.y * o.y,
                      w.orient_inv.z * o.x + w.orient_inv.w * o.y);
    return vec3<f32>(c + w.c_center, hq.z);
}

// C → S cho một kênh (tca_coef = vec4(1,0,0,0) cho G khi tca_model = 1 tương đương k = 1).
fn warp_c_to_s(w: WarpParams, c: vec2<f32>, use_tca: bool, tca_coef: vec4<f32>) -> vec2<f32> {
    let rel = (c - w.c_center) / w.r_norm;
    let ru = length(rel) * w.s_auto;
    var rd = distort_radius(w, ru);
    if (use_tca) { rd = rd * tca_scale(w, tca_coef, rd); }
    let k = select(rd / max(length(rel), 1e-12), w.s_auto, length(rel) < 1e-12);
    return w.c_center + rel * k * w.r_norm;
}

fn lanczos3(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < 1e-6) { return 1.0; }
    if (ax >= 3.0) { return 0.0; }
    let px = 3.14159265 * x;
    return 3.0 * sin(px) * sin(px / 3.0) / (px * px);
}
