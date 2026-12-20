// SPEC-P09 T-P09-09 — N10D làm nét trên GPU (plan §2.7, §2.9). Ghép sau uniforms.wgsl
// (SharpenParams) và color/common.wgsl (DrtParams, drt_t, drt_t_inv).
// h_pass + v_pass: Gauss σ (cho USM) và σ = 1 (cho mask) của P = Ψ(x); apply_pass: Sobel, mask,
// gain. mask_pass: xuất m để xem (giữ Alt). Tham chiếu CPU: literaw-core nodes/sharpen.rs.

struct Size {
    width: u32,
    height: u32,
    _pad0: u32,
    _pad1: u32,
};

@group(0) @binding(0) var<uniform> p: SharpenParams;
@group(0) @binding(1) var<storage, read> src: array<vec4<f32>>;
// v: kết quả h_pass; apply/mask: kết quả v_pass = (G_σ P, G₁ P, P, 0).
@group(0) @binding(2) var<storage, read> aux: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> cout: array<vec4<f32>>;
@group(0) @binding(4) var<uniform> size: Size;
@group(0) @binding(5) var<uniform> drt: DrtParams;

const WG: u32 = 16u;
const SPAN_MAX: u32 = 48u; // 16 + 2·16 (bán kính tối đa host cho phép)
const G1_RADIUS: u32 = 3u;
var<workgroup> tile: array<vec4<f32>, 768>; // 16 × SPAN_MAX

fn finite3(v: vec3<f32>) -> vec3<f32> {
    return select(vec3<f32>(0.0), v, v == v & abs(v) <= vec3<f32>(3.4028235e38));
}

/// Ψ: Y Rec.2020 → T DRT v1 → OETF sRGB.
fn psi(x: vec3<f32>) -> f32 {
    let y = dot(x, vec3<f32>(0.2627, 0.6780, 0.0593));
    let t = drt_t(vec3<f32>(y), drt.curve).x;
    if t <= 0.0031308 {
        return 12.92 * max(t, 0.0);
    }
    return 1.055 * pow(t, 1.0 / 2.4) - 0.055;
}

fn psi_inv(v: f32) -> f32 {
    let e = max(v, 0.0);
    var t = e / 12.92;
    if e > 0.04045 {
        t = pow((e + 0.055) / 1.055, 2.4);
    }
    return drt_t_inv(vec3<f32>(t), drt.curve, drt.misc.y).x;
}

/// Phản xạ không lặp mép, đúng cả khi độ lệch lớn hơn ảnh.
fn mirror(i: i32, n: i32) -> i32 {
    if n <= 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    var k = i % period;
    if k < 0 {
        k += period;
    }
    return min(k, period - k);
}

fn halo() -> u32 {
    return max(p.radius_px, G1_RADIUS);
}

/// Trọng số (σ, σ = 1) chưa chuẩn hóa tại độ lệch `o`; ngoài bán kính ⌈3σ⌉ ⇒ 0.
fn weights(o: i32) -> vec2<f32> {
    var k = vec2<f32>(0.0);
    let t = f32(o) / p.sigma;
    if u32(abs(o)) <= p.radius_px {
        k.x = exp(-0.5 * t * t);
    }
    if u32(abs(o)) <= G1_RADIUS {
        k.y = exp(-0.5 * f32(o * o));
    }
    return k;
}

