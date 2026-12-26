// SPEC-P05 §4.2: box-filtered moments -> self-guided linear coefficients.
@group(0) @binding(0) var<uniform> epsilon: f32;
@group(0) @binding(1) var moments: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let m = textureLoad(moments, id.xy, 0).rg;
    let variance = max(m.y - m.x * m.x, 0.0);
    let a = variance / (variance + epsilon);
    textureStore(dst, id.xy, vec4<f32>(a, (1.0 - a) * m.x, 0.0, 0.0));
}
