// CHG-0076 §4.4: downsample to L3, take p5 luminance per cell, then smooth the veil.
// pp.grid holds (downsample step, L3 cell edge, smoothing sigma in cells, 0).
@group(0) @binding(0) var<uniform> pp: PresenceParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rg32float, write>;

const VEIL_PERCENTILE = 0.05;
const VEIL_SIGMA_RANGE = 0.04; // JointBilateral::SIGMA_R
const MIN_SMOOTH_SIGMA = 0.1; // matches CPU joint_bilateral_multi

@compute @workgroup_size(16, 16)
fn downsample(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let step = u32(pp.grid.x);
    let lo = id.xy * step;
    let hi = min(lo + step, textureDimensions(src));
    var sum = vec3<f32>(0.0);
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            sum += max(finite_rgb(textureLoad(src, vec2<u32>(x, y), 0).rgb), vec3<f32>(0.0));
        }
    }
    let count = f32((hi.x - lo.x) * (hi.y - lo.y));
    let luminance = dot(sum / count, LUMA) / pp.haze.x;
    textureStore(dst, id.xy, vec4<f32>(luminance, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(16, 16)
fn percentile(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let cell = u32(pp.grid.y);
    let lo = id.xy * cell;
    let hi = min(lo + cell, textureDimensions(src));
    let size = hi - lo;
    let count = size.x * size.y;
    let rank = f32(count - 1u) * VEIL_PERCENTILE;
    let upper = u32(ceil(rank));
    // Select only the lowest values. Row-major index breaks ties so repeated values keep their
    // multiplicity, and partial edge cells use their actual sample count.
    var previous = -1.0;
    var previous_index = 0u;
    var lower_value = 0.0;
    var sum = 0.0;
    for (var n = 0u; n <= upper; n++) {
        var best = 3.402823466e38;
        var best_index = 0u;
        for (var j = 0u; j < count; j++) {
            let p = lo + vec2<u32>(j % size.x, j / size.x);
            let value = textureLoad(src, p, 0).r;
            if (n == 0u) { sum += value; }
            if (value < best && (value > previous || (value == previous && j > previous_index))) {
                best = value;
                best_index = j;
            }
        }
        lower_value = previous;
        previous = best;
        previous_index = best_index;
    }
    let low = mix(previous, lower_value, f32(upper) - rank);
    let veil = min(low / dot(pp.atmos.xyz, LUMA), 1.0);
    let lightness = pow(sum / f32(count), 1.0 / 3.0);
    textureStore(dst, id.xy, vec4<f32>(veil, lightness, 0.0, 0.0));
}

@compute @workgroup_size(16, 16)
fn smooth_veil(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let p = vec2<i32>(id.xy);
    let center = textureLoad(src, p, 0).rg;
    let sigma = pp.grid.z;
    if (sigma < MIN_SMOOTH_SIGMA) {
        textureStore(dst, p, vec4<f32>(center, 0.0, 0.0));
        return;
    }
    let radius = vec2<i32>(i32(ceil(2.0 * sigma)));
    let lo = max(p - radius, vec2<i32>(0));
    let hi = min(p + radius + 1, vec2<i32>(textureDimensions(src)));
    var sum = vec2<f32>(0.0);
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let q = vec2<i32>(x, y);
            let v = textureLoad(src, q, 0).rg;
            let delta = vec2<f32>(q - p) / sigma;
            let range = (v.y - center.y) / VEIL_SIGMA_RANGE;
            let weight = exp(-0.5 * (dot(delta, delta) + range * range));
            sum += weight * vec2<f32>(v.x, 1.0);
        }
    }
    textureStore(dst, p, vec4<f32>(clamp(sum.x / sum.y, 0.0, 1.0), center.y, 0.0, 0.0));
}
