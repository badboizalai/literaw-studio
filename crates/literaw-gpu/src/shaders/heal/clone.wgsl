// SPEC-M06: linear input RGB, preserving the destination's fourth component.
struct Level {
    size: vec2<u32>,
    start: u32,
    _pad: u32,
}

struct Params {
    size: vec2<u32>,
    origin: vec2<u32>,
    offset: vec2<f32>,
    _pad: vec2<u32>,
    fine: Level,
    coarse: Level,
}

@group(0) @binding(0) var<storage, read> image: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> alpha: array<f32>;
@group(0) @binding(2) var<uniform> p: Params;
@group(0) @binding(3) var<storage, read_write> output: array<vec4<f32>>;

fn image_index(at: vec2<u32>) -> u32 {
    return at.y * p.size.x + at.x;
}

fn pixel(at: vec2<i32>) -> vec3<f32> {
    let xy = vec2<u32>(clamp(at, vec2<i32>(0), vec2<i32>(p.size) - 1));
    return image[image_index(xy)].rgb;
}

fn source(at: vec2<i32>) -> vec3<f32> {
    // Add the integer displacement separately so large coordinates do not round
    // away the subpixel fraction. The one-pixel Poisson stencil extends at edges.
    let base = at + vec2<i32>(floor(p.offset));
    let f = fract(p.offset);
    let top = mix(pixel(base), pixel(base + vec2<i32>(1, 0)), f.x);
    let bottom = mix(pixel(base + vec2<i32>(0, 1)), pixel(base + 1), f.x);
    return mix(top, bottom, f.y);
}

@compute @workgroup_size(8, 8)
fn clone_roi(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= p.size)) { return; }
    let i = image_index(id.xy);
    let dst = image[i];
    let a = alpha[i];
    output[i] = dst;
    if (a > 0.0) {
        output[i] = vec4<f32>(mix(dst.rgb, source(vec2<i32>(id.xy)), a), dst.a);
    }
}
