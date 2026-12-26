// Vertical box mean with clamped borders and a radius of at most 16.
const WIDTH = 16u;
const HEIGHT = 16u;
const MAX_RADIUS = 16u;
@group(0) @binding(0) var<uniform> radius: u32;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;
var<workgroup> rows: array<array<vec2<f32>, WIDTH>, HEIGHT + 2u * MAX_RADIUS>;

@compute @workgroup_size(WIDTH, HEIGHT)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let size = textureDimensions(dst);
    let x = i32(min(id.x, size.x - 1u));
    let bottom = i32(size.y) - 1;
    for (var i = 0u; i < HEIGHT + 2u * MAX_RADIUS; i += HEIGHT) {
        let y = clamp(i32(id.y + i) - i32(MAX_RADIUS), 0, bottom);
        rows[lid.y + i][lid.x] = textureLoad(src, vec2<i32>(x, y), 0).rg;
    }
    workgroupBarrier();
    if (any(id.xy >= size)) { return; }
    var sum = vec2<f32>(0.0);
    for (var i = lid.y + MAX_RADIUS - radius; i <= lid.y + MAX_RADIUS + radius; i++) {
        sum += rows[i][lid.x];
    }
    textureStore(dst, id.xy, vec4<f32>(sum / f32(2u * radius + 1u), 0.0, 0.0));
}
