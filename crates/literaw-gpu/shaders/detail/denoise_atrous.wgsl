// SPEC-P09 T-P09-07 — N04N à trous B3 trên GPU (plan §2.9). Ghép sau uniforms.wgsl (DenoiseParams).
// Mỗi thang j: h_pass (ngang) + v_pass (thang 5–6: h_far, v_far; dọc, ghi c_j và w_j = c_{j−1} − c_j); cuối cùng rec_pass
// (σ từ c₂, co w_j, cộng phần bị co vào đầu vào). Tham chiếu CPU: literaw-core nodes/denoise.
// Clean-room: Starck, Murtagh & Bijaoui 1998; Starck & Murtagh 2002.

struct Size {
    width: u32,
    height: u32,
    _pad0: u32,
    _pad1: u32,
};

// w_j lưu f16 (pack2x16float, 2 u32/px) hoặc f32 (3 u32/px) — cờ host.
override DETAIL_F16: bool = true;

@group(0) @binding(0) var<uniform> p: DenoiseParams;
// h/v: c_{j−1} (thang 1: RGB camera, đổi sang đối lập khi đọc); rec: RGB camera.
@group(0) @binding(1) var<storage, read> cin: array<vec4<f32>>;
// v: kết quả h_pass; rec: c₂.
@group(0) @binding(2) var<storage, read> aux: array<vec4<f32>>;
// h: tạm; v: c_j; rec: ảnh ra.
@group(0) @binding(3) var<storage, read_write> cout: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> details: array<u32>;
@group(0) @binding(5) var<uniform> size: Size;

// Khớp DenoiseConsts::B3 / ETA (literaw-core); lệch ⇒ test parity đỏ.
const B3 = array<f32, 5>(0.0625, 0.25, 0.375, 0.25, 0.0625);
const ETA = array<f32, 6>(0.889, 0.200, 0.086, 0.041, 0.0204, 0.0102);
const INV_SQRT2: f32 = 0.70710677;
const INV_SQRT3: f32 = 0.57735026;
const INV_SQRT6: f32 = 0.4082483;

const WG: u32 = 16u;
// Vệt halo tối đa: dilation 8 (thang 4) ⇒ 16 + 4·8 = 48; thang 5–6 dùng h_far/v_far.
const SPAN_MAX: u32 = 48u;
var<workgroup> tile: array<vec4<f32>, 768>; // 16 × SPAN_MAX

fn finite3(v: vec3<f32>) -> vec3<f32> {
    // NaN ≠ NaN; |±Inf| > f32 max.
    return select(vec3<f32>(0.0), v, v == v & abs(v) <= vec3<f32>(3.4028235e38));
}

fn gains() -> vec3<f32> {
    let d = p.wb.xyz;
    return select(vec3<f32>(1.0), d, d > vec3<f32>(0.0) & abs(d) <= vec3<f32>(3.4028235e38));
}

fn to_opp(x: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    let u = finite3(x * d);
    return vec3<f32>(
        (u.x + u.y + u.z) * INV_SQRT3,
        (u.x - u.z) * INV_SQRT2,
        (u.x - 2.0 * u.y + u.z) * INV_SQRT6,
    );
}

fn from_opp(o: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    let base = o.x * INV_SQRT3;
    let u = vec3<f32>(
        base + o.y * INV_SQRT2 + o.z * INV_SQRT6,
        base - 2.0 * o.z * INV_SQRT6,
        base - o.y * INV_SQRT2 + o.z * INV_SQRT6,
    );
    return u / d;
}

/// Phản xạ không lặp mép (… 2 1 0 1 2 …), đúng cả khi độ lệch lớn hơn ảnh.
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

/// c_{j−1} tại chỉ số tuyến tính `i`.
fn load_c(i: u32) -> vec3<f32> {
    let v = cin[i].xyz;
    if p.scale == 1u {
        return to_opp(v, gains());
    }
    return v;
}

/// Hệ số ngưỡng (Y, C₁, C₂) của thang `j` (0-based); Y chỉ có 4 thang.
fn scale_gain(j: u32) -> vec3<f32> {
    if j < 4u {
        return vec3<f32>(p.k_y * p.g_luma[j], vec2<f32>(p.k_c * p.h_chroma[j]));
    }
    return vec3<f32>(0.0, vec2<f32>(p.k_c * p.h_chroma_coarse[j - 4u]));
}

fn detail_base(j: u32) -> u32 {
    return j * size.width * size.height;
}

fn store_detail(j: u32, i: u32, w: vec3<f32>) {
    let k = detail_base(j) + i;
    if DETAIL_F16 {
        details[2u * k] = pack2x16float(w.xy);
        details[2u * k + 1u] = pack2x16float(vec2<f32>(w.z, 0.0));
    } else {
        details[3u * k] = bitcast<u32>(w.x);
        details[3u * k + 1u] = bitcast<u32>(w.y);
        details[3u * k + 2u] = bitcast<u32>(w.z);
    }
}

