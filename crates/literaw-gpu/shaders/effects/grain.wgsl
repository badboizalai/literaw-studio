
// SPEC-L03 §6 (CHG-0101). Include after color/common.wgsl and color/transfer.wgsl.
// The caller resolves the seed, canonical L0 octave weights and footprint taps
// and passes finite scene-linear Rec.2020 RGB and global V coordinates in L0 px.
struct GrainParams {
    seed: u32,
    sample_count: u32,
    frequency: f32,
    amplitude: f32,
    octave_weights: vec3<f32>,
    sample_step: f32,
    sample_weights: vec2<f32>, // Inner tap and outer tap weights along either axis.
}

fn grain_pcg3d(input: vec3<u32>) -> vec3<u32> {
    var v = input * 1664525u + vec3<u32>(1013904223u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return v;
}

fn grain_node(cell: vec2<i32>, seed: u32) -> f32 {
    let h = grain_pcg3d(vec3<u32>(bitcast<vec2<u32>>(cell), seed));
    let u = vec4<f32>(vec4<u32>(h, h.x ^ h.y ^ h.z)) * (1.0 / 4294967296.0);
    return (u.x + u.y + u.z + u.w - 2.0) * sqrt(3.0);
}

fn grain_value_noise(q: vec2<f32>, seed: u32) -> f32 {
    let cell = vec2<i32>(floor(q));
    let t = fract(q);
    let s = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
    let a = grain_node(cell, seed);
    let b = grain_node(cell + vec2<i32>(1, 0), seed);
    let c = grain_node(cell + vec2<i32>(0, 1), seed);
    let d = grain_node(cell + vec2<i32>(1, 1), seed);
    let top = a + (b - a) * s.x;
    let bottom = c + (d - c) * s.x;
    return top + (bottom - top) * s.y;
}

fn grain_noise(v: vec2<f32>, p: GrainParams) -> f32 {
    var sum = 0.0;
    for (var o = 0u; o < 3u; o += 1u) {
        let weight = p.octave_weights[o];
        if (weight == 0.0) {
            break;
        }
        let frequency = p.frequency * f32(1u << o);
        let seed = p.seed ^ (o * 0x68e31da4u);
        sum += weight * grain_value_noise(v * frequency, seed);
    }
    return sum;
}

fn grain_luma_inv(p: f32, drt: DrtParams) -> f32 {
    let q = clamp(p, 0.0, 1.0);
    if (q > 0.98) {
        // Evaluate 1 - (1 - z)^2.4 directly. Rounding the EOTF to f32
        // first loses significant bits in the denominator of T^-1.
        let z = (1.0 - q) / 1.055;
        let gap = max(z * (2.4 + z * (-1.68 + z * (0.224 + z * 0.0336))), 1.0 - drt.misc.y);
        return drt.curve.w * pow((1.0 - gap) / gap, drt.curve.z);
    }
    let t = srgb_eotf(vec3<f32>(q)).x;
    return drt_t_inv(vec3<f32>(t), drt.curve, drt.misc.y).x;
}

fn grain_luma_sample(v: vec2<f32>, p: GrainParams, drt: DrtParams,
                     base: f32, y: f32, gain: f32, above: f32) -> f32 {
    let delta = gain * grain_noise(v, p);
    if (delta == 0.0) {
        return base;
    }
    return grain_luma_inv(y + delta, drt) + above;
}

fn grain_apply(rgb: vec3<f32>, v: vec2<f32>, p: GrainParams, drt: DrtParams) -> vec3<f32> {
    if (p.amplitude == 0.0) {
        return rgb;
    }
    let y_lin = dot(rgb, vec3<f32>(0.2627, 0.6780, 0.0593));
    let black = y_lin < (1.0 / 65536.0);
    var base = 0.0;
    var y = 0.0;
    var gain = 0.15 * p.amplitude;
    var above = 0.0;
    if (!black) {
        base = y_lin;
        let y_max = grain_luma_inv(1.0, drt);
        let t = drt_t(vec3<f32>(min(y_lin, y_max)), drt.curve).x;
        y = srgb_oetf(vec3<f32>(min(t, drt.misc.y))).x;
        gain = p.amplitude * clamp(4.0 * y * (1.0 - y), 0.15, 1.0);
        above = max(0.0, y_lin - y_max);
    }

    var result_y: f32;
    if (p.sample_count == 1u) {
        result_y = grain_luma_sample(v, p, drt, base, y, gain, above);
    } else {
        let last = p.sample_count - 1u;
        let center = 0.5 * f32(last);
        var change = 0.0;
        for (var j = 0u; j <= last; j += 1u) {
            let dy = (f32(j) - center) * p.sample_step;
            let wy = select(p.sample_weights.x, p.sample_weights.y, j == 0u || j == last);
            for (var i = 0u; i <= last; i += 1u) {
                let dx = (f32(i) - center) * p.sample_step;
                let wx = select(p.sample_weights.x, p.sample_weights.y, i == 0u || i == last);
                let value = grain_luma_sample(v + vec2<f32>(dx, dy), p, drt, base, y, gain, above);
                change += wx * wy * (value - base);
            }
        }
        result_y = base + change;
    }
    if (black) {
        return rgb + vec3<f32>(result_y);
    }
    return rgb * (result_y / y_lin);
}
