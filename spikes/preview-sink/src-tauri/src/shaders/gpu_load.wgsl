// Calibrated synthetic GPU load compute pass over a packed rgba16float buffer (SPEC-F02 plan §2.1).

struct LoadParams {
    pixel_count: u32,
    iterations: u32,
    gen: u32,
    dispatch_width: u32,
}

@group(0) @binding(0) var<uniform> params: LoadParams;
@group(0) @binding(1) var<storage, read_write> pixels: array<vec2<u32>>;

@compute @workgroup_size(256, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.y * params.dispatch_width + gid.x;
    if (idx >= params.pixel_count || params.iterations == 0u) {
        return;
    }

    let packed = pixels[idx];
    let rg = unpack2x16float(packed.x);
    let ba = unpack2x16float(packed.y);
    var c = vec4<f32>(rg.x, rg.y, ba.x, ba.y);

    let phase = f32(params.gen & 255u) * 0.001 + 0.01;
    for (var i: u32 = 0u; i < params.iterations; i = i + 1u) {
        // Approximate linear-light tone + color-matrix ALU work (non-eliminable).
        let luma = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let shifted = c.rgb * 1.015 + vec3<f32>(luma * 0.01 + phase, phase * 0.5, -phase * 0.25);
        let mapped = shifted / (vec3<f32>(1.0) + abs(shifted) * 0.125);
        c = vec4<f32>(clamp(mapped, vec3<f32>(0.0), vec3<f32>(4.0)), 1.0);
    }

    pixels[idx] = vec2<u32>(pack2x16float(c.xy), pack2x16float(c.zw));
}
