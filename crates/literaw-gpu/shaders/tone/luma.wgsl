// SPEC-P05 §4.2: the mean of log luminance in each possibly partial s×s cell, and its square.
@group(0) @binding(0) var<uniform> tp: ToneParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let start = id.xy * u32(tp.grid.z);
    let end = min(start + vec2<u32>(u32(tp.grid.z)), textureDimensions(src));
    var sum = 0.0;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let rgb = textureLoad(src, vec2<u32>(x, y), 0).rgb;
            let finite = (bitcast<vec3<u32>>(rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
            sum += log_lum(select(vec3<f32>(0.0), rgb, finite), tp);
        }
    }
    let area = end - start;
    let mean = sum / f32(area.x * area.y);
    textureStore(dst, id.xy, vec4<f32>(mean, mean * mean, 0.0, 0.0));
}
