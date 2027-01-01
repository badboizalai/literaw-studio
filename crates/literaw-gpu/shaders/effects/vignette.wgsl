// SPEC-L03 T-L03-05 — N16 vignette (contracts/effects-math.md §7).
// Thư viện không binding/entry point: nối sau color/common.wgsl, color/transfer.wgsl và color/curve.wgsl.
// Tham chiếu CPU: `vignette_gain` của literaw-core/src/nodes/effects/cpu_ref.rs.

// `view_px` là tọa độ V ở L0. `axis_scale` = 1 + max(ρ, 0)·(view_size / cạnh dài − 1).
// `shape` = (q, m, w, amount/100). `psi_limits` = (y_max, v_max) của Ψ.
// shortcut: ảnh phải hữu hạn, executor (T-L03-06) làm sạch NaN/Inf ở đầu vào và đầu ra N16.
fn effects_vignette(
    rgb: vec3<f32>, view_px: vec2<f32>, view_size: vec2<f32>,
    axis_scale: vec2<f32>, shape: vec4<f32>, highlights: f32,
    drt: DrtParams, psi_limits: vec2<f32>,
) -> vec3<f32> {
    let u = abs((2.0 * view_px / view_size - 1.0) * axis_scale);
    // pow(0, y) không xác định trong WGSL.
    let powered = pow(max(u, vec2<f32>(1e-20)), vec2<f32>(shape.x));
    let radius = pow(max(powered.x + powered.y, 1e-20), 1.0 / shape.x);
    let t = clamp((radius - shape.y) / shape.z, 0.0, 1.0);
    let falloff = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    var gain = exp2(2.0 * shape.w * falloff);
    if (shape.w < 0.0) {
        let y = perceptual_luma(rgb, drt, psi_limits.x, psi_limits.y);
        gain += (1.0 - gain) * highlights * smoothstep(0.6, 1.0, y);
    }
    return rgb * gain;
}
