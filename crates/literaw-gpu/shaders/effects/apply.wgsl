// N16 per-pixel effects in scene-linear Rec.2020, before N17.
struct EffectsUniform {
    grain: GrainParams,
    view_size_px: vec2<f32>,
    vignette_s: vec2<f32>,
    vignette_shape: vec4<f32>,
    vignette_h: f32,
    enable_mask: u32,
    grid_scale: vec2<f32>,
}

struct EffectsDrt {
    params: DrtParams,
    psi_limits: vec2<f32>,
}

@group(0) @binding(0) var<uniform> effects: EffectsUniform;
@group(0) @binding(1) var<uniform> drt: EffectsDrt;
@group(0) @binding(2) var<storage, read> view_grid: array<vec2<f32>, 16641>;
@group(0) @binding(3) var src: texture_2d<f32>;
@group(0) @binding(4) var dst: texture_storage_2d<rgba32float, write>;
@group(0) @binding(5) var<storage, read_write> non_finite: atomic<u32>;

fn effect_view_position(pixel: vec2<u32>) -> vec2<f32> {
    let p = min((vec2<f32>(pixel) + 0.5) * effects.grid_scale, vec2<f32>(128.0));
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
        atomicAdd(&non_finite, count.r + count.g + count.b);
    }
    return select(rgb, vec3<f32>(0.0), bad);
}

@compute @workgroup_size(16, 16)
fn apply_effects(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(src))) {
        return;
    }
    let pixel = vec2<i32>(id.xy);
    let input = textureLoad(src, pixel, 0);
    var rgb = clean_effects_rgb(input.rgb);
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
    textureStore(dst, pixel, vec4<f32>(clean_effects_rgb(rgb), input.a));
}