fn load_detail(j: u32, i: u32) -> vec3<f32> {
    let k = detail_base(j) + i;
    if DETAIL_F16 {
        return vec3<f32>(unpack2x16float(details[2u * k]), unpack2x16float(details[2u * k + 1u]).x);
    }
    return bitcast<vec3<f32>>(vec3<u32>(details[3u * k], details[3u * k + 1u], details[3u * k + 2u]));
}

@compute @workgroup_size(16, 16)
fn h_pass(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = size.width;
    let h = size.height;
    let d = p.dilation;
    let span = WG + 4u * d;
    let x0 = i32(wg.x * WG) - i32(2u * d);
    let y = min(wg.y * WG + l.y, h - 1u);
    for (var r = 0u; r < SPAN_MAX / WG; r++) {
        let k = l.x + r * WG;
        if k < span {
            let gx = u32(mirror(x0 + i32(k), i32(w)));
            tile[l.y * SPAN_MAX + k] = vec4<f32>(load_c(y * w + gx), 0.0);
        }
    }
    workgroupBarrier();
    let gx = wg.x * WG + l.x;
    let gy = wg.y * WG + l.y;
    if gx < w && gy < h {
        // ô tâm = l.x + 2d; tap t lệch (t − 2)·d
        var s = vec3<f32>(0.0);
        for (var t = 0u; t < 5u; t++) {
            s += B3[t] * tile[l.y * SPAN_MAX + l.x + t * d].xyz;
        }
        cout[gy * w + gx] = vec4<f32>(s, 0.0);
    }
}

@compute @workgroup_size(16, 16)
fn v_pass(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = size.width;
    let h = size.height;
    let d = p.dilation;
    let span = WG + 4u * d;
    let y0 = i32(wg.y * WG) - i32(2u * d);
    let x = min(wg.x * WG + l.x, w - 1u);
    for (var r = 0u; r < SPAN_MAX / WG; r++) {
        let k = l.y + r * WG;
        if k < span {
            let gy = u32(mirror(y0 + i32(k), i32(h)));
            tile[k * WG + l.x] = aux[gy * w + x];
        }
    }
    workgroupBarrier();
    let gx = wg.x * WG + l.x;
    let gy = wg.y * WG + l.y;
    if gx < w && gy < h {
        var c = vec3<f32>(0.0);
        for (var t = 0u; t < 5u; t++) {
            c += B3[t] * tile[(l.y + t * d) * WG + l.x].xyz;
        }
        let i = gy * w + gx;
        cout[i] = vec4<f32>(c, 0.0);
        store_detail(p.scale - 1u, i, load_c(i) - c);
    }
}

// Thang 5–6 (dilation 16, 32): shared memory cần 16 × 144 vec4 = 36 KiB, vượt 16 KiB mặc định của
// WebGPU ⇒ đọc thẳng storage buffer.
fn far(i: u32, t: u32, n: u32) -> u32 {
    return u32(mirror(i32(i) + (i32(t) - 2) * i32(p.dilation), i32(n)));
}

@compute @workgroup_size(16, 16)
fn h_far(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = size.width;
    if g.x >= w || g.y >= size.height {
        return;
    }
    var s = vec3<f32>(0.0);
    for (var t = 0u; t < 5u; t++) {
        s += B3[t] * cin[g.y * w + far(g.x, t, w)].xyz;
    }
    cout[g.y * w + g.x] = vec4<f32>(s, 0.0);
}

@compute @workgroup_size(16, 16)
fn v_far(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = size.width;
    if g.x >= w || g.y >= size.height {
        return;
    }
    var c = vec3<f32>(0.0);
    for (var t = 0u; t < 5u; t++) {
        c += B3[t] * aux[far(g.y, t, size.height) * w + g.x].xyz;
    }
    let i = g.y * w + g.x;
    cout[i] = vec4<f32>(c, 0.0);
    store_detail(p.scale - 1u, i, cin[i].xyz - c);
}

/// `p.scale` = số thang được co (J_L); `aux` = c₂.
@compute @workgroup_size(16, 16)
fn rec_pass(@builtin(global_invocation_id) g: vec3<u32>) {
    let w = size.width;
    if g.x >= w || g.y >= size.height {
        return;
    }
    let i = g.y * w + g.x;
    let d = gains();
    let mu = from_opp(aux[i].xyz, d);
    let v = d * d * max(p.a.xyz * max(mu, vec3<f32>(0.0)) + p.b.xyz, vec3<f32>(0.0));
    let sigma = sqrt(vec3<f32>(
        (v.x + v.y + v.z) / 3.0,
        (v.x + v.z) * 0.5,
        (v.x + 4.0 * v.y + v.z) / 6.0,
    )) * p.level_noise;
    let keep = vec3<f32>(p.retain, 0.0, 0.0);
    var delta = vec3<f32>(0.0);
    for (var j = 0u; j < p.scale; j++) {
        let wj = load_detail(j, i);
        let t = scale_gain(j) * ETA[j] * sigma;
        // shrink(w) − w = −(1 − r)·clamp(w, −T, T)
        delta -= (1.0 - keep) * clamp(wj, -t, t);
    }
    let src = cin[i];
    cout[i] = vec4<f32>(finite3(src.xyz) + from_opp(delta, d), src.w);
}
