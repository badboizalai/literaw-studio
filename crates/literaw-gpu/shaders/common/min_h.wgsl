// Horizontal minimum with clamped borders and a radius of at most 16.
const WIDTH = 256u;
const MAX_RADIUS = 16u;
@group(0) @binding(0) var<uniform> radius: u32;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<r32float, write>;
var<workgroup> row: array<f32, WIDTH + 2u * MAX_RADIUS>;

@compute @workgroup_size(WIDTH, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>) {
    let size = textureDimensions(dst);
    let x = i32(id.x) - i32(MAX_RADIUS);
    let right = i32(size.x) - 1;
    row[lid.x] = textureLoad(src, vec2<i32>(clamp(x, 0, right), i32(id.y)), 0).r;
    if (lid.x < 2u * MAX_RADIUS) {
        row[lid.x + WIDTH] = textureLoad(src, vec2<i32>(clamp(x + i32(WIDTH), 0, right), i32(id.y)), 0).r;
    }
    workgroupBarrier();
    if (id.x >= size.x) { return; }
    var low = row[lid.x + MAX_RADIUS];
    for (var i = lid.x + MAX_RADIUS - radius; i <= lid.x + MAX_RADIUS + radius; i++) {
        low = min(low, row[i]);
    }
    textureStore(dst, id.xy, vec4<f32>(low, 0.0, 0.0, 0.0));
}
