// CHG-0076: guided/DCP coefficients used only in patent-review builds.
@group(0) @binding(2) var haze_ab: texture_2d<f32>;
@group(0) @binding(3) var clar_ab: texture_2d<f32>;

// Bilinear coefficients at a full-image pixel, with the CPU reference's f32 weights.
fn sample_ab(tex: texture_2d<f32>, pixel: vec2<u32>, cell: f32) -> vec2<f32> {
    let edge = vec2<i32>(textureDimensions(tex)) - vec2<i32>(1);
    let pos = (vec2<f32>(pp.roi.xy + pixel) + vec2<f32>(0.5)) / cell - vec2<f32>(0.5);
    let p = clamp(pos, vec2<f32>(0.0), vec2<f32>(edge));
    let lo = vec2<i32>(p);
    let hi = min(lo + vec2<i32>(1), edge);
    let t = fract(p);
    let a = textureLoad(tex, lo, 0).rg;
    let b = textureLoad(tex, vec2<i32>(hi.x, lo.y), 0).rg;
    let c = textureLoad(tex, vec2<i32>(lo.x, hi.y), 0).rg;
    let d = textureLoad(tex, hi, 0).rg;
    return mix(mix(a, b, t.x), mix(c, d, t.x), t.y);
}

fn haze_veil(pixel: vec2<u32>, luminance: f32) -> f32 {
    let ab = sample_ab(haze_ab, pixel, pp.atmos.w);
    return ab.x * luminance + ab.y;
}

fn clarity_base(pixel: vec2<u32>, ell: f32) -> f32 {
    let ab = sample_ab(clar_ab, pixel, pp.grid.z);
    return ab.x * ell + ab.y;
}
