// SPEC-P05 N08 (CHG-0076). Bilateral grid slice and tone gain, after tone/common.wgsl.
@group(0) @binding(0) var<uniform> tp: ToneParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var grid: texture_3d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var dst: texture_storage_2d<rgba16float, write>;

const F16_MAX = 65504.0;
// Same values as `BilateralGridConsts` in literaw-core and bilateral_splat.wgsl.
const RANGE = vec2<f32>(-12.0, 10.0);
const RANGE_STEP = 0.5;

fn finite_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let finite = (bitcast<vec3<u32>>(rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
    return select(vec3<f32>(0.0), rgb, finite);
}

fn grid_pos(pixel: vec2<u32>, l: f32) -> vec3<f32> {
    let xy = vec2<f32>(tp.roi.xy + pixel) / tp.grid.z;
    return vec3<f32>(xy, (clamp(l, RANGE.x, RANGE.y) - RANGE.x) / RANGE_STEP);
}

fn trilinear(p: vec3<f32>) -> vec2<f32> {
    let edge = vec3<i32>(textureDimensions(grid)) - vec3<i32>(1);
    let lo = vec3<i32>(p);
    let t = fract(p);
    var sum = vec2<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let o = vec3<i32>(i & 1, (i >> 1u) & 1, i >> 2u);
        let w = select(vec3<f32>(1.0) - t, t, o == vec3<i32>(1));
        sum += w.x * w.y * w.z * textureLoad(grid, min(lo + o, edge), 0).rg;
    }
    return sum;
}

fn apply(pixel: vec2<u32>, rgb: vec3<f32>, alpha: f32, l: f32, cell: vec2<f32>) {
    var base = l;
    if (cell.y > 0.0) { base = cell.x / cell.y; }
    let l3 = tone_pointwise(l + tone_delta_hs(base, tp), tp);
    // RGBA16F storage must stay finite even if a positive gain takes a highlight past its range.
    let out = clamp(rgb * tone_gain(l, l3, tp), vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
    textureStore(dst, pixel, vec4<f32>(out, alpha));
}

@compute @workgroup_size(16, 16)
fn manual(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let px = textureLoad(src, id.xy, 0);
    let rgb = finite_rgb(px.rgb);
    let l = log_lum(rgb, tp);
    apply(id.xy, rgb, px.a, l, trilinear(grid_pos(id.xy, l)));
}

@compute @workgroup_size(16, 16)
fn filtered(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let px = textureLoad(src, id.xy, 0);
    let rgb = finite_rgb(px.rgb);
    let l = log_lum(rgb, tp);
    let uvw = (grid_pos(id.xy, l) + vec3<f32>(0.5)) / vec3<f32>(textureDimensions(grid));
    apply(id.xy, rgb, px.a, l, textureSampleLevel(grid, samp, uvw, 0.0).rg);
}
