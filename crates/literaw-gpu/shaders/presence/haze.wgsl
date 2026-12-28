// SPEC-P05 §5.1: dark channel ratio and the cell moments for t̂ guided by Y/S.
// Append after presence/common.wgsl and presence/light.wgsl.
@group(0) @binding(0) var<uniform> pp: PresenceParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dark: texture_2d<f32>;
@group(0) @binding(3) var ratio_dst: texture_storage_2d<r32float, write>;
@group(0) @binding(4) var guide_dst: texture_storage_2d<rg32float, write>;
@group(0) @binding(5) var cross_dst: texture_storage_2d<rg32float, write>;

@compute @workgroup_size(16, 16)
fn ratio(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(ratio_dst))) { return; }
    let r = haze_input(textureLoad(src, id.xy, 0).rgb, pp) / pp.atmos.xyz;
    textureStore(ratio_dst, id.xy, vec4<f32>(min(r.x, min(r.y, r.z)), 0.0, 0.0, 0.0));
}

// (ḡ, ḡ²) and (p̄, ḡ·p̄) per s×s cell.
@compute @workgroup_size(16, 16)
fn moments(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id.xy >= textureDimensions(guide_dst))) { return; }
    let cell = u32(pp.atmos.w);
    let start = id.xy * cell;
    let end = min(start + vec2<u32>(cell), textureDimensions(src));
    var sum = vec2<f32>(0.0);
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let at = vec2<u32>(x, y);
            let guide = dot(haze_input(textureLoad(src, at, 0).rgb, pp), LUMA);
            sum += vec2<f32>(guide, textureLoad(dark, at, 0).r);
        }
    }
    let area = end - start;
    let mean = sum / f32(area.x * area.y);
    textureStore(guide_dst, id.xy, vec4<f32>(mean.x, mean.x * mean.x, 0.0, 0.0));
    textureStore(cross_dst, id.xy, vec4<f32>(mean.y, mean.x * mean.y, 0.0, 0.0));
}
