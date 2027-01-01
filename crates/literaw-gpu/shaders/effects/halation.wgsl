// SPEC-L03 T-L03-07 — N16 halation L3 threshold & truncated 3σ separable Gaussian
// (contracts/effects-math.md §5). Reference CPU: `prepare_light` + `texture::gaussian`.

struct HalationParams {
    threshold: f32,
    radius: i32,
    _pad: vec2<u32>,
}

@group(0) @binding(0) var<uniform> params: HalationParams;
@group(0) @binding(1) var<storage, read> kernel: array<f32>;
@group(0) @binding(2) var src_tex: texture_2d<f32>;
@group(0) @binding(3) var dst_tex: texture_storage_2d<r32float, write>;

fn clean_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let exponent = vec3<u32>(0x7f800000u);
    let bad = (bitcast<vec3<u32>>(rgb) & exponent) == exponent;
    return select(rgb, vec3<f32>(0.0), bad);
}

@compute @workgroup_size(16, 16)
fn halation_excess(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(dst_tex);
    if (any(id.xy >= dims)) {
        return;
    }
    let rgb = clean_rgb(textureLoad(src_tex, vec2<i32>(id.xy), 0).rgb);
    let y = dot(rgb, vec3<f32>(0.2627, 0.6780, 0.0593));
    let excess = max(0.0, y - params.threshold);
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(excess, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(16, 16)
fn halation_blur_h(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(dst_tex);
    if (any(id.xy >= dims)) {
        return;
    }
    let max_x = i32(dims.x) - 1;
    let r = params.radius;
    var acc = 0.0;
    for (var o = -r; o <= r; o++) {
        let sx = clamp(i32(id.x) + o, 0, max_x);
        acc += kernel[u32(o + r)] * textureLoad(src_tex, vec2<i32>(sx, i32(id.y)), 0).r;
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(acc, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(16, 16)
fn halation_blur_v(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(dst_tex);
    if (any(id.xy >= dims)) {
        return;
    }
    let max_y = i32(dims.y) - 1;
    let r = params.radius;
    var acc = 0.0;
    for (var o = -r; o <= r; o++) {
        let sy = clamp(i32(id.y) + o, 0, max_y);
        acc += kernel[u32(o + r)] * textureLoad(src_tex, vec2<i32>(i32(id.x), sy), 0).r;
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(acc, 0.0, 0.0, 0.0));
}
