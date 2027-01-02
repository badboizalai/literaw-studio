// SPEC-L03 T-L03-07 — N16 glow/Orton L3 Gaussian pyramid passes (contracts/effects-math.md §3–§4).
// Reference CPU: `prepare_light`, `bright_weight`, `pyramid_blur`, `downsample13`, `upsample2x`
// in crates/literaw-core/src/nodes/effects/cpu_ref.rs.

struct PyramidParams {
    threshold: f32,
    mode: u32,        // 0 = bloom, 1 = orton
    blur_radius: i32, // <= 6 (remaining sigma <= 2 px)
    _pad: u32,
    // Up to 16 normalized 1-D Gaussian weights (2 * blur_radius + 1 <= 13).
    weights: array<vec4<f32>, 4>,
}

@group(0) @binding(0) var<uniform> params: PyramidParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var dst_tex: texture_storage_2d<rgba32float, write>;

fn clean_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let exponent = vec3<u32>(0x7f800000u);
    let bad = (bitcast<vec3<u32>>(rgb) & exponent) == exponent;
    return select(rgb, vec3<f32>(0.0), bad);
}

fn load_clamped(dims: vec2<i32>, x: i32, y: i32) -> vec3<f32> {
    let p = clamp(vec2<i32>(x, y), vec2<i32>(0), dims - vec2<i32>(1));
    return textureLoad(src_tex, p, 0).rgb;
}

fn box2x2(dims: vec2<i32>, bx: i32, by: i32, dx: i32, dy: i32) -> vec3<f32> {
    let x0 = bx + dx;
    let y0 = by + dy;
    let x1 = x0 + 1;
    let y1 = y0 + 1;
    return 0.25 * (
        load_clamped(dims, x0, y0)
        + load_clamped(dims, x1, y0)
        + load_clamped(dims, x0, y1)
        + load_clamped(dims, x1, y1)
    );
}

fn kernel_weight(idx: u32) -> f32 {
    return params.weights[idx >> 2u][idx & 3u];
}

fn upsample_pair(i: u32, n: u32) -> vec2<i32> {
    let near = i / 2u;
    var far: u32;
    if ((i & 1u) == 0u) {
        far = select(0u, near - 1u, near > 0u);
    } else {
        far = min(near + 1u, n - 1u);
    }
    return vec2<i32>(i32(near), i32(far));
}

// Soft-knee bright pass (mode = 0) or sanitized full image (mode = 1, Orton).
@compute @workgroup_size(16, 16)
fn bright_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    let dst_dims = textureDimensions(dst_tex);
    if (any(id.xy >= dst_dims)) {
        return;
    }
    var rgb = clean_rgb(textureLoad(src_tex, vec2<i32>(id.xy), 0).rgb);
    if (params.mode == 0u) {
        let y = dot(rgb, vec3<f32>(0.2627, 0.6780, 0.0593));
        let k = 0.5 * params.threshold + 1e-6;
        let soft_t = clamp(y - params.threshold + k, 0.0, 2.0 * k);
        let soft = (soft_t * soft_t) / (4.0 * k);
        let w = max(soft, y - params.threshold) / max(y, 1e-6);
        rgb = rgb * w;
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(rgb, 1.0));
}

// 13-tap x2 downsample matching `cpu_ref::downsample13`.
@compute @workgroup_size(16, 16)
fn downsample13(@builtin(global_invocation_id) id: vec3<u32>) {
    let dst_dims = textureDimensions(dst_tex);
    if (any(id.xy >= dst_dims)) {
        return;
    }
    let src_dims = vec2<i32>(textureDimensions(src_tex));
    let bx = i32(id.x * 2u);
    let by = i32(id.y * 2u);
    var acc = 0.125 * (
        box2x2(src_dims, bx, by, 0, 0)
        + box2x2(src_dims, bx, by, -1, -1)
        + box2x2(src_dims, bx, by, 1, -1)
        + box2x2(src_dims, bx, by, -1, 1)
        + box2x2(src_dims, bx, by, 1, 1)
    );
    acc += 0.0625 * (
        box2x2(src_dims, bx, by, -2, 0)
        + box2x2(src_dims, bx, by, 2, 0)
        + box2x2(src_dims, bx, by, 0, -2)
        + box2x2(src_dims, bx, by, 0, 2)
    );
    acc += 0.03125 * (
        box2x2(src_dims, bx, by, -2, -2)
        + box2x2(src_dims, bx, by, 2, -2)
        + box2x2(src_dims, bx, by, -2, 2)
        + box2x2(src_dims, bx, by, 2, 2)
    );
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(acc, 1.0));
}

// Separable Gaussian horizontal pass at coarsest level (sigma <= 2 px).
@compute @workgroup_size(16, 16)
fn blur_h(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(dst_tex);
    if (any(id.xy >= dims)) {
        return;
    }
    let idims = vec2<i32>(dims);
    let r = params.blur_radius;
    var acc = vec3<f32>(0.0);
    for (var o = -r; o <= r; o++) {
        let w = kernel_weight(u32(o + r));
        acc += w * load_clamped(idims, i32(id.x) + o, i32(id.y));
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(acc, 1.0));
}

// Separable Gaussian vertical pass at coarsest level (sigma <= 2 px).
@compute @workgroup_size(16, 16)
fn blur_v(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(dst_tex);
    if (any(id.xy >= dims)) {
        return;
    }
    let idims = vec2<i32>(dims);
    let r = params.blur_radius;
    var acc = vec3<f32>(0.0);
    for (var o = -r; o <= r; o++) {
        let w = kernel_weight(u32(o + r));
        acc += w * load_clamped(idims, i32(id.x), i32(id.y) + o);
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(acc, 1.0));
}

// Bilinear x2 upsample aligned with `downsample13`, matching `cpu_ref::upsample2x`.
@compute @workgroup_size(16, 16)
fn upsample2x(@builtin(global_invocation_id) id: vec3<u32>) {
    let dst_dims = textureDimensions(dst_tex);
    if (any(id.xy >= dst_dims)) {
        return;
    }
    let src_dims = textureDimensions(src_tex);
    let xp = upsample_pair(id.x, src_dims.x);
    let yp = upsample_pair(id.y, src_dims.y);
    let r0 = 0.75 * textureLoad(src_tex, vec2<i32>(xp.x, yp.x), 0).rgb
           + 0.25 * textureLoad(src_tex, vec2<i32>(xp.y, yp.x), 0).rgb;
    let r1 = 0.75 * textureLoad(src_tex, vec2<i32>(xp.x, yp.y), 0).rgb
           + 0.25 * textureLoad(src_tex, vec2<i32>(xp.y, yp.y), 0).rgb;
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(0.75 * r0 + 0.25 * r1, 1.0));
}
