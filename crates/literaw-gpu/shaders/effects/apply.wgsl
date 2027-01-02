// N16 per-pixel effects in scene-linear Rec.2020, before N17.
// Order (DEC-093 / contracts/effects-math.md §1): glow -> halation -> vignette -> grain.
struct EffectsUniform {
    grain: GrainParams,
    view_size_px: vec2<f32>,
    vignette_s: vec2<f32>,
    vignette_shape: vec4<f32>,
    vignette_h: f32,
    enable_mask: u32,
    grid_scale: vec2<f32>,
    uv_origin: vec2<f32>,
    uv_scale: vec2<f32>,
    halation_tint: vec4<f32>,
    glow_gain: f32,
    glow_mode: u32,
    padding: vec2<u32>,
}

struct EffectsDrt {
    params: DrtParams,
    psi_limits: vec2<f32>,
}

@group(0) @binding(0) var<uniform> effects: EffectsUniform;
@group(0) @binding(1) var<uniform> drt: EffectsDrt;
@group(0) @binding(2) var<storage, read> view_grid: array<vec2<f32>>;
@group(0) @binding(3) var src: texture_2d<f32>;
@group(0) @binding(4) var dst: texture_storage_2d<rgba32float, write>;
@group(0) @binding(5) var<storage, read_write> counters: array<atomic<u32>, 2>;
@group(0) @binding(6) var glow_field: texture_2d<f32>;
@group(0) @binding(7) var halation_field: texture_2d<f32>;

fn effect_view_position(pixel: vec2<u32>) -> vec2<f32> {
    let origin = round(effects.uv_origin / effects.uv_scale);
    let p = min((origin + vec2<f32>(pixel) + 0.5) * effects.grid_scale, vec2<f32>(128.0));
    let cell = min(vec2<u32>(p), vec2<u32>(127u));
    let fraction = p - vec2<f32>(cell);
    let index = cell.y * 129u + cell.x;
    let top = mix(view_grid[index], view_grid[index + 1u], fraction.x);
    let bottom = mix(view_grid[index + 129u], view_grid[index + 130u], fraction.x);
    return mix(top, bottom, fraction.y);
}

fn clean_effects_rgb(rgb: vec3<f32>) -> vec3<f32> {
    let exponent = vec3<u32>(0x7f800000u);
    let bad = (bitcast<vec3<u32>>(rgb) & exponent) == exponent;
    if (any(bad)) {
        let count = select(vec3<u32>(0u), vec3<u32>(1u), bad);
        atomicAdd(&counters[0], count.r + count.g + count.b);
    }
    return select(rgb, vec3<f32>(0.0), bad);
}

// Bilinear lookup matching `GlobalData::sample` in crates/literaw-core/src/tiles/global.rs.
fn sample_l3_rgb(tex: texture_2d<f32>, uv: vec2<f32>) -> vec3<f32> {
    let dims = textureDimensions(tex);
    let last = dims - vec2<u32>(1u);
    let texel = clamp(uv * vec2<f32>(dims) - 0.5, vec2<f32>(0.0), vec2<f32>(last));
    let lo = vec2<u32>(texel);
    let hi = min(lo + vec2<u32>(1u), last);
    let f = texel - vec2<f32>(lo);
    let tl = textureLoad(tex, vec2<i32>(i32(lo.x), i32(lo.y)), 0).rgb;
    let tr = textureLoad(tex, vec2<i32>(i32(hi.x), i32(lo.y)), 0).rgb;
    let bl = textureLoad(tex, vec2<i32>(i32(lo.x), i32(hi.y)), 0).rgb;
    let br = textureLoad(tex, vec2<i32>(i32(hi.x), i32(hi.y)), 0).rgb;
    return mix(mix(tl, tr, f.x), mix(bl, br, f.x), f.y);
}

