// SPEC-P10 T-P10-10 — N02 vignette trên CFA (REQ-P10-07). Khớp CPU `literaw_core::nodes::lens_vignette`.
// Struct VignetteParams giữ nguyên layout 48 B của uniforms.wgsl (naga test TC-UNIT-GEO-006).

struct VignetteParams {
    center: vec2<f32>,   // 0
    r_norm: f32,         // 8
    v: f32,              // 12
    k: vec4<f32>,        // 16
    enabled: u32,        // 32
    _pad0: u32, _pad1: u32, _pad2: u32, // 36
};

@group(0) @binding(0) var<uniform> p: VignetteParams;
@group(0) @binding(1) var cfa_in: texture_2d<f32>;
@group(0) @binding(2) var cfa_out: texture_storage_2d<r32float, write>;

// g = clamp(max(V, 0,125)^(−v), 1/8, 8); V(r) = 1 + k1 r² + k2 r⁴ + k3 r⁶.
fn vignette_gain(px: vec2<f32>) -> f32 {
    let r = length(px - p.center) / p.r_norm;
    let r2 = r * r;
    let vv = 1.0 + p.k.x * r2 + p.k.y * r2 * r2 + p.k.z * r2 * r2 * r2;
    return clamp(pow(max(vv, 0.125), -p.v), 0.125, 8.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(cfa_in);
    if (id.x >= dims.x || id.y >= dims.y) { return; }
    let c = textureLoad(cfa_in, vec2<i32>(id.xy), 0).r;
    var g = 1.0;
    if (p.enabled != 0u && p.v != 0.0) { g = vignette_gain(vec2<f32>(id.xy)); }
    textureStore(cfa_out, vec2<i32>(id.xy), vec4<f32>(c * g, 0.0, 0.0, 1.0));
}
