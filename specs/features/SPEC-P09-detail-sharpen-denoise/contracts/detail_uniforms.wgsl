// Contract SPEC-P09 — N04N (à trous) + N10D (sharpen). Khớp DenoiseParamsGpu (112 B), SharpenParamsGpu (32 B).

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
    h_chroma_coarse: vec2<f32>, // 104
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

const ETA: array<f32, 6> = array<f32, 6>(0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102);
const INV_SQRT2: f32 = 0.70710678;
const INV_SQRT3: f32 = 0.57735027;
const INV_SQRT6: f32 = 0.40824829;

fn sanitize3(v: vec3<f32>) -> vec3<f32> {
    // NaN/Inf → 0 (REQ-P09-15)
    let bad = (v != v) | (abs(v) > vec3<f32>(3.0e38));
    return select(v, vec3<f32>(0.0), bad);
}

fn to_opp(u: vec3<f32>) -> vec3<f32> {
    return vec3<f32>((u.r + u.g + u.b) * INV_SQRT3, (u.r - u.b) * INV_SQRT2, (u.r - 2.0 * u.g + u.b) * INV_SQRT6);
}
fn from_opp(o: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(o.x * INV_SQRT3 + o.y * INV_SQRT2 + o.z * INV_SQRT6,
                     o.x * INV_SQRT3 - 2.0 * o.z * INV_SQRT6,
                     o.x * INV_SQRT3 - o.y * INV_SQRT2 + o.z * INV_SQRT6);
}

// σ trong không gian đối lập tại trung bình cục bộ mu (camera RGB, chưa nhân wb).
fn opp_sigma(p: DenoiseParams, mu: vec3<f32>) -> vec3<f32> {
    let var_c = (p.a.rgb * max(mu, vec3<f32>(0.0)) + p.b.rgb) * p.wb.rgb * p.wb.rgb;
    let vy = (var_c.r + var_c.g + var_c.b) / 3.0;
    let v1 = (var_c.r + var_c.b) / 2.0;
    let v2 = (var_c.r + 4.0 * var_c.g + var_c.b) / 6.0;
    return sqrt(vec3<f32>(vy, v1, v2)) * p.level_noise;
}

fn shrink(w: f32, t: f32, r: f32) -> f32 { return w - (1.0 - r) * clamp(w, -t, t); }

// Hệ số ngưỡng (Y, C₁, C₂) của thang j (1-based); Y chỉ có 4 thang (CHG-0055).
fn scale_gain(p: DenoiseParams, j: u32) -> vec3<f32> {
    if (j <= 4u) { return vec3<f32>(p.k_y * p.g_luma[j - 1u], vec2<f32>(p.k_c * p.h_chroma[j - 1u])); }
    return vec3<f32>(0.0, vec2<f32>(p.k_c * p.h_chroma_coarse[j - 5u]));
}

// Áp co cho hệ số chi tiết thang j (1-based) trong không gian đối lập.
fn shrink_detail(p: DenoiseParams, w: vec3<f32>, sigma: vec3<f32>, j: u32) -> vec3<f32> {
    let gain = scale_gain(p, j) * ETA[j - 1u];
    let ty = gain.x * sigma.x;
    let tc = gain.y;
    return vec3<f32>(shrink(w.x, ty, p.retain), shrink(w.y, tc * sigma.y, 0.0), shrink(w.z, tc * sigma.z, 0.0));
}

// N10D (REQ-P09-07/08): P' mục tiêu; caller tính Ψ⁻¹(P') bằng hàm P06 rồi gọi sharpen_gain.
fn sharpen_gain(y_lin: f32, inv_psi_target: f32) -> f32 {
    if (y_lin <= 1e-6) { return 1.0; }
    return clamp(inv_psi_target / y_lin, 0.25, 4.0);
}

fn sharpen_target(s: SharpenParams, p_in: f32, d: f32, e: f32) -> f32 {
    let dd = d / sqrt(1.0 + (d / s.tau) * (d / s.tau));
    let m = 1.0 - s.mask_mu * (1.0 - smoothstep(0.5 * s.mask_t, 1.5 * s.mask_t, e));
    return p_in + s.k * m * dd;
}
