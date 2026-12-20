// Contract SPEC-P08 — N13 Look/LUT (đoạn gộp vào Mega-Pass). Khớp LookParamsGpu (64 B).
// Chuỗi film_sim → lut: Mega-Pass gọi look_apply hai lần với hai bind group (plan §2.8).

struct LookParams {
    domain_min: vec4<f32>,   // 0
    domain_max: vec4<f32>,   // 16
    amount: f32,             // 32  a ∈ [0,2]
    skin_k: f32,             // 36  P/100
    size3d: u32,             // 40
    size1d: u32,             // 44
    input_space: u32,        // 48
    has_mask: u32,           // 52
    enabled: u32,            // 56
    skin_scope: u32,         // 60  0 lut, 1 color_stack (REQ-P08-30)
};

@group(3) @binding(0) var<uniform> look: LookParams;
@group(3) @binding(1) var lut3d: texture_3d<f32>;           // rgba32float, không sampler (textureLoad)
@group(3) @binding(2) var<storage, read> lut1d: array<f32>; // 3*size1d, xen kẽ RGB
@group(3) @binding(3) var skin_mask: texture_2d<f32>;       // M04, r = mask; has_mask=0 ⇒ bỏ qua

fn lut_at(i: vec3<i32>) -> vec3<f32> { return textureLoad(lut3d, i, 0).rgb; }

// REQ-P08-05 — tetrahedral, phá hòa r>g>b (>=), khớp CPU `tetra`.
fn tetra_lookup(e: vec3<f32>) -> vec3<f32> {
    let n = f32(look.size3d);
    let span = max(look.domain_max.xyz - look.domain_min.xyz, vec3<f32>(1e-12));
    let p = clamp((e - look.domain_min.xyz) / span, vec3<f32>(0.0), vec3<f32>(1.0)) * (n - 1.0);
    let i = min(vec3<i32>(floor(p)), vec3<i32>(i32(look.size3d) - 2));
    let f = p - vec3<f32>(i);
    let c000 = lut_at(i);
    let c111 = lut_at(i + vec3<i32>(1, 1, 1));
    var o: vec3<f32>;
    if (f.x >= f.y) {
        if (f.y >= f.z) {
            let c100 = lut_at(i + vec3<i32>(1, 0, 0)); let c110 = lut_at(i + vec3<i32>(1, 1, 0));
            o = c000 + f.x * (c100 - c000) + f.y * (c110 - c100) + f.z * (c111 - c110);
        } else if (f.x >= f.z) {
            let c100 = lut_at(i + vec3<i32>(1, 0, 0)); let c101 = lut_at(i + vec3<i32>(1, 0, 1));
            o = c000 + f.x * (c100 - c000) + f.z * (c101 - c100) + f.y * (c111 - c101);
        } else {
            let c001 = lut_at(i + vec3<i32>(0, 0, 1)); let c101 = lut_at(i + vec3<i32>(1, 0, 1));
            o = c000 + f.z * (c001 - c000) + f.x * (c101 - c001) + f.y * (c111 - c101);
        }
    } else {
        if (f.z >= f.y) {
            let c001 = lut_at(i + vec3<i32>(0, 0, 1)); let c011 = lut_at(i + vec3<i32>(0, 1, 1));
            o = c000 + f.z * (c001 - c000) + f.y * (c011 - c001) + f.x * (c111 - c011);
        } else if (f.z >= f.x) {
            let c010 = lut_at(i + vec3<i32>(0, 1, 0)); let c011 = lut_at(i + vec3<i32>(0, 1, 1));
            o = c000 + f.y * (c010 - c000) + f.z * (c011 - c010) + f.x * (c111 - c011);
        } else {
            let c010 = lut_at(i + vec3<i32>(0, 1, 0)); let c110 = lut_at(i + vec3<i32>(1, 1, 0));
            o = c000 + f.y * (c010 - c000) + f.x * (c110 - c010) + f.z * (c111 - c110);
        }
    }
    return o;
}

fn shaper_lookup(e: vec3<f32>) -> vec3<f32> {
    if (look.size1d == 0u) { return e; }
    let n = f32(look.size1d);
    var o: vec3<f32>;
    for (var c = 0; c < 3; c = c + 1) {
        let p = clamp(e[c], 0.0, 1.0) * (n - 1.0);
        let i = min(u32(floor(p)), look.size1d - 2u);
        let f = p - f32(i);
        o[c] = mix(lut1d[3u * i + u32(c)], lut1d[3u * (i + 1u) + u32(c)], f);
    }
    return o;
}

// REQ-P08-08/10: e đã mã hóa (plan §2.6), w = protect_weight(x_in) (hàm dùng chung color/skin.wgsl).
fn look_apply(e: vec3<f32>, w_skin: f32) -> vec3<f32> {
    if (look.enabled == 0u || look.amount == 0.0) { return e; }
    var o = shaper_lookup(e);
    if (look.size3d >= 2u) { o = tetra_lookup(o); }
    var oh = e + look.amount * (o - e);
    if (look.amount > 1.0) { oh = clamp(oh, vec3<f32>(0.0), vec3<f32>(1.0)); }
    if (look.skin_scope == 0u) { oh = oh + (e - oh) * (look.skin_k * w_skin); }
    // REQ-P08-16: LUT HDR (>1) được giữ; NaN không phát sinh vì e đã sanitize.
    return oh;
}

// REQ-P08-30 (CHG-007): skin_scope = 1 ⇒ trộn ở working về đầu vào N11; w11 = protect_weight(x11).
fn look_skin_color_stack(x13: vec3<f32>, x11: vec3<f32>, w11: f32) -> vec3<f32> {
    return x13 + (x11 - x13) * (look.skin_k * w11);
}
