// SPEC-P05 N08 (CHG-0076). One axis of the bilateral grid blur: (1, 2, 1) / 4, clamped at the ends.
@group(0) @binding(0) var<uniform> axis: vec4<i32>;
@group(0) @binding(1) var src: texture_3d<f32>;
@group(0) @binding(2) var dst: texture_storage_3d<rg32float, write>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= textureDimensions(dst))) { return; }
    let p = vec3<i32>(id);
    let edge = vec3<i32>(textureDimensions(src)) - vec3<i32>(1);
    let prev = textureLoad(src, max(p - axis.xyz, vec3<i32>(0)), 0);
    let next = textureLoad(src, min(p + axis.xyz, edge), 0);
    textureStore(dst, p, 0.25 * prev + 0.5 * textureLoad(src, p, 0) + 0.25 * next);
}
