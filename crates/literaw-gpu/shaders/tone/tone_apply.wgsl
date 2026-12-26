@group(0) @binding(0) var<uniform> tp: ToneParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var coef: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var dst: texture_storage_2d<rgba16float, write>;

const F16_MAX = 65504.0;

fn coef_pos(pixel: vec2<u32>) -> vec2<f32> {
    return (vec2<f32>(tp.roi.xy + pixel) + vec2<f32>(0.5)) / tp.grid.z;
}

fn bilinear(pixel: vec2<u32>) -> vec2<f32> {
    let edge = vec2<i32>(textureDimensions(coef)) - vec2<i32>(1);
    let p = clamp(coef_pos(pixel) - vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(edge));
    let lo = vec2<i32>(p);
    let hi = min(lo + vec2<i32>(1), edge);
    let t = fract(p);
    let a = textureLoad(coef, lo, 0).rg;
    let b = textureLoad(coef, vec2<i32>(hi.x, lo.y), 0).rg;
    let c = textureLoad(coef, vec2<i32>(lo.x, hi.y), 0).rg;
    let d = textureLoad(coef, hi, 0).rg;
    return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
}

fn apply(pixel: vec2<u32>, ab: vec2<f32>) {
    let px = textureLoad(src, pixel, 0);
    let finite = (bitcast<vec3<u32>>(px.rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
    let rgb = select(vec3<f32>(0.0), px.rgb, finite);
    let l = log_lum(rgb, tp);
    let base = ab.x * l + ab.y;
    let l3 = tone_pointwise(l + tone_delta_hs(base, tp), tp);
    // RGBA16F storage must stay finite even if a positive gain takes a highlight past its range.
    let out = clamp(rgb * tone_gain(l, l3, tp), vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
    textureStore(dst, pixel, vec4<f32>(out, px.a));
}

@compute @workgroup_size(16, 16)
fn manual(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    var ab = vec2<f32>(0.0);
    if (any(tp.amps.xy != vec2<f32>(0.0))) { ab = bilinear(id.xy); }
    apply(id.xy, ab);
}

@compute @workgroup_size(16, 16)
fn filtered(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    var ab = vec2<f32>(0.0);
    if (any(tp.amps.xy != vec2<f32>(0.0))) {
        ab = textureSampleLevel(coef, samp, coef_pos(id.xy) * tp.grid.xy, 0.0).rg;
    }
    apply(id.xy, ab);
}
