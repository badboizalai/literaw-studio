// SPEC-R01: cache canonical B1/B2/R/H_s in 8 bytes per pixel, then combine
// the target tile's B0 with that cache. The tile input includes its B0 halo.
struct SkinSmoothUniforms {
    s: f32,
    g_p: f32,
    w_low: f32,
    w_high: f32,
    g_dnb: f32,
    sigma_t: f32,
    sigma_m: f32,
    sigma_d: f32,
    opacity: f32,
    roi_scale: f32,
    mode: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
    _pad3: u32,
    _pad4: u32,
}

struct Tile {
    size: vec2<u32>,
    offset: vec2<u32>,
    output_size: vec2<u32>,
    coarse_size: vec2<u32>,
    coarse_origin: vec2<f32>,
}

@group(0) @binding(0) var<uniform> tile: Tile;
@group(0) @binding(1) var<uniform> skin: SkinSmoothUniforms;
@group(0) @binding(2) var<storage, read> rgba: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> alpha: array<f32>;
@group(0) @binding(4) var<storage, read> b0: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read> cache: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read_write> output: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read_write> lightness: array<f32>;
@group(0) @binding(8) var<storage, read> b1: array<vec2<f32>>;
@group(0) @binding(9) var<storage, read> b2: array<vec2<f32>>;
@group(0) @binding(10) var<storage, read> reference: array<vec2<f32>>;
@group(0) @binding(11) var<storage, read> hs: array<vec2<f32>>;
@group(0) @binding(12) var<storage, read_write> packed: array<vec2<u32>>;

fn normalized(pair: vec2<f32>) -> f32 {
    return pair.x / max(pair.y, 1e-4);
}

@compute @workgroup_size(8, 8)
fn luminance(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.size) { return; }
    let i = id.y * tile.size.x + id.x;
    lightness[i] = oklab_from_rec2020(rgba[i].rgb).x;
}

@compute @workgroup_size(8, 8)
fn pack_coarse(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.size) { return; }
    let i = id.y * tile.size.x + id.x;
    packed[i] = vec2<u32>(
        pack2x16float(vec2<f32>(normalized(b1[i]), normalized(b2[i]))),
        pack2x16float(vec2<f32>(normalized(reference[i]), normalized(hs[i]))),
    );
}

fn unpack_coarse(x: u32, y: u32) -> vec3<f32> {
    let c = cache[y * tile.coarse_size.x + x];
    return vec3<f32>(unpack2x16float(c.x), unpack2x16float(c.y).y);
}

fn sample_coarse(source: vec2<u32>) -> vec3<f32> {
    let limit = tile.coarse_size - 1u;
    let q = clamp(tile.coarse_origin + vec2<f32>(source) * skin.roi_scale, vec2<f32>(0.0), vec2<f32>(limit));
    let lo = vec2<u32>(q);
    let hi = min(lo + 1u, limit);
    let f = fract(q);
    let top = mix(unpack_coarse(lo.x, lo.y), unpack_coarse(hi.x, lo.y), f.x);
    let bottom = mix(unpack_coarse(lo.x, hi.y), unpack_coarse(hi.x, hi.y), f.x);
    return mix(top, bottom, f.y);
}

@compute @workgroup_size(8, 8)
fn recombine(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= tile.output_size) { return; }
    let source = id.xy + tile.offset;
    let i = source.y * tile.size.x + source.x;
    let dst = id.y * tile.output_size.x + id.x;
    let input = rgba[i];
    let a = alpha[i] * skin.opacity;
    if a == 0.0 || (skin.s == 0.0 && skin.g_dnb == 0.0) {
        output[dst] = input;
        return;
    }

    let fine_pair = b0[i];
    if fine_pair.y < 1e-3 {
        output[dst] = input;
        return;
    }
    let fine = normalized(fine_pair);
    let lab = oklab_from_rec2020(input.rgb);
    let coarse = sample_coarse(source);
    var delta = (skin.g_p - 1.0) * (lab.x - fine);
    if skin.s != 0.0 && skin.mode != 2u {
        let t = fine - coarse.x;
        let gate_t = 1.0 - smoothstep(3.0, 6.0, abs(t) / max(skin.sigma_t, 1e-6));
        let dt = 0.85 * gate_t * t;
        if skin.mode == 0u {
            delta -= skin.s * dt;
        } else {
            let m = coarse.x - coarse.y;
            let gate_m = 1.0 - smoothstep(2.5, 5.0, abs(m) / max(skin.sigma_m, 1e-6));
            delta -= skin.s * (skin.w_high * dt + skin.w_low * 0.75 * gate_m * m);
        }
    }
    if skin.g_dnb != 0.0 {
        let cap = min(0.12, 0.25 * max(coarse.x, 0.0));
        let tone = smoothstep(0.02, 0.10, coarse.x) * (1.0 - smoothstep(0.92, 1.0, coarse.x));
        delta += tone * clamp(skin.g_dnb * coarse.z, -cap, cap);
    }
    let dl = a * delta;
    if dl == 0.0 {
        output[dst] = input;
        return;
    }
    output[dst] = vec4<f32>(rec2020_from_oklab(vec3<f32>(lab.x + dl, lab.yz)), input.a);
}
