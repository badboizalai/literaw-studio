// SPEC-P05 §5: dehaze (linear RGB) -> clarity (ℓ) -> texture (ℓ). Append after color/common.wgsl,
// color/oklab.wgsl, presence/common.wgsl and presence/light.wgsl. A slider at 0 removes its branch.
override HAS_DEHAZE : bool = false;
override HAS_CLARITY : bool = false;
override HAS_TEXTURE : bool = false;
override SKIN_PROTECT : bool = false;

@group(0) @binding(0) var<uniform> pp: PresenceParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var haze_ab: texture_2d<f32>;
@group(0) @binding(3) var clar_ab: texture_2d<f32>;
@group(0) @binding(4) var detail: texture_2d<f32>;
@group(0) @binding(5) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var ell_dst: texture_storage_2d<r32float, write>;

const F16_MAX = 65504.0;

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

fn dehaze(rgb: vec3<f32>, pixel: vec2<u32>) -> vec3<f32> {
    let i = haze_input(rgb, pp);
    let atmos = pp.atmos.xyz;
    let d = pp.k.z;
    if (d > 0.0) {
        let ab = sample_ab(haze_ab, pixel, pp.atmos.w);
        let t = max(1.0 - pp.haze.y * d * (ab.x * dot(i, LUMA) + ab.y), pp.haze.z);
        return max((i - atmos) / t + atmos, i / 16.0) * pp.haze.x;
    }
    let tau = max(1.0 + pp.haze.w * d, 0.0);
    return (tau * i + (1.0 - tau) * atmos) * pp.haze.x;
}

// Only positive gains are reduced on skin (REQ-P05-17). The weight reads the N10 input.
fn protect(gain: f32, rgb: vec3<f32>) -> f32 {
    if (!SKIN_PROTECT || gain <= 0.0) { return gain; }
    let lab = oklab_from_rec2020(rgb);
    let chroma = length(lab.yz);
    if (chroma <= pp.skin_c.x) { return gain; } // zero weight; atan2(0, 0) is undefined
    let lch = vec3<f32>(lab.x, chroma, atan2(lab.z, lab.y));
    return gain * (1.0 - pp.clar.y * skin_weight(lch, SkinBand(pp.skin, pp.skin_c, pp.skin_l)));
}

struct Stage {
    rgb: vec3<f32>, // input after dehaze
    ell: f32,       // its log luminance
    adjusted: f32,  // ℓ after clarity
}

fn before_texture(input: vec3<f32>, pixel: vec2<u32>) -> Stage {
    var rgb = input;
    if (HAS_DEHAZE) { rgb = dehaze(input, pixel); }
    let l = log_lum(rgb);
    var adjusted = l;
    if (HAS_CLARITY) {
        let ab = sample_ab(clar_ab, pixel, pp.grid.z);
        let base = ab.x * l + ab.y;
        let z = base / pp.clar.x;
        adjusted += protect(pp.k.y, input) * exp(-0.5 * z * z) * (l - base);
    }
    return Stage(rgb, l, adjusted);
}

// ℓ for the clarity grid (HAS_CLARITY off) or for the texture bands.
@compute @workgroup_size(16, 16)
fn ell(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(ell_dst))) { return; }
    let stage = before_texture(finite_rgb(textureLoad(src, id.xy, 0).rgb), id.xy);
    textureStore(ell_dst, id.xy, vec4<f32>(stage.adjusted, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let px = textureLoad(src, id.xy, 0);
    let input = finite_rgb(px.rgb);
    let stage = before_texture(input, id.xy);
    var adjusted = stage.adjusted;
    if (HAS_TEXTURE) {
        let d = textureLoad(detail, id.xy, 0).r;
        let e = d / pp.tex.z;
        adjusted += protect(pp.k.x, input) * d / (1.0 + e * e);
    }
    let gain = exp2(clamp(adjusted - stage.ell, -pp.tex.w, pp.tex.w));
    let out = clamp(stage.rgb * gain, vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
    textureStore(dst, id.xy, vec4<f32>(out, px.a));
}
