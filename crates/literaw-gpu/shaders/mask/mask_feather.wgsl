// SPEC-M01 T-M01-08 — chuỗi refine (contrast + joint bilateral) → feather Gauss tách lớp →
// resample (bicubic Catmull-Rom / trung bình khối) → invert → opacity (REQ-M01-11, REQ-M01-12).

const SIGMA_R: f32 = 0.04;

struct MaskFeatherParams {
    src_size: vec2<u32>,
    roi_origin: vec2<u32>,
    roi_size: vec2<u32>,
    contrast: f32,
    spatial_exp: f32,
    smooth_radius: u32,
    blur_radius: u32,
    from_level: u32,
    to_level: u32,
    invert: u32,
    opacity: f32,
    _pad: vec2<u32>,
}

@group(0) @binding(0) var<uniform> params: MaskFeatherParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> guide: array<f32>;
@group(0) @binding(3) var<storage, read> weights: array<f32>;
@group(0) @binding(4) var dst_tex: texture_storage_2d<r32float, write>;

fn apply_contrast(a: f32) -> f32 {
    return clamp(0.5 + (a - 0.5) * (1.0 + 3.0 * params.contrast), 0.0, 1.0);
}

fn guide_at(p: vec2<u32>) -> vec3<f32> {
    let i = (p.y * params.src_size.x + p.x) * 3u;
    return vec3<f32>(guide[i], guide[i + 1u], guide[i + 2u]);
}

@compute @workgroup_size(8, 8)
fn refine_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.src_size)) {
        return;
    }
    if (params.smooth_radius == 0u) {
        let a = apply_contrast(textureLoad(src_tex, vec2<i32>(id.xy), 0).r);
        textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(a, 0.0, 0.0, 1.0));
        return;
    }
    let p = vec2<i32>(id.xy);
    let r = vec2<i32>(i32(params.smooth_radius));
    let lo = max(p - r, vec2<i32>(0));
    let hi = min(p + r, vec2<i32>(params.src_size) - vec2<i32>(1));
    let g = guide_at(id.xy);
    let range_exp = -0.5 / (SIGMA_R * SIGMA_R);
    var sum = 0.0;
    var norm = 0.0;
    for (var v = lo.y; v <= hi.y; v++) {
        for (var u = lo.x; u <= hi.x; u++) {
            let dp = vec2<f32>(vec2<i32>(u, v) - p);
            let dc = guide_at(vec2<u32>(u32(u), u32(v))) - g;
            let k = exp(params.spatial_exp * dot(dp, dp) + range_exp * dot(dc, dc));
            sum += k * apply_contrast(textureLoad(src_tex, vec2<i32>(u, v), 0).r);
            norm += k;
        }
    }
    let out_a = clamp(sum / norm, 0.0, 1.0);
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(out_a, 0.0, 0.0, 1.0));
}

@compute @workgroup_size(8, 8)
fn blur_h(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.src_size)) {
        return;
    }
    let r = i32(params.blur_radius);
    if (r == 0) {
        let a = textureLoad(src_tex, vec2<i32>(id.xy), 0).r;
        textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(a, 0.0, 0.0, 1.0));
        return;
    }
    let last_x = i32(params.src_size.x) - 1;
    let cx = i32(id.x);
    let cy = i32(id.y);
    var sum = 0.0;
    for (var i = 0; i <= 2 * r; i++) {
        let sx = clamp(cx + i - r, 0, last_x);
        sum += weights[u32(i)] * textureLoad(src_tex, vec2<i32>(sx, cy), 0).r;
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(sum, 0.0, 0.0, 1.0));
}

@compute @workgroup_size(8, 8)
fn blur_v(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.src_size)) {
        return;
    }
    let r = i32(params.blur_radius);
    if (r == 0) {
        let a = clamp(textureLoad(src_tex, vec2<i32>(id.xy), 0).r, 0.0, 1.0);
        textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(a, 0.0, 0.0, 1.0));
        return;
    }
    let last_y = i32(params.src_size.y) - 1;
    let cx = i32(id.x);
    let cy = i32(id.y);
    var sum = 0.0;
    for (var i = 0; i <= 2 * r; i++) {
        let sy = clamp(cy + i - r, 0, last_y);
        sum += weights[u32(i)] * textureLoad(src_tex, vec2<i32>(cx, sy), 0).r;
    }
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(clamp(sum, 0.0, 1.0), 0.0, 0.0, 1.0));
}

fn catmull_weights(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

@compute @workgroup_size(8, 8)
fn resample_finalize(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= params.roi_size)) {
        return;
    }
    let dst_coord = params.roi_origin + id.xy;
    var a = 0.0;
    if (params.from_level == params.to_level) {
        let p = min(dst_coord, params.src_size - vec2<u32>(1u));
        a = textureLoad(src_tex, vec2<i32>(p), 0).r;
    } else if (params.from_level < params.to_level) {
        let n = 1u << (params.to_level - params.from_level);
        let last = params.src_size - vec2<u32>(1u);
        var sum = 0.0;
        for (var dy = 0u; dy < n; dy++) {
            for (var dx = 0u; dx < n; dx++) {
                let sp = min(dst_coord * n + vec2<u32>(dx, dy), last);
                sum += textureLoad(src_tex, vec2<i32>(sp), 0).r;
            }
        }
        a = sum / f32(n * n);
    } else {
        let scale = 1.0 / f32(1u << (params.from_level - params.to_level));
        let u = (vec2<f32>(dst_coord) + vec2<f32>(0.5)) * scale - vec2<f32>(0.5);
        let base = vec2<i32>(floor(u)) - vec2<i32>(1);
        let t = u - floor(u);
        let wx = catmull_weights(t.x);
        let wy = catmull_weights(t.y);
        let last = vec2<i32>(params.src_size) - vec2<i32>(1);
        var sum = 0.0;
        for (var j = 0; j < 4; j++) {
            let sy = clamp(base.y + j, 0, last.y);
            var row = 0.0;
            for (var i = 0; i < 4; i++) {
                let sx = clamp(base.x + i, 0, last.x);
                row += wx[i] * textureLoad(src_tex, vec2<i32>(sx, sy), 0).r;
            }
            sum += wy[j] * row;
        }
        a = clamp(sum, 0.0, 1.0);
    }
    if (params.invert != 0u) {
        a = 1.0 - a;
    }
    a = a * params.opacity;
    textureStore(dst_tex, vec2<i32>(id.xy), vec4<f32>(a, 0.0, 0.0, 1.0));
}
