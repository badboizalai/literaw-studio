// SPEC-P05 N08 (CHG-0076). Bilateral grid splat (Chen, Paris, Durand 2007), after tone/common.wgsl.
// Each invocation gathers the pixels nearest to one (x, y) vertex, so the sums need no atomics.
@group(0) @binding(0) var<uniform> tp: ToneParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_3d<rg32float, write>;

// Same values as `BilateralGridConsts` in literaw-core and tone_bilateral_apply.wgsl.
const RANGE = vec2<f32>(-12.0, 10.0);
const RANGE_STEP = 0.5;
const NZ = 46u;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = tp.roi.zw + id.xy;
    if (any(g >= textureDimensions(dst).xy)) { return; }
    // Pixels p with round(p / cell) == g, halves rounding up.
    let cell = u32(tp.grid.z);
    let hi = ((2u * g + 1u) * cell + 1u) / 2u;
    let start = select(hi - cell, vec2<u32>(0u), g == vec2<u32>(0u));
    let src_origin = tp.roi.xy;
    let src_end = src_origin + textureDimensions(src);
    if (any(start >= src_end)) { return; }
    let end = min(hi, src_end);
    var cells: array<vec2<f32>, NZ>;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let rgb = textureLoad(src, vec2<u32>(x, y) - src_origin, 0).rgb;
            let finite = (bitcast<vec3<u32>>(rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
            let l = log_lum(select(vec3<f32>(0.0), rgb, finite), tp);
            let z = u32((clamp(l, RANGE.x, RANGE.y) - RANGE.x) / RANGE_STEP + 0.5);
            cells[z] += vec2<f32>(l, 1.0);
        }
    }
    for (var z = 0u; z < NZ; z++) {
        textureStore(dst, vec3<u32>(g, z), vec4<f32>(cells[z], 0.0, 0.0));
    }
}
