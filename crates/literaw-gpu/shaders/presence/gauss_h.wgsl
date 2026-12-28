// SPEC-P05 §5.3: horizontal pass of G_σ1 and G_σ2 on ℓ, clamped borders, radius at most 32.
const WIDTH = 256u;
const MAX_RADIUS = 32u;
struct Kernel {
    radius: vec4<u32>,
    weights: array<vec4<f32>, MAX_RADIUS + 1u>, // xy = weight of σ1, σ2 at this distance
}
@group(0) @binding(0) var<uniform> kernel: Kernel;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;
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
    let center = lid.x + MAX_RADIUS;
    var sum = kernel.weights[0].xy * row[center];
    for (var i = 1u; i <= kernel.radius.x; i++) {
        sum += kernel.weights[i].xy * (row[center - i] + row[center + i]);
    }
    textureStore(dst, id.xy, vec4<f32>(sum, 0.0, 0.0));
}
