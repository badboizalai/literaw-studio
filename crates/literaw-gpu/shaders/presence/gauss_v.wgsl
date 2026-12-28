// SPEC-P05 §5.3: vertical pass, then D_t = G_σ1 * ℓ − G_σ2 * ℓ.
const WIDTH = 16u;
const HEIGHT = 16u;
const MAX_RADIUS = 32u;
struct Kernel {
    radius: vec4<u32>,
    weights: array<vec4<f32>, MAX_RADIUS + 1u>, // xy = weight of σ1, σ2 at this distance
}
@group(0) @binding(0) var<uniform> kernel: Kernel;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<r32float, write>;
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
    let center = lid.y + MAX_RADIUS;
    var sum = kernel.weights[0].xy * rows[center][lid.x];
    for (var i = 1u; i <= kernel.radius.x; i++) {
        sum += kernel.weights[i].xy * (rows[center - i][lid.x] + rows[center + i][lid.x]);
    }
    textureStore(dst, id.xy, vec4<f32>(sum.x - sum.y, 0.0, 0.0, 0.0));
}
