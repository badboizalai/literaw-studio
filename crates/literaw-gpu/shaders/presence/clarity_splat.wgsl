// N10 uses the N08 bilateral splat geometry, evaluating dehaze and log luminance in place
// so a full-resolution log-luminance scratch texture is unnecessary at L0.
@group(0) @binding(7) var splat_dst: texture_storage_3d<rg32float, write>;

const CLARITY_VERTICES = 46u; // NZ in tone/bilateral_splat.wgsl

@compute @workgroup_size(8, 8)
fn splat_clarity(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = pp.roi.zw + id.xy;
    if (any(g >= textureDimensions(splat_dst).xy)) { return; }
    let cell = u32(pp.grid.z);
    let hi = ((2u * g + 1u) * cell + 1u) / 2u;
    let start = select(hi - cell, vec2<u32>(0u), g == vec2<u32>(0u));
    let src_origin = pp.roi.xy;
    let src_end = src_origin + textureDimensions(src);
    if (any(start >= src_end)) { return; }
    let end = min(hi, src_end);
    var cells: array<vec2<f32>, CLARITY_VERTICES>;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let pixel = vec2<u32>(x, y) - src_origin;
            var rgb = finite_rgb(textureLoad(src, pixel, 0).rgb);
            if (HAS_DEHAZE) { rgb = dehaze(rgb, pixel); }
            let ell = log_lum(rgb);
            let z = u32(clarity_range_coord(ell) + 0.5);
            cells[z] += vec2<f32>(ell, 1.0);
        }
    }
    for (var z = 0u; z < CLARITY_VERTICES; z++) {
        textureStore(splat_dst, vec3<u32>(g, z), vec4<f32>(cells[z], 0.0, 0.0));
    }
}