@compute @workgroup_size(16, 16)
fn h_pass(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = size.width;
    let h = size.height;
    let r = halo();
    let span = WG + 2u * r;
    let x0 = i32(wg.x * WG) - i32(r);
    let y = min(wg.y * WG + l.y, h - 1u);
    for (var i = 0u; i < SPAN_MAX / WG; i++) {
        let k = l.x + i * WG;
        if k < span {
            let gx = u32(mirror(x0 + i32(k), i32(w)));
            tile[l.y * SPAN_MAX + k] = vec4<f32>(psi(finite3(src[y * w + gx].xyz)));
        }
    }
    workgroupBarrier();
    let gx = wg.x * WG + l.x;
    let gy = wg.y * WG + l.y;
    if gx < w && gy < h {
        let c = l.y * SPAN_MAX + l.x + r;
        var s = vec2<f32>(0.0);
        var n = vec2<f32>(0.0);
        for (var o = -i32(r); o <= i32(r); o++) {
            let k = weights(o);
            s += k * tile[u32(i32(c) + o)].x;
            n += k;
        }
        cout[gy * w + gx] = vec4<f32>(s / n, tile[c].x, 0.0);
    }
}

@compute @workgroup_size(16, 16)
fn v_pass(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = size.width;
    let h = size.height;
    let r = halo();
    let span = WG + 2u * r;
    let y0 = i32(wg.y * WG) - i32(r);
    let x = min(wg.x * WG + l.x, w - 1u);
    for (var i = 0u; i < SPAN_MAX / WG; i++) {
        let k = l.y + i * WG;
        if k < span {
            let gy = u32(mirror(y0 + i32(k), i32(h)));
            tile[k * WG + l.x] = aux[gy * w + x];
        }
    }
    workgroupBarrier();
    let gx = wg.x * WG + l.x;
    let gy = wg.y * WG + l.y;
    if gx < w && gy < h {
        let c = (l.y + r) * WG + l.x;
        var s = vec2<f32>(0.0);
        var n = vec2<f32>(0.0);
        for (var o = -i32(r); o <= i32(r); o++) {
            let k = weights(o);
            s += k * tile[u32(i32(c) + o * i32(WG))].xy;
            n += k;
        }
        cout[gy * w + gx] = vec4<f32>(s / n, tile[c].z, 0.0);
    }
}

/// G₁ P lân cận (mirror).
fn g1(x: i32, y: i32) -> f32 {
    let w = i32(size.width);
    return aux[u32(mirror(y, i32(size.height)) * w + mirror(x, w))].y;
}

/// `m = 1 − μ·(1 − ss(0,5t, 1,5t, |∇(G₁*P)|))`, Sobel chia 8 (REQ-P09-08).
fn mask_at(x: i32, y: i32) -> f32 {
    if p.mask_mu <= 0.0 {
        return 1.0;
    }
    let a = g1(x - 1, y - 1);
    let b = g1(x + 1, y - 1);
    let c = g1(x - 1, y + 1);
    let d = g1(x + 1, y + 1);
    let gx = b - a + 2.0 * (g1(x + 1, y) - g1(x - 1, y)) + d - c;
    let gy = c - a + 2.0 * (g1(x, y + 1) - g1(x, y - 1)) + d - b;
    let e = length(vec2<f32>(gx, gy)) / 8.0;
    return 1.0 - p.mask_mu * (1.0 - smoothstep(0.5 * p.mask_t, 1.5 * p.mask_t, e));
}

@compute @workgroup_size(16, 16)
fn apply_pass(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x >= size.width || g.y >= size.height {
        return;
    }
    let i = g.y * size.width + g.x;
    var x = finite3(src[i].xyz);
    let v = aux[i];
    let base = psi_inv(v.z);
    if base > 1e-6 {
        let d = v.z - v.x;
        let q = d / p.tau;
        let soft = d / sqrt(1.0 + q * q);
        let m = mask_at(i32(g.x), i32(g.y));
        let gain = psi_inv(v.z + p.k * m * soft) / base;
        x *= clamp(gain, 0.25, 4.0);
    }
    cout[i] = vec4<f32>(x, 0.0);
}

@compute @workgroup_size(16, 16)
fn mask_pass(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x >= size.width || g.y >= size.height {
        return;
    }
    let m = mask_at(i32(g.x), i32(g.y));
    cout[g.y * size.width + g.x] = vec4<f32>(m, m, m, 0.0);
}
