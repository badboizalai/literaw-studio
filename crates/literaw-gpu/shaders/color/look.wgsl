// Contract SPEC-P08 — N13 Look/LUT (đoạn gộp vào Mega-Pass). Khớp LookParamsGpu (64 B).
// Tham chiếu CPU: `LookResolved::apply` (literaw-core). Ghép sau color/{common,transfer,lut3d,skin}.wgsl.
// Chuỗi film_sim → lut (plan §2.8): cả hai LUT nằm trong một bind group và `look_apply` chạy MỘT lần;
// Amount và skin áp trên kết quả cả chuỗi so với đầu vào N13 (REQ-P08-11).

struct LookParams {
    domain_min: vec4<f32>,   // 0
    domain_max: vec4<f32>,   // 16
    amount: f32,             // 32  a ∈ [0,2]
    skin_k: f32,             // 36  P/100
    size3d: u32,             // 40
    size1d: u32,             // 44
    input_space: u32,        // 48  0 srgb, 1 rec709_g24, 2 log
    has_mask: u32,           // 52
    enabled: u32,            // 56
    skin_scope: u32,         // 60  0 lut, 1 color_stack (REQ-P08-30)
};

// LUT đầu chuỗi; amount, skin_k, has_mask, skin_scope của cả chuỗi đọc ở đây.
@group(3) @binding(0) var<uniform> look: LookParams;
@group(3) @binding(1) var lut3d: texture_3d<f32>;           // rgba32float, không sampler (textureLoad)
@group(3) @binding(2) var<storage, read> lut1d: array<f32>; // miền min RGB, max RGB, rồi 3*size1d xen kẽ RGB
@group(3) @binding(3) var skin_mask: texture_2d<f32>;       // M04, r = mask; has_mask=0 ⇒ bỏ qua
// LUT thứ hai; enabled = 0 khi chuỗi chỉ có một LUT.
@group(3) @binding(4) var<uniform> look2: LookParams;
@group(3) @binding(5) var lut3d_2: texture_3d<f32>;
@group(3) @binding(6) var<storage, read> lut1d_2: array<f32>;

const LOOK_LOG = 2u;
const LOOK_MID = 0.1845;
const LOOK_FLOOR = 9.5367431640625e-7; // 2⁻²⁰

// Rec.2020 ↔ Rec.709 tuyến tính (D65), cột-major.
const LOOK_TO_709 = mat3x3<f32>(
    vec3<f32>(1.6604910021, -0.1245504745, -0.0181507634),
    vec3<f32>(-0.5876411388, 1.1328998971, -0.1005788980),
    vec3<f32>(-0.0728498633, -0.0083494226, 1.1187296614),
);
const LOOK_TO_2020 = mat3x3<f32>(
    vec3<f32>(0.6274038959, 0.0690972894, 0.0163914389),
    vec3<f32>(0.3292830384, 0.9195403951, 0.0880133079),
    vec3<f32>(0.0433130657, 0.0113623156, 0.8955952532),
);

fn lut1d_at(second: bool, i: u32) -> f32 {
    if (second) { return lut1d_2[i]; }
    return lut1d[i];
}

fn shaper_lookup(second: bool, n: u32, e: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var c = 0u; c < 3u; c++) {
        let lo = lut1d_at(second, c);
        let span = max(lut1d_at(second, 3u + c) - lo, 1e-12);
        let p = clamp((e[c] - lo) / span, 0.0, 1.0) * f32(n - 1u);
        let i = min(u32(p), n - 2u);
        let v0 = lut1d_at(second, 6u + 3u * i + c);
        let v1 = lut1d_at(second, 9u + 3u * i + c);
        o[c] = v0 + (p - f32(i)) * (v1 - v0);
    }
    return o;
}

// REQ-P08-05 — tetrahedral trên miền DOMAIN của LUT, khớp CPU `tetra`.
fn tetra_lookup(second: bool, p: LookParams, e: vec3<f32>) -> vec3<f32> {
    let span = max(p.domain_max.xyz - p.domain_min.xyz, vec3<f32>(1e-12));
    let t = (e - p.domain_min.xyz) / span;
    if (second) { return lut3d_tetra(lut3d_2, t, p.size3d); }
    return lut3d_tetra(lut3d, t, p.size3d);
}

fn look_lookup(second: bool, e: vec3<f32>) -> vec3<f32> {
    var p = look;
    if (second) { p = look2; }
    var o = e;
    if (p.size1d >= 2u) { o = shaper_lookup(second, p.size1d, o); }
    if (p.size3d >= 2u) { o = tetra_lookup(second, p, o); }
    return o;
}

// Đầu vào LUT `e` và phần đi vòng (`Bypass` của CPU).
struct LookEnc {
    e: vec3<f32>,
    add: vec3<f32>,  // ρ; log: δ, hoặc x_c khi kênh ≤ 0
    r: vec3<f32>,    // phần âm của curvespace; log: 1 khi kênh ≤ 0
    s: f32,          // hệ số highlight của curvespace
};

