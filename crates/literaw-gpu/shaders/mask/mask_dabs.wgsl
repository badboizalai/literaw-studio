// SPEC-M01 T-M01-08 — raster nét cọ theo bin tile 64² (REQ-M01-03, REQ-M01-08, REQ-M01-09).
// Thứ tự duyệt cố định theo nét và dab (không atomic) ⇒ bit-identical giữa các lần chạy.

const PI: f32 = 3.141592653589793;
const BIN_SIZE: u32 = 64u;
const AUTO_SIGMA_C: f32 = 0.04;

struct DabGpu {
    c: vec2<f32>,
    r_eff: f32,
    flow_eff: f32,
    density: f32,
    feather: f32,
    stroke_idx: u32,
    flags: u32,
    c_ref: vec4<f32>,
}

struct DabsView {
    size: vec2<u32>,
    o_scale: vec2<f32>,
    bins_x: u32,
    row_words: u32,
    level_scale: f32,
    has_guide: u32,
    base_size: vec2<u32>,
    guide_size: vec2<u32>,
    guide_offset: vec2<u32>,
    _pad: vec2<u32>,
}

@group(0) @binding(0) var<uniform> view: DabsView;
@group(0) @binding(1) var<storage, read> uv_o: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read> dabs: array<DabGpu>;
@group(0) @binding(3) var<storage, read> bin_starts: array<u32>;
@group(0) @binding(4) var<storage, read> bin_indices: array<u32>;
@group(0) @binding(5) var<storage, read> base_r8: array<u32>;
@group(0) @binding(6) var<storage, read> guide: array<f32>;
@group(0) @binding(7) var<storage, read_write> packed_output: array<u32>;

fn base_texel(p: vec2<u32>) -> f32 {
    let i = p.y * view.base_size.x + p.x;
    return f32((base_r8[i / 4u] >> (8u * (i % 4u))) & 255u) / 255.0;
}

fn sample_base(u: vec2<f32>) -> f32 {
    let last = view.base_size - vec2<u32>(1u);
    let q = clamp(u * vec2<f32>(view.base_size) - vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(last));
    let lo = vec2<u32>(q);
    let hi = min(lo + vec2<u32>(1u), last);
    let f = fract(q);
    let top = mix(base_texel(lo), base_texel(vec2<u32>(hi.x, lo.y)), f.x);
    let bot = mix(base_texel(vec2<u32>(lo.x, hi.y)), base_texel(hi), f.x);
    return mix(top, bot, f.y);
}

fn guide_at(p: vec2<u32>) -> vec3<f32> {
    let i = (p.y * view.guide_size.x + p.x) * 3u;
    return vec3<f32>(guide[i], guide[i + 1u], guide[i + 2u]);
}

fn merge_stroke(a: f32, s: f32, density: f32, erase: bool) -> f32 {
    let v = min(s, density);
    if (erase) {
        return a * (1.0 - v);
    }
    return a + v * (1.0 - a);
}

fn eval_pixel(coord: vec2<u32>) -> f32 {
    let idx = coord.y * view.size.x + coord.x;
    let u = uv_o[idx];
    let p = u * view.o_scale;
    var a = 0.0;
    if (view.base_size.x > 0u && view.base_size.y > 0u) {
        a = sample_base(u);
    }

    var pixel_color = vec3<f32>(0.0);
    var pixel_grad = 0.0;
    if (view.has_guide != 0u) {
        let gp = coord + view.guide_offset;
        pixel_color = guide_at(gp);
        let left = max(gp.x, 1u) - 1u;
        let right = min(gp.x + 1u, view.guide_size.x - 1u);
        let top = max(gp.y, 1u) - 1u;
        let bottom = min(gp.y + 1u, view.guide_size.y - 1u);
        let dx = (guide_at(vec2<u32>(right, gp.y)).x - guide_at(vec2<u32>(left, gp.y)).x)
            / f32(max(right - left, 1u));
        let dy = (guide_at(vec2<u32>(gp.x, bottom)).x - guide_at(vec2<u32>(gp.x, top)).x)
            / f32(max(bottom - top, 1u));
        pixel_grad = length(vec2<f32>(dx, dy));
    }

    let bin = (coord.y / BIN_SIZE) * view.bins_x + (coord.x / BIN_SIZE);
    let start = bin_starts[bin];
    let end = bin_starts[bin + 1u];

    var s = 0.0;
    var cur_stroke = 0xffffffffu;
    var cur_density = 0.0;
    var cur_erase = false;

    for (var k = start; k < end; k++) {
        let d = dabs[bin_indices[k]];
        if (d.stroke_idx != cur_stroke) {
            if (cur_stroke != 0xffffffffu) {
                a = merge_stroke(a, s, cur_density, cur_erase);
            }
            s = 0.0;
            cur_stroke = d.stroke_idx;
            cur_density = d.density;
            cur_erase = (d.flags & 1u) != 0u;
        }
        let dp = p - d.c;
        let d2 = dot(dp, dp);
        if (d.r_eff > 0.0 && d2 <= d.r_eff * d.r_eff) {
            let rho = min(sqrt(d2) / d.r_eff, 1.0);
            var w = 1.0;
            if (d.feather > 0.0 && rho > 1.0 - d.feather) {
                w = 0.5 * (1.0 + cos(PI * (rho - 1.0 + d.feather) / d.feather));
            }
            var gate = 1.0;
            if ((d.flags & 2u) != 0u && view.has_guide != 0u) {
                let dc = pixel_color - d.c_ref.xyz;
                let color_weight = exp(-dot(dc, dc) / (2.0 * AUTO_SIGMA_C * AUTO_SIGMA_C));
                let edge_weight = 1.0 - smoothstep(0.08, 0.20, pixel_grad * d.r_eff * view.level_scale);
                gate = color_weight * edge_weight;
            }
            s += d.flow_eff * w * gate * (1.0 - s);
        }
    }
    if (cur_stroke != 0xffffffffu) {
        a = merge_stroke(a, s, cur_density, cur_erase);
    }
    return clamp(a, 0.0, 1.0);
}

// Hai texel R16 mỗi u32, căn hàng theo COPY_BYTES_PER_ROW_ALIGNMENT để copy sang texture R16.
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x * 2u;
    if (x >= view.size.x || id.y >= view.size.y) {
        return;
    }
    var word = 0u;
    for (var lane = 0u; lane < 2u && x + lane < view.size.x; lane++) {
        let a = eval_pixel(vec2<u32>(x + lane, id.y));
        let q = u32(floor(a * 65535.0 + 0.5));
        word |= q << (16u * lane);
    }
    packed_output[id.y * view.row_words + id.x] = word;
}
