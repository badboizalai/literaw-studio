// Adapter for N08's bilateral_splat.wgsl. N10 has already computed dehazed log luminance
// into the red channel, and PresenceParams carries the same grid step at grid.z.
alias ToneParams = PresenceParams;

fn log_lum(value: vec3<f32>, params: ToneParams) -> f32 {
    return value.r;
}
