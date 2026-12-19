// Deterministic synthetic preview pattern + gen barcode (SPEC-F02).
// Uses exact integer arithmetic so GPU output matches CPU reference bit-for-bit.

struct PatternParams {
    width: u32,
    height: u32,
    gen: u32,
    barcode_x: u32,
    barcode_y: u32,
    barcode_cell_px: u32,
    barcode_bits: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> params: PatternParams;
@group(0) @binding(1) var out_tex: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= params.width || y >= params.height) {
        return;
    }

    let cell = max(params.barcode_cell_px, 1u);
    let bx_end = params.barcode_x + params.barcode_bits * cell;
    let in_top = x >= params.barcode_x
        && x < bx_end
        && y >= params.barcode_y
        && y < params.barcode_y + cell;
    let has_bottom = params.height >= cell * 2u;
    let in_bottom = has_bottom
        && x >= params.barcode_x
        && x < bx_end
        && y >= params.height - cell
        && y < params.height;

    if (in_top || in_bottom) {
        let bit_idx = (x - params.barcode_x) / cell;
        let bit = (params.gen >> (bit_idx & 31u)) & 1u;
        let v = select(0.0, 1.0, bit != 0u);
        textureStore(out_tex, vec2<u32>(x, y), vec4<f32>(v, v, v, 1.0));
        return;
    }

    if (((x + (params.gen & 63u)) % 64u == 0u) || (y % 64u == 0u)) {
        let grid = 224.0 / 255.0;
        textureStore(out_tex, vec2<u32>(x, y), vec4<f32>(grid, grid, grid, 1.0));
        return;
    }

    let w_safe = max(params.width, 1u);
    let h_safe = max(params.height, 1u);
    let r = ((x * 255u) / w_safe + params.gen * 3u) & 255u;
    let g = ((y * 255u) / h_safe + params.gen * 5u) & 255u;
    let b = ((x ^ y) + params.gen * 7u) & 255u;
    textureStore(
        out_tex,
        vec2<u32>(x, y),
        vec4<f32>(f32(r) / 255.0, f32(g) / 255.0, f32(b) / 255.0, 1.0),
    );
}
