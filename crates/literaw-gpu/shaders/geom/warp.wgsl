// SPEC-P10 T-P10-12 — N17 warp tổng hợp V → P → O → C → S, một lần lấy mẫu (REQ-P10-17, plan §2.11).
// Khớp CPU `literaw_core::nodes::geometry::warp_cpu`. Nối sau uniforms.wgsl (struct WarpParams).
// Mọi tọa độ tính theo khung toàn ảnh; gốc tile chỉ dùng khi đọc/ghi texel ⇒ tile ≡ toàn khung.

struct WarpTile {
    out_origin: vec2<u32>, // px V của texel (0, 0) trong `dst`
    src_origin: vec2<u32>, // px S của texel (0, 0) trong `src`
};

@group(0) @binding(0) var<uniform> w: WarpParams;
@group(0) @binding(1) var<uniform> tile: WarpTile;
@group(0) @binding(2) var src: texture_2d<f32>;
@group(0) @binding(3) var dst: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var<storage, read_write> out_of_bounds: atomic<u32>;

const W_MIN: f32 = 1e-3;
const LANCZOS_A: f32 = 3.0;
const MAX_TAPS: u32 = 25u; // ⌊2·12⌋ + 1
// CPU dùng 1e-6 (f64); f32 ở tọa độ ~10⁴ px chỉ chính xác ~1e-3 px.
const EDGE_EPS: f32 = 1e-2;

// REQ-P10-04: r_u → r_d với cường độ s.
fn distort_radius(ru: f32) -> f32 {
    var rd = ru;
    let c = w.dist_coef;
    if (w.dist_model == 1u) {
        rd = ru * (((c.x * ru + c.y) * ru + c.z) * ru + 1.0 - c.x - c.y - c.z);
    } else if (w.dist_model == 2u) {
        rd = ru * (1.0 - c.x + c.x * ru * ru);
    } else if (w.dist_model == 3u) {
        rd = ru * (1.0 + ru * ru * (c.x + c.y * ru * ru));
    }
    return ru + w.dist_s * (rd - ru);
}

// REQ-P10-05: hệ số bán kính TCA (coef = tca_r | tca_b), theo bán kính kênh G.
fn tca_scale(coef: vec4<f32>, r: f32) -> f32 {
    if (w.tca_model == 1u) { return coef.x; }
    if (w.tca_model == 2u) { return (coef.x * r + coef.y) * r + coef.z; }
    return 1.0;
}

// V (px liên tục) → C quanh tâm; .z = w đồng nhất để kiểm chân trời.
fn view_to_c(v: vec2<f32>) -> vec3<f32> {
    // Trừ tâm trước khi nhân: v − out/2 chính xác trong f32 nên tỉ lệ 1:1 không lệch.
    let d = (v - 0.5 * w.out_size) * (2.0 * w.crop_half / w.out_size);
    let q = (w.crop_center - w.o_center)
        + vec2<f32>(w.cos_t * d.x - w.sin_t * d.y, w.sin_t * d.x + w.cos_t * d.y);
    let hq = w.h_inv * vec3<f32>(q, 1.0);
    let o = hq.xy / hq.z;
    let c = vec2<f32>(dot(w.orient_inv.xy, o), dot(w.orient_inv.zw, o));
    return vec3<f32>(c, hq.z);
}

// Điểm S của R, G, B (px).
struct Points { r: vec2<f32>, g: vec2<f32>, b: vec2<f32> };

fn c_to_s(c: vec2<f32>) -> Points {
    let ru = length(c) / w.r_norm;
    if (ru == 0.0) { return Points(w.c_center, w.c_center, w.c_center); }
    let rg = distort_radius(ru * w.s_auto);
    let g = c * (rg / ru);
    return Points(
        w.c_center + g * tca_scale(w.tca_r, rg),
        w.c_center + g,
        w.c_center + g * tca_scale(w.tca_b, rg),
    );
}

// Hệ số nới kernel = σ_max của Jacobian V → S kênh G (sai phân ±½ px), kẹp [1, support/3].
fn lanczos_stretch(v: vec2<f32>) -> f32 {
    let xp = view_to_c(v + vec2<f32>(0.5, 0.0));
    let xm = view_to_c(v - vec2<f32>(0.5, 0.0));
    let yp = view_to_c(v + vec2<f32>(0.0, 0.5));
    let ym = view_to_c(v - vec2<f32>(0.0, 0.5));
    if (min(min(xp.z, xm.z), min(yp.z, ym.z)) <= W_MIN) { return 1.0; }
    let a = c_to_s(xp.xy).g - c_to_s(xm.xy).g;
    let b = c_to_s(yp.xy).g - c_to_s(ym.xy).g;
    let t = dot(a, a) + dot(b, b);
    let d = a.x * b.y - a.y * b.x;
    let q = sqrt(max(t * t - 4.0 * d * d, 0.0));
    return clamp(sqrt(0.5 * (t + q)), 1.0, w.support / LANCZOS_A);
}

