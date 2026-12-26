// SPEC-M01 T-M01-08 — thành phần analytic (linear, radial, luminance, color, raster-tex)
// và phép kết hợp xác suất (REQ-M01-04..07, REQ-M01-10). Ghép sau `color/oklab.wgsl`.

struct MaskGpuParams {
    kind: u32,                     // 0 linear, 1 radial, 2 luminance, 3 color, 4 raster-tex
    op: u32,                       // 0 add, 1 subtract, 2 intersect
    invert: u32,
    opacity: f32,
    p: array<vec4<f32>, 2>,        // 8 float theo kind
    samples: array<vec4<f32>, 5>,  // Oklab (w = 0)
}

struct AnalyticView {
    size: vec2<u32>,
    o_scale: vec2<f32>,
    is_base: u32,
    raster_is_u16: u32,
    _pad: vec2<u32>,
}

@group(0) @binding(0) var<uniform> params: MaskGpuParams;
@group(0) @binding(1) var<uniform> view: AnalyticView;
@group(0) @binding(2) var<storage, read> uv_o: array<vec2<f32>>;
@group(0) @binding(3) var n14_input: texture_2d<f32>;
@group(0) @binding(4) var prev_alpha: texture_2d<f32>;
@group(0) @binding(5) var raster_f32: texture_2d<f32>;
@group(0) @binding(6) var raster_u16: texture_2d<u32>;
@group(0) @binding(7) var dst_alpha: texture_storage_2d<r32float, write>;

fn falloff(t: f32) -> f32 {
    return 1.0 - smoothstep(0.0, 1.0, t);
}

fn eval_shape(coord: vec2<u32>) -> f32 {
    let idx = coord.y * view.size.x + coord.x;
    if (params.kind == 0u) {
        // Linear: p[0].xy = p0, p[0].zw = p1, p[1].xy = d_l / |d_l|^2, p[1].z = valid
        if (params.p[1].z == 0.0) {
            return 0.0;
        }
        let u = uv_o[idx];
        let v = (u - params.p[0].xy) * view.o_scale;
        return falloff(dot(v, params.p[1].xy));
    }
    if (params.kind == 1u) {
        // Radial: p[0] = (cx, cy, rx, ry), p[1] = (cos, sin, f, 0)
        let u = uv_o[idx];
        let v = (u - params.p[0].xy) * view.o_scale;
        let rx = params.p[0].z;
        let ry = params.p[0].w;
        let co = params.p[1].x;
        let si = params.p[1].y;
        let f = params.p[1].z;
        let ex = (co * v.x + si * v.y) / rx;
        let ey = (co * v.y - si * v.x) / ry;
        let d = length(vec2<f32>(ex, ey));
        return falloff((d - 1.0) / f + 1.0);
    }
    if (params.kind == 2u) {
        // Luminance: p[0] = (lo, hi, s, 0)
        let rgb = textureLoad(n14_input, vec2<i32>(coord), 0).rgb;
        let l = clamp(oklab_from_rec2020(rgb).x, 0.0, 1.0);
        let lo = params.p[0].x;
        let hi = params.p[0].y;
        let s = params.p[0].z;
        return falloff((lo - l) / s) * falloff((l - hi) / s);
    }
    if (params.kind == 3u) {
        // Color: p[0] = (r, s, n, 0), samples[0..n] = Oklab
        let rgb = textureLoad(n14_input, vec2<i32>(coord), 0).rgb;
        let lab = oklab_from_rec2020(rgb);
        let r = params.p[0].x;
        let s = params.p[0].y;
        let n = min(u32(params.p[0].z), 5u);
        if (n == 0u) {
            return 0.0;
        }
        var d2 = 1e30;
        for (var i = 0u; i < n; i++) {
            let sp = params.samples[i].xyz;
            let dl = 0.25 * (lab.x - sp.x);
            let da = lab.y - sp.y;
            let db = lab.z - sp.z;
            d2 = min(d2, da * da + db * db + dl * dl);
        }
        return falloff((sqrt(d2) - r) / s);
    }
    // kind == 4u: raster-tex (R16Uint brush hoặc R8Unorm/R16Unorm/R32Float)
    if (view.raster_is_u16 != 0u) {
        return f32(textureLoad(raster_u16, vec2<i32>(coord), 0).r) / 65535.0;
    }
    return textureLoad(raster_f32, vec2<i32>(coord), 0).r;
}

fn combine_op(op: u32, a: f32, b: f32) -> f32 {
    var r = a * b;
    if (op == 0u) {
        r = a + b - a * b;
    } else if (op == 1u) {
        r = a * (1.0 - b);
    }
    return clamp(r, 0.0, 1.0);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= view.size)) {
        return;
    }
    var b = clamp(eval_shape(id.xy), 0.0, 1.0);
    if (params.invert != 0u) {
        b = 1.0 - b;
    }
    b = clamp(b * params.opacity, 0.0, 1.0);
    var out_a = b;
    if (view.is_base == 0u) {
        let a = textureLoad(prev_alpha, vec2<i32>(id.xy), 0).r;
        out_a = combine_op(params.op, a, b);
    }
    textureStore(dst_alpha, vec2<i32>(id.xy), vec4<f32>(out_a, 0.0, 0.0, 1.0));
}
