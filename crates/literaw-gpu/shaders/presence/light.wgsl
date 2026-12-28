// SPEC-P05 §5: input normalization shared by the N10 kernels. Append after presence/common.wgsl.
const LUMA = vec3<f32>(0.2627, 0.6780, 0.0593);
const GREY = 0.1845;

fn finite_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let finite = (bitcast<vec3<u32>>(rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
    return select(vec3<f32>(0.0), rgb, finite);
}

fn log_lum(rgb: vec3<f32>) -> f32 {
    return log2(max(dot(rgb, LUMA), exp2(-20.0)) / GREY);
}

// I = max(RGB, 0) / S
fn haze_input(rgb: vec3<f32>, pp: PresenceParams) -> vec3<f32> {
    return max(finite_rgb(rgb), vec3<f32>(0.0)) / pp.haze.x;
}