// plan §2.6; `x` hữu hạn.
fn look_encode(space: u32, x: vec3<f32>, d: DrtParams) -> LookEnc {
    let zero = vec3<f32>(0.0);
    let one = vec3<f32>(1.0);
    if (space == LOOK_LOG) {
        let l = log2(max(x, vec3<f32>(LOOK_FLOOR)) / LOOK_MID) + 10.0;
        let e = clamp(l / 16.0, zero, one);
        let neg = x <= zero;
        return LookEnc(select(e, zero, neg), select(l - 16.0 * e, x, neg), select(zero, one, neg), 1.0);
    }
    let v_max = drt_t_inv(vec3<f32>(d.misc.y), d.curve, d.misc.y).x;
    let v = d.m_in * x;
    let s = max(max(v.x, max(v.y, v.z)) / v_max, 1.0);
    let y7 = LOOK_TO_709 * (d.m_in_inv * drt_t(v / s, d.curve));
    let yc = clamp(y7, zero, one);
    var e = srgb_oetf(yc);
    if (space == 1u) { e = gamma_oetf(yc, 2.4); }
    return LookEnc(e, y7 - yc, min(v / s, zero), s);
}

fn look_decode(space: u32, o: vec3<f32>, by: LookEnc, d: DrtParams) -> vec3<f32> {
    if (space == LOOK_LOG) {
        let ev = 16.0 * clamp(o, vec3<f32>(0.0), vec3<f32>(1.0)) - 10.0;
        let pos = LOOK_MID * exp2(ev + by.add);
        let neg = LOOK_MID * (exp2(ev) - exp2(-10.0)) + by.add;
        return select(pos, neg, by.r > vec3<f32>(0.0));
    }
    // REQ-P08-16: giữ LUT HDR (> 1). Chặn trên chỉ để f32 không tràn; tới đó DRT đã bão hòa.
    let c = min(o, vec3<f32>(65504.0));
    var lin = srgb_eotf(c);
    if (space == 1u) { lin = gamma_oetf(c, 1.0 / 2.4); }
    let y = LOOK_TO_2020 * (lin + by.add);
    return by.s * (d.m_in_inv * (drt_t_inv(d.m_in * y, d.curve, d.misc.y) + by.r));
}

// mask_ai của pixel; 1 khi không có mask.
fn look_mask(px: vec2<u32>) -> f32 {
    if (look.has_mask == 0u) { return 1.0; }
    return textureLoad(skin_mask, px, 0).r;
}

// REQ-P08-08/10/11: x = đầu vào N13 (working, hữu hạn) → đầu ra N13.
fn look_apply(x: vec3<f32>, mask_ai: f32, d: DrtParams) -> vec3<f32> {
    let a = look.amount;
    if (look.enabled == 0u || a == 0.0) { return x; }
    let s0 = look.input_space;
    let first = look_encode(s0, x, d);
    var o = look_lookup(false, first.e);
    var by = first;
    var space = s0;
    if (look2.enabled != 0u) {
        // Giữa hai LUT: giải về working rồi mã hóa lại.
        space = look2.input_space;
        by = look_encode(space, look_decode(s0, o, first, d), d);
        o = look_lookup(true, by.e);
    }
    var keep = 0.0;
    if (look.skin_k > 0.0 && look.skin_scope == 0u) {
        keep = look.skin_k * protect_weight(x, mask_ai, d);
    }
    if (space != s0) {
        let chained = look_decode(space, o, by, d);
        if (a == 1.0 && keep == 0.0) { return chained; }
        by = look_encode(s0, chained, d);
        o = by.e;
    }
    var oh = first.e + a * (o - first.e);
    if (a > 1.0) { oh = clamp(oh, vec3<f32>(0.0), vec3<f32>(1.0)); }
    oh = oh + (first.e - oh) * keep;
    let out = look_decode(s0, oh, by, d);
    if (look2.enabled == 0u) { return out; }
    // Chuỗi đổi phần đi vòng (ρ/δ): chuyển dần từ phần của đầu vào (a = 0) sang phần của chuỗi (a ≥ 1).
    let base = look_decode(s0, oh, first, d);
    return base + (out - base) * (min(a, 1.0) * (1.0 - keep));
}

// REQ-P08-30 (CHG-007): skin_scope = 1 ⇒ trộn ở working về đầu vào N11; w11 = protect_weight(x11).
fn look_skin_color_stack(x13: vec3<f32>, x11: vec3<f32>, w11: f32) -> vec3<f32> {
    if (look.skin_scope == 0u || look.skin_k <= 0.0 || w11 == 0.0) { return x13; }
    return x13 + (x11 - x13) * (look.skin_k * w11);
}

// REQ-P08-08/10/11/30: N13 đầy đủ cho cả hai phạm vi (`lut` và `color_stack`).
fn look_apply_with_color_stack(x13_in: vec3<f32>, x11_in: vec3<f32>, mask_ai: f32, d: DrtParams) -> vec3<f32> {
    let x13 = look_apply(x13_in, mask_ai, d);
    if (look.skin_scope == 0u || look.skin_k <= 0.0) { return x13; }
    return look_skin_color_stack(x13, x11_in, protect_weight(x11_in, mask_ai, d));
}
