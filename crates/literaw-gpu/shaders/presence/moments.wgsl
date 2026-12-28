// SPEC-P05 §5.2: mean of ℓ in each possibly partial s×s cell, and its square.
@group(0) @binding(0) var<uniform> cell: u32;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let start = id.xy * cell;
    let end = min(start + vec2<u32>(cell), textureDimensions(src));
    var sum = 0.0;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            sum += textureLoad(src, vec2<u32>(x, y), 0).r;
        }
    }
    let area = end - start;
    let mean = sum / f32(area.x * area.y);
    textureStore(dst, id.xy, vec4<f32>(mean, mean * mean, 0.0, 0.0));
}
