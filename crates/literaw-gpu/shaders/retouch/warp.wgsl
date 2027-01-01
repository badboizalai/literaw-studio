// SPEC-R05: prefiltered face fields, followed in inverse order after the manual grid.
struct WarpUniforms {
    origin: vec2<f32>,
    x_hat: vec2<f32>,
    scale: vec2<f32>,
    n: u32,
    filter_mode: u32,
    manual_scale: vec2<f32>,
    pad: vec2<f32>,
}

struct Face {
    grid: WarpUniforms,
    offset: u32,
    pad1: u32,
    pad2: u32,
    pad3: u32,
}

struct Tile {
    source: vec4<u32>, // xy origin, zw size
    output: vec4<u32>,
    manual_size: vec2<u32>,
    manual_long_px: f32,
    filter_mode: u32,
    face_count: u32,
    pad1: u32,
    pad2: u32,
    pad3: u32,
}

@group(0) @binding(0) var<uniform> tile: Tile;
@group(0) @binding(1) var<storage, read> source_rgba: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> output_rgba: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> faces: array<Face>;
@group(0) @binding(4) var<storage, read> coefficients: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read> manual: array<vec2<f32>>;

fn basis(t: f32) -> vec4<f32> {
    let s = 1.0 - t;
    return vec4<f32>(
        s * s * s,
        3.0 * t * t * t - 6.0 * t * t + 4.0,
        3.0 * s * s * s - 6.0 * s * s + 4.0,
        t * t * t,
    ) / 6.0;
}

fn sample_face(p: vec2<f32>, face: Face) -> vec2<f32> {
    let grid = face.grid;
    let delta = p - grid.origin;
    let y_hat = vec2<f32>(-grid.x_hat.y, grid.x_hat.x);
    let last = f32(grid.n - 1u);
    let axes = vec2<f32>(dot(delta, grid.x_hat), dot(delta, y_hat)) * grid.scale;
    let relative = axes * (2.0 / last);
    let radius_sq = dot(relative, relative);
    if radius_sq >= 1.0 {
        return vec2<f32>(0.0);
    }
    // CHG-0102: quintic window across the inside 1/32 of the ellipse.
    var weight = 1.0;
    if radius_sq > (31.0 / 32.0) * (31.0 / 32.0) {
        let t = (1.0 - sqrt(radius_sq)) * 32.0;
        weight = t * t * t * (10.0 + t * (-15.0 + t * 6.0));
    }
    let position = axes + last * 0.5;
    let cell = min(floor(position), vec2<f32>(last - 1.0));
    let fraction = position - cell;
    let index = vec2<u32>(cell);
    let wx = basis(fraction.x);
    let wy = basis(fraction.y);
    var displacement = vec2<f32>(0.0);
    for (var y = 0u; y < 4u; y++) {
        let row = face.offset + (index.y + y) * (grid.n + 2u) + index.x;
        for (var x = 0u; x < 4u; x++) {
            displacement += coefficients[row + x] * (wx[x] * wy[y]);
        }
    }
    return displacement * weight;
}

fn sample_manual(p: vec2<f32>) -> vec2<f32> {
    if tile.manual_size.x == 0u {
        return vec2<f32>(0.0);
    }
    let last = tile.manual_size - 1u;
    let long = f32(max(tile.manual_size.x, tile.manual_size.y));
    let g = clamp(p * (long / tile.manual_long_px) - 0.5, vec2<f32>(0.0), vec2<f32>(last));
    let lo = vec2<u32>(g);
    let hi = min(lo + 1u, last);
    let w = tile.manual_size.x;
    let f = fract(g);
    let a = mix(manual[lo.y * w + lo.x], manual[lo.y * w + hi.x], f.x);
    let b = mix(manual[hi.y * w + lo.x], manual[hi.y * w + hi.x], f.x);
    return mix(a, b, f.y) * tile.manual_long_px;
}

fn source_at(p: vec2<i32>) -> vec4<f32> {
    let local = vec2<u32>(clamp(p - vec2<i32>(tile.source.xy), vec2<i32>(0), vec2<i32>(tile.source.zw) - 1));
    return source_rgba[local.y * tile.source.z + local.x];
}

fn lanczos2(x: f32) -> f32 {
    if abs(x) < 1e-5 {
        return 1.0;
    }
    let a = 3.14159265359 * x;
    return sin(a) * sin(0.5 * a) / (0.5 * a * a);
}

fn resample(p: vec2<f32>) -> vec4<f32> {
    let pos = p - 0.5;
    let base = vec2<i32>(floor(pos));
    let f = fract(pos);
    let a = source_at(base);
    let b = source_at(base + vec2<i32>(1, 0));
    let c = source_at(base + vec2<i32>(0, 1));
    let d = source_at(base + vec2<i32>(1, 1));
    if tile.filter_mode == 0u {
        return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
    }
    let offsets = vec4<f32>(-1.0, 0.0, 1.0, 2.0);
    let dx = f.x - offsets;
    let dy = f.y - offsets;
    let wx = vec4<f32>(lanczos2(dx.x), lanczos2(dx.y), lanczos2(dx.z), lanczos2(dx.w));
    let wy = vec4<f32>(lanczos2(dy.x), lanczos2(dy.y), lanczos2(dy.z), lanczos2(dy.w));
    var pixel = vec4<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            pixel += source_at(base + vec2<i32>(x - 1, y - 1)) * (wx[x] * wy[y]);
        }
    }
    let sums = vec4<f32>(1.0);
    return clamp(pixel / (dot(wx, sums) * dot(wy, sums)), min(min(a, b), min(c, d)), max(max(a, b), max(c, d)));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.output.zw) {
        return;
    }
    let pixel = tile.output.xy + id.xy;
    let center = vec2<f32>(pixel) + 0.5;
    let movement = sample_manual(center);
    let after_manual = center + movement;
    var face_delta = vec2<f32>(0.0);
    for (var i = 0u; i < tile.face_count; i++) {
        face_delta += sample_face(after_manual, faces[i]);
    }

    let out_index = id.y * tile.output.z + id.x;
    if all(movement + face_delta == vec2<f32>(0.0)) {
        output_rgba[out_index] = source_at(vec2<i32>(pixel));
    } else {
        output_rgba[out_index] = resample(after_manual + face_delta);
    }
}