fn src_size() -> vec2<f32> {
    return vec2<f32>(f32(w.src_w_h & 0xffffu), f32(w.src_w_h >> 16u));
}

// Pixel S kẹp biên (REQ-P10-14).
fn texel(i: vec2<i32>) -> vec4<f32> {
    let hi = vec2<i32>(src_size()) - 1;
    return textureLoad(src, clamp(i, vec2<i32>(0), hi) - vec2<i32>(tile.src_origin), 0);
}

fn bilinear(p: vec2<f32>) -> vec4<f32> {
    let q = p - 0.5;
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let t00 = texel(i);
    let t10 = texel(i + vec2<i32>(1, 0));
    let t01 = texel(i + vec2<i32>(0, 1));
    let t11 = texel(i + vec2<i32>(1, 1));
    let top = t00 + (t10 - t00) * f.x;
    let bottom = t01 + (t11 - t01) * f.x;
    return top + (bottom - top) * f.y;
}

fn kernel(x: f32) -> f32 {
    let ax = abs(x);
    if (ax < 1e-6) { return 1.0; }
    if (ax >= LANCZOS_A) { return 0.0; }
    let px = 3.14159265 * x;
    return LANCZOS_A * sin(px) * sin(px / LANCZOS_A) / (px * px);
}

struct Taps { first: i32, n: u32, weights: array<f32, MAX_TAPS> };

fn taps(s: f32, stretch: f32) -> Taps {
    let center = s - 0.5;
    let radius = LANCZOS_A * stretch;
    let first = ceil(center - radius);
    var t: Taps;
    t.first = i32(first);
    t.n = min(u32(floor(center + radius) - first) + 1u, MAX_TAPS);
    var sum = 0.0;
    for (var k = 0u; k < t.n; k++) {
        t.weights[k] = kernel((first + f32(k) - center) / stretch);
        sum += t.weights[k];
    }
    for (var k = 0u; k < t.n; k++) { t.weights[k] /= sum; }
    return t;
}

// Giá trị âm được giữ (Hiến chương 4.1).
fn lanczos3(p: vec2<f32>, stretch: f32) -> vec4<f32> {
    var tx = taps(p.x, stretch);
    var ty = taps(p.y, stretch);
    var acc = vec4<f32>(0.0);
    for (var b = 0u; b < ty.n; b++) {
        var row = vec4<f32>(0.0);
        for (var a = 0u; a < tx.n; a++) {
            row += tx.weights[a] * texel(vec2<i32>(tx.first + i32(a), ty.first + i32(b)));
        }
        acc += ty.weights[b] * row;
    }
    return acc;
}

fn sample(p: vec2<f32>, stretch: f32) -> vec4<f32> {
    // Ngoài dải này mọi tap đã trùng pixel rìa; kẹp để chỉ số i32 không tràn.
    let pad = vec2<f32>(w.support + 1.0);
    let q = clamp(p, -pad, src_size() + pad);
    if (w.filter_mode == 1u) { return lanczos3(q, stretch); }
    return bilinear(q);
}

fn outside(p: vec2<f32>) -> bool {
    return any(p < vec2<f32>(-EDGE_EPS)) || any(p > src_size() + EDGE_EPS);
}

@compute @workgroup_size(16, 16)
fn warp(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(dst))) { return; }
    let v = vec2<f32>(tile.out_origin + id.xy) + 0.5;
    let c = view_to_c(v);
    // Vượt chân trời ⇒ tâm ảnh nguồn + cờ, như CPU.
    var p = Points(w.c_center, w.c_center, w.c_center);
    let valid = c.z > W_MIN;
    if (valid) { p = c_to_s(c.xy); }
    if (!valid || outside(p.r) || outside(p.g) || outside(p.b)) {
        atomicStore(&out_of_bounds, 1u);
    }
    var stretch = 1.0;
    if (w.filter_mode == 1u) { stretch = lanczos_stretch(v); }
    var px = sample(p.g, stretch);
    if (w.tca_model != 0u) {
        px.r = sample(p.r, stretch).r;
        px.b = sample(p.b, stretch).b;
    }
    textureStore(dst, id.xy, px);
}
