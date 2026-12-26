// SPEC-P05 T-P05-09 — push-pull bước push cho trường sắc độ (Gortler et al. 1996, plan §3);
// Ghép sau hl/common.wgsl. Nội suy bilinear trên các ô RGBA32F trong buffer dùng chung.
// CPU ref: literaw_core::nodes::highlight::opposed::Field::push_pull.

@group(0) @binding(0) var<uniform> P : HlPass;
@group(0) @binding(1) var<storage, read_write> cells : array<vec4<f32>>;
@group(0) @binding(2) var dst : texture_storage_2d<rgba16float, write>;

fn base_cell(v : vec4<f32>) -> vec4<f32> {
  if (v.a > 0.0) {
    return vec4<f32>(v.rgb / v.a, v.a);
  }
  return vec4<f32>(1.0, 1.0, 1.0, 0.0);
}

fn sample_coarse(pos : vec2<u32>) -> vec3<f32> {
  if (all(P.coarse.size == vec2<u32>(1u))) {
    return base_cell(cells[P.coarse.offset]).rgb;
  }
  let edge = vec2<f32>(P.coarse.size - vec2<u32>(1u));
  let p = clamp((vec2<f32>(pos) + vec2<f32>(0.5)) * 0.5 - vec2<f32>(0.5), vec2<f32>(0.0), edge);
  let lo = vec2<u32>(p);
  let hi = min(lo + vec2<u32>(1u), vec2<u32>(edge));
  let t = p - vec2<f32>(lo);
  let tl = cells[cell_index(P.coarse, lo)].rgb;
  let tr = cells[cell_index(P.coarse, vec2<u32>(hi.x, lo.y))].rgb;
  let bl = cells[cell_index(P.coarse, vec2<u32>(lo.x, hi.y))].rgb;
  let br = cells[cell_index(P.coarse, hi)].rgb;
  let top = mix(tl, tr, t.x);
  let bot = mix(bl, br, t.x);
  return mix(top, bot, t.y);
}

fn push_cell(pos : vec2<u32>) -> vec4<f32> {
  let cell = cells[cell_index(P.fine, pos)];
  if (all(P.fine.size == vec2<u32>(1u))) {
    return base_cell(cell);
  }
  let prior = sample_coarse(pos);
  let w = cell.a;
  let alpha = min(w, 1.0);
  let c = (cell.rgb / max(w, HL_EPS)) * alpha + prior * (1.0 - alpha);
  return vec4<f32>(c, w);
}

@compute @workgroup_size(8, 8)
fn hl_push_f32(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= P.fine.size)) {
    return;
  }
  cells[cell_index(P.fine, gid.xy)] = push_cell(gid.xy);
}

@compute @workgroup_size(8, 8)
fn hl_push_f16(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= P.fine.size)) {
    return;
  }
  textureStore(dst, gid.xy, push_cell(gid.xy));
}
