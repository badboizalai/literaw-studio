// SPEC-R01, CHG-0079: normalized Gaussian. Keep numerator and denominator
// together through both Gaussian passes and any change of resolution.
struct Blur {
    size: vec2<u32>,
    grid: vec2<u32>,
    stride: u32,
    radius: u32,
    center: f32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> blur: Blur;
@group(0) @binding(1) var<storage, read> values: array<f32>;
@group(0) @binding(2) var<storage, read> support: array<f32>;
@group(0) @binding(3) var<storage, read> pairs: array<vec2<f32>>;
@group(0) @binding(4) var<storage, read> weights: array<f32>;
@group(0) @binding(5) var<storage, read_write> filtered: array<vec2<f32>>;

fn premultiply(i: u32) -> vec2<f32> {
    let s = support[i];
    if s <= 0.0 {
        return vec2<f32>(0.0);
    }
    return vec2<f32>(s * (values[i] - blur.center), s);
}

@compute @workgroup_size(8, 8)
fn reduce(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= blur.grid) { return; }
    let dst = id.y * blur.grid.x + id.x;
    let step = i32(blur.stride);
    if step == 1 {
        filtered[dst] = premultiply(dst);
        return;
    }

    // Repeated [1 2 1]/4 decimation is this centered tent at the final stride.
    // Include the coarse center past the last source pixel for an odd footprint.
    let center = vec2<i32>(id.xy) * step;
    let lo = max(center - step + 1, vec2<i32>(0));
    let hi = min(center + step, vec2<i32>(blur.size));
    var total = vec2<f32>(0.0);
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let i = u32(y) * blur.size.x + u32(x);
            let d = vec2<i32>(step) - abs(vec2<i32>(x, y) - center);
            total += premultiply(i) * f32(d.x * d.y);
        }
    }
    let area = f32(step * step);
    filtered[dst] = total / (area * area);
}

fn convolve(index: u32, pos: u32, length: u32, step: u32) -> vec2<f32> {
    var total = pairs[index] * weights[0];
    let back = min(pos, blur.radius);
    let ahead = min(length - pos - 1u, blur.radius);
    for (var i = 1u; i <= back; i++) {
        total += pairs[index - i * step] * weights[i];
    }
    for (var i = 1u; i <= ahead; i++) {
        total += pairs[index + i * step] * weights[i];
    }
    return total;
}

@compute @workgroup_size(8, 8)
fn horizontal(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= blur.grid) { return; }
    let i = id.y * blur.grid.x + id.x;
    filtered[i] = convolve(i, id.x, blur.grid.x, 1u);
}

@compute @workgroup_size(8, 8)
fn vertical(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= blur.grid) { return; }
    let i = id.y * blur.grid.x + id.x;
    filtered[i] = convolve(i, id.y, blur.grid.y, blur.grid.x);
}

@compute @workgroup_size(8, 8)
fn expand(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= blur.size) { return; }
    let a = id.xy / blur.stride;
    let b = min(a + 1u, blur.grid - 1u);
    let f = vec2<f32>(id.xy % blur.stride) / f32(blur.stride);
    let top = mix(pairs[a.y * blur.grid.x + a.x], pairs[a.y * blur.grid.x + b.x], f.x);
    let bottom = mix(pairs[b.y * blur.grid.x + a.x], pairs[b.y * blur.grid.x + b.x], f.x);
    filtered[id.y * blur.size.x + id.x] = mix(top, bottom, f.y);
}
