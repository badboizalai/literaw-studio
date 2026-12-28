// SPEC-P05 §5.1: box-filtered moments -> linear coefficients of the dark channel over Y/S.
@group(0) @binding(0) var<uniform> epsilon: f32;
@group(0) @binding(1) var guide: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;
@group(0) @binding(3) var dark: texture_2d<f32>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let g = textureLoad(guide, id.xy, 0).rg;
    let p = textureLoad(dark, id.xy, 0).rg;
    let variance = max(g.y - g.x * g.x, 0.0);
    let a = (p.y - g.x * p.x) / (variance + epsilon);
    textureStore(dst, id.xy, vec4<f32>(a, p.x - a * g.x, 0.0, 0.0));
}
