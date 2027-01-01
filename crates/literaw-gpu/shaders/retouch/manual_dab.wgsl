// Applies a dab at the effective pressure approved by the CPU Jacobian limiter.
struct Dab {
    size: vec2<u32>,
    center: vec2<f32>,
    delta: vec2<f32>,
    radius: f32,
    strength: f32,
    limit: f32,
    mode: u32,
}

@group(0) @binding(0) var<uniform> dab: Dab;
@group(0) @binding(1) var<storage, read> previous: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> updated: array<vec2<f32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= dab.size) {
        return;
    }
    let i = id.y * dab.size.x + id.x;
    let pos = (vec2<f32>(id.xy) + 0.5) / f32(max(dab.size.x, dab.size.y));
    let rel = pos - dab.center;
    let dist_sq = dot(rel, rel);
    if dist_sq >= dab.radius * dab.radius || dab.strength == 0.0 {
        updated[i] = previous[i];
        return;
    }
    let sigma = 0.45 * dab.radius;
    let s = dab.strength * exp(-dist_sq / (2.0 * sigma * sigma));
    var value = previous[i];
    switch dab.mode {
        case 0u: { value -= dab.delta * (0.5 * s); }
        case 1u: { value += rel * (0.05 * s); }
        case 2u: { value -= rel * (0.05 * s); }
        default: { value *= 1.0 - 0.35 * s; }
    }
    let len = length(value);
    if len > dab.limit {
        value *= dab.limit / len;
    }
    updated[i] = value;
}
