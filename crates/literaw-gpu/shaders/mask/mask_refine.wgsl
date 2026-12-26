// T-M04-08 / M04 plan §2.6. The host selects the mip and maps S pixel centers through O.
struct MaskRefineParams {
    source_size: vec2<u32>,
    padded_size: vec2<u32>,
    out_offset: vec2<u32>,
    out_size: vec2<u32>,
    radius: u32,
    spatial_exp: f32,
    row_words: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> params: MaskRefineParams;
@group(0) @binding(1) var<storage, read> source: array<u32>;
@group(0) @binding(2) var<storage, read> positions: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> alpha: array<f32>;
@group(0) @binding(4) var<storage, read> guide: array<f32>;
@group(0) @binding(5) var<storage, read_write> packed_output: array<u32>;

fn source_texel(p: vec2<u32>) -> f32 {
    let i = p.y * params.source_size.x + p.x;
    return f32((source[i / 4u] >> (8u * (i % 4u))) & 255u) / 255.0;
}

@compute @workgroup_size(8, 8)
fn resample(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= params.padded_size) {
        return;
    }
    let i = id.y * params.padded_size.x + id.x;
    let p = positions[i];
    if !(all(p >= vec2<f32>(0.0)) && all(p <= vec2<f32>(params.source_size))) {
        alpha[i] = -1.0; // Outside the affine domain.
        return;
    }
    let last = params.source_size - vec2<u32>(1u);
    let q = clamp(p - vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(last));
    let lo = vec2<u32>(q);
    let hi = min(lo + vec2<u32>(1u), last);
    let f = fract(q);
    let upper = mix(source_texel(lo), source_texel(vec2<u32>(hi.x, lo.y)), f.x);
    let lower = mix(source_texel(vec2<u32>(lo.x, hi.y)), source_texel(hi), f.x);
    alpha[i] = mix(upper, lower, f.y);
}

fn oklab(i: u32) -> vec3<f32> {
    return vec3<f32>(guide[3u*i], guide[3u*i + 1u], guide[3u*i + 2u]);
}

fn refined(p: vec2<i32>) -> f32 {
    let stride = params.padded_size.x;
    let center = u32(p.y) * stride + u32(p.x);
    let value = alpha[center];
    if value < 0.0 || params.radius == 0u {
        return max(value, 0.0);
    }
    let color = oklab(center);
    let radius = vec2<i32>(i32(params.radius));
    let lo = max(p - radius, vec2<i32>(0));
    let hi = min(p + radius, vec2<i32>(params.padded_size) - vec2<i32>(1));
    // Same Oklab range sigma as M01 JointBilateral::SIGMA_R.
    let range_exp = -0.5 / (0.04 * 0.04);
    var sum = 0.0;
    var norm = 0.0;
    for (var y = lo.y; y <= hi.y; y++) {
        for (var x = lo.x; x <= hi.x; x++) {
            let i = u32(y) * stride + u32(x);
            let dp = vec2<f32>(vec2<i32>(x, y) - p);
            let dc = oklab(i) - color;
            let weight = exp(params.spatial_exp * dot(dp, dp) + range_exp * dot(dc, dc));
            sum += weight * max(alpha[i], 0.0);
            norm += weight;
        }
    }
    return sum / norm;
}

// Four R8 texels per storage word, then copy to an R8Unorm texture using aligned rows.
@compute @workgroup_size(8, 8)
fn refine_and_pack(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x * 4u;
    if x >= params.out_size.x || id.y >= params.out_size.y {
        return;
    }
    var word = 0u;
    for (var lane = 0u; lane < 4u && x + lane < params.out_size.x; lane++) {
        let p = vec2<i32>(vec2<u32>(x + lane, id.y) + params.out_offset);
        let quantized = u32(floor(clamp(refined(p), 0.0, 1.0) * 255.0 + 0.5));
        word |= quantized << (8u * lane);
    }
    packed_output[id.y * params.row_words + id.x] = word;
}
