// SPEC-R02: signed, scale-normalized Laplacian on the five R01 Gaussian
// planes of X - B2, followed by 3×3×3 maxima. Dark uses +σ², red uses -σ².
struct LogParams {
    scales: vec4<f32>,
    size: vec2<u32>,
    last_scale: f32,
    _pad: u32,
}

const LEVELS: u32 = 5u;
@group(0) @binding(0) var<uniform> params: LogParams;
@group(0) @binding(1) var<storage, read> smoothed: array<f32>;
@group(0) @binding(2) var<storage, read_write> responses: array<f32>;
@group(0) @binding(3) var<storage, read_write> peaks: array<u32>;

fn interior(p: vec2<u32>) -> bool {
    return all(p > vec2<u32>(0u)) && all(p + 1u < params.size);
}

@compute @workgroup_size(8, 8)
fn laplacian(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= params.size) { return; }
    let w = params.size.x;
    let n = w * params.size.y;
    let i = id.z * n + id.y * w + id.x;
    if !interior(id.xy) {
        responses[i] = 0.0;
        return;
    }
    let scale = select(params.last_scale, params.scales[min(id.z, 3u)], id.z < 4u);
    let c = smoothed[i];
    let xx = (smoothed[i - 1u] - c) + (smoothed[i + 1u] - c);
    let yy = (smoothed[i - w] - c) + (smoothed[i + w] - c);
    responses[i] = scale * (xx + yy);
}

fn is_maximum(k: u32, i: u32, w: u32, n: u32) -> bool {
    let current = responses[k * n + i];
    if !(current > 0.0) { return false; }
    let first = max(k, 1u) - 1u;
    let last = min(k + 1u, LEVELS - 1u);
    for (var level = first; level <= last; level++) {
        let offset = level * n;
        for (var row = i - w; row <= i + w; row += w) {
            for (var j = row - 1u; j <= row + 1u; j++) {
                let neighbor = responses[offset + j];
                // Equal values go to the lower scale, then the earlier pixel.
                let wins_tie = k < level || (k == level && i <= j);
                if !(current > neighbor || (current >= neighbor && wins_tie)) {
                    return false;
                }
            }
        }
    }
    return true;
}

@compute @workgroup_size(8, 8)
fn extrema(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= params.size) { return; }
    let w = params.size.x;
    let i = id.y * w + id.x;
    var mask = 0u;
    if interior(id.xy) {
        for (var k = 0u; k < LEVELS; k++) {
            if is_maximum(k, i, w, w * params.size.y) {
                mask |= 1u << k;
            }
        }
    }
    peaks[i] = mask;
}