fn sample_l3_r(tex: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let dims = textureDimensions(tex);
    let last = dims - vec2<u32>(1u);
    let texel = clamp(uv * vec2<f32>(dims) - 0.5, vec2<f32>(0.0), vec2<f32>(last));
    let lo = vec2<u32>(texel);
    let hi = min(lo + vec2<u32>(1u), last);
    let f = texel - vec2<f32>(lo);
    let tl = textureLoad(tex, vec2<i32>(i32(lo.x), i32(lo.y)), 0).r;
    let tr = textureLoad(tex, vec2<i32>(i32(hi.x), i32(lo.y)), 0).r;
    let bl = textureLoad(tex, vec2<i32>(i32(lo.x), i32(hi.y)), 0).r;
    let br = textureLoad(tex, vec2<i32>(i32(hi.x), i32(hi.y)), 0).r;
    return mix(mix(tl, tr, f.x), mix(bl, br, f.x), f.y);
}

// Orton screen in P06 curve space Π with residual preservation (contracts/effects-math.md §4).
fn effects_orton(
    x0: vec3<f32>,
    field: vec3<f32>,
    beta: f32,
    d: DrtParams,
    psi_limits: vec2<f32>,
) -> vec3<f32> {
    let v0 = d.m_in * x0;
    let s0 = max(1.0, max(v0.x, max(v0.y, v0.z)) / psi_limits.y);
    let vh0 = v0 / s0;
    let vp0 = max(vh0, vec3<f32>(0.0));
    let r0 = vh0 - vp0;
    let q0 = ext_oetf(d.m_in_inv * drt_t(vp0, d.curve));

    let vo = d.m_in * field;
    let so = max(1.0, max(vo.x, max(vo.y, vo.z)) / psi_limits.y);
    let vpo = max(vo / so, vec3<f32>(0.0));
    let qo = ext_oetf(d.m_in_inv * drt_t(vpo, d.curve));

    let screened = q0 + (1.0 - q0) * beta * clamp(qo, vec3<f32>(0.0), vec3<f32>(1.0));
    let q1 = select(q0, screened, q0 < vec3<f32>(1.0));

    let w = d.m_in * ext_eotf(q1);
    let clamped = any(w < vec3<f32>(-1e-6)) || any(w > vec3<f32>(psi_limits.x + 1e-6));
    if (clamped) {
        atomicAdd(&counters[1], 1u);
    }
    return s0 * (d.m_in_inv * (drt_t_inv(w, d.curve, psi_limits.x) + r0));
}

@compute @workgroup_size(16, 16)
fn apply_effects(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(src))) {
        return;
    }
    let pixel = vec2<i32>(id.xy);
    let input = textureLoad(src, pixel, 0);
    var rgb = clean_effects_rgb(input.rgb);
    let uv = effects.uv_origin + (vec2<f32>(id.xy) + 0.5) * effects.uv_scale;
    if ((effects.enable_mask & 1u) != 0u) {
        let field = sample_l3_rgb(glow_field, uv);
        if (effects.glow_mode == 0u) {
            rgb += effects.glow_gain * field;
        } else {
            rgb = effects_orton(rgb, field, effects.glow_gain, drt.params, drt.psi_limits);
        }
    }
    if ((effects.enable_mask & 2u) != 0u) {
        let energy = sample_l3_r(halation_field, uv);
        if (energy != 0.0) {
            rgb += effects.halation_tint.rgb * energy;
        }
    }
    if ((effects.enable_mask & 12u) != 0u) {
        let v = effect_view_position(id.xy);
        if ((effects.enable_mask & 4u) != 0u) {
            rgb = effects_vignette(
                rgb, v, effects.view_size_px, effects.vignette_s,
                effects.vignette_shape, effects.vignette_h, drt.params, drt.psi_limits,
            );
        }
        if ((effects.enable_mask & 8u) != 0u) {
            rgb = grain_apply(rgb, v, effects.grain, drt.params);
        }
    }
    textureStore(dst, pixel, vec4<f32>(clean_effects_rgb(rgb), input.a));
}
