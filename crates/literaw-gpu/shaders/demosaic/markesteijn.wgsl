// SPEC-P03 T-P03-11 — Markesteijn-1 X-Trans (REQ-P03-04, plan §3.4). Ghép sau `demosaic/common.wgsl`.
// Tham chiếu CPU: `literaw_core::nodes::demosaic::markesteijn::markesteijn1_cpu` (cùng thứ tự phép tính).
// Mỗi pass đọc texture của pass trước và chỉ ghi write-only (nhánh ping-pong của contract), nên không
// cần `rgba16float` read_write và không có tranh chấp đọc/ghi khi lấy lân cận (REQ-P03-13).
// Bước 7 (median chênh màu §3.5) là `falsecolor.wgsl`.

struct XtransTap { dx: i32, dy: i32, w: f32, same_color_step: i32 }
struct XtransTables {
  n_dirs      : u32,
  halfsize_py : u32,
  halfsize_px : u32,
  _pad        : u32,
  taps        : array<XtransTap>,  // [pha 36][hướng 8][tap 6]
}

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(1) var<uniform> A : AlgoParams;
@group(0) @binding(2) var m : texture_2d<f32>;
@group(0) @binding(3) var<storage, read> X : XtransTables;

// Kết quả tạm: binding là input ở pass sau, output ở pass sinh ra nó. Layer = hướng.
@group(0) @binding(4) var green : texture_2d_array<f32>;
@group(0) @binding(4) var green_out : texture_storage_2d_array<r32float, write>;
@group(0) @binding(5) var dirs : texture_2d_array<f32>;
@group(0) @binding(5) var dirs_out : texture_storage_2d_array<rgba16float, write>;
// Mỗi hướng một nibble (tối đa 8 hướng): cờ đồng nhất 0/1, rồi số đếm 3×3 0..9.
@group(0) @binding(6) var flags : texture_2d<u32>;
@group(0) @binding(6) var flags_out : texture_storage_2d<r32uint, write>;
@group(0) @binding(7) var homog : texture_2d<u32>;
@group(0) @binding(7) var homog_out : texture_storage_2d<r32uint, write>;
@group(0) @binding(8) var rgb_out : texture_storage_2d<rgba32float, write>;

// Ra ngoài tile thì kẹp, như `idx` của CPU.
fn at(p: vec2<i32>) -> vec2<i32> {
  return clamp(p, vec2<i32>(0), vec2<i32>(U.tile_size) - 1);
}

fn mos(p: vec2<i32>) -> f32 {
  return textureLoad(m, at(p), 0).x;
}

// Hướng cơ sở: H, V, D1 (↘), D2 (↗).
fn dir_vec(d: u32) -> vec2<i32> {
  switch d % 4u {
    case 0u: { return vec2<i32>(1, 0); }
    case 1u: { return vec2<i32>(0, 1); }
    case 2u: { return vec2<i32>(1, 1); }
    default: { return vec2<i32>(1, -1); }
  }
}

// Bước 1: min/max các green trong 8-lân cận.
fn green_bounds(p: vec2<i32>) -> vec2<f32> {
  var b = vec2<f32>(1e30, -1e30);
  for (var oy = -1; oy <= 1; oy++) {
    for (var ox = -1; ox <= 1; ox++) {
      let q = p + vec2<i32>(ox, oy);
      if (ox == 0 && oy == 0) || cfa_color(q) != 1u { continue; }
      let v = mos(q);
      b = vec2<f32>(min(b.x, v), max(b.y, v));
    }
  }
  return b;
}

// Bước 1–2: giả thuyết green theo hướng, kẹp theo lân cận.
@compute @workgroup_size(16, 16, 1)
fn mk_green_dirs(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let is_green = cfa_color(p) == 1u;
  let b = green_bounds(p);
  let g6 = ((U.tile_origin + p) % 6 + 6) % 6;
  let phase = u32(g6.y * 6 + g6.x);
  for (var d = 0u; d < A.n_dirs; d++) {
    var g = mos(p);
    if !is_green {
      g = 0.0;
      let base = (phase * 8u + d) * 6u;
      for (var k = 0u; k < 6u; k++) {
        let t = X.taps[base + k];
        g += t.w * mos(p + vec2<i32>(t.dx, t.dy));
      }
      g = clamp(g, b.x, b.y);
    }
    textureStore(green_out, p, d, vec4<f32>(g, 0.0, 0.0, 0.0));
  }
}

// Bước 3: R/B = green + chênh màu trung bình có trọng số trong 5×5, ưu tiên gần đường hướng d.
@compute @workgroup_size(16, 16, 1)
fn mk_rb_dirs(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let c = cfa_color(p);
  for (var d = 0u; d < A.n_dirs; d++) {
    let u = dir_vec(d);
    let norm = f32(dot(u, u));
    // [0] = R, [1] = B
    var sum = vec2<f32>(0.0);
    var wsum = vec2<f32>(0.0);
    for (var oy = -2; oy <= 2; oy++) {
      for (var ox = -2; ox <= 2; ox++) {
        let o = vec2<i32>(ox, oy);
        let cq = cfa_color(p + o);
        if cq == 1u || cq == c { continue; }
        let proj = f32(dot(o, u));
        let along = proj * proj / norm;
        let perp = f32(dot(o, o)) - along;
        let w = 1.0 / (along + 4.0 * perp);
        sum[cq / 2u] += w * (mos(p + o) - textureLoad(green, at(p + o), d, 0).x);
        wsum[cq / 2u] += w;
      }
    }
    let g = textureLoad(green, p, d, 0).x;
    // Σw ≥ 1/32 với X-Trans hợp lệ nên ε không đổi kết quả; kênh có sẵn trong mosaic giữ nguyên.
    var rb = g + sum / max(wsum, vec2<f32>(A.eps));
    if c != 1u { rb[c / 2u] = mos(p); }
    textureStore(dirs_out, p, d, vec4<f32>(rb.x, g, rb.y, 0.0));
  }
}

// cbrt lẻ: pow + một bước Newton, vì pow lệch giữa các driver.
fn cbrt3(x: vec3<f32>) -> vec3<f32> {
  let a = max(abs(x), vec3<f32>(1e-20));
  let y = pow(a, vec3<f32>(1.0 / 3.0));
  return sign(x) * (y - (y * y * y - a) / (3.0 * y * y));
}

fn lab_like(p: vec2<i32>, d: u32) -> vec3<f32> {
  let v = textureLoad(dirs, at(p), d, 0).rgb;
  let c = cbrt3(v);
  let l = cbrt3(vec3<f32>(0.25 * v.r + 0.5 * v.g + 0.25 * v.b)).x;
  return vec3<f32>(l, c.r - c.g, c.b - c.g);
}

// Bước 5a: đạo hàm D_d và cờ `D_d ≤ homog_k · min_e D_e`.
@compute @workgroup_size(16, 16, 1)
fn mk_deriv(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var deriv : array<f32, 8>;
  var dmin = 1e30;
  for (var d = 0u; d < A.n_dirs; d++) {
    let gx = 0.5 * (lab_like(p + vec2<i32>(1, 0), d) - lab_like(p - vec2<i32>(1, 0), d));
    let gy = 0.5 * (lab_like(p + vec2<i32>(0, 1), d) - lab_like(p - vec2<i32>(0, 1), d));
    deriv[d] = dot(gx, gx) + dot(gy, gy);
    dmin = min(dmin, deriv[d]);
  }
  var f = 0u;
  for (var d = 0u; d < A.n_dirs; d++) {
    f |= select(0u, 1u, deriv[d] <= A.homog_k * dmin) << (4u * d);
  }
  textureStore(flags_out, p, vec4<u32>(f, 0u, 0u, 0u));
}

// Bước 5b: đếm cờ trong 3×3; mỗi nibble ≤ 9 nên cộng cả từ không tràn sang hướng khác.
@compute @workgroup_size(16, 16, 1)
fn mk_homog(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var h = 0u;
  for (var oy = -1; oy <= 1; oy++) {
    for (var ox = -1; ox <= 1; ox++) {
      h += textureLoad(flags, at(p + vec2<i32>(ox, oy)), 0).x;
    }
  }
  textureStore(homog_out, p, vec4<u32>(h, 0u, 0u, 0u));
}

// Bước 6: tổng 5×5, trung bình các hướng ≥ select_frac · max.
@compute @workgroup_size(16, 16, 1)
fn mk_select(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  // Hướng chẵn/lẻ ở hai từ, mỗi hướng một byte (≤ 225).
  var hs = vec2<u32>(0u);
  for (var oy = -2; oy <= 2; oy++) {
    for (var ox = -2; ox <= 2; ox++) {
      let h = textureLoad(homog, at(p + vec2<i32>(ox, oy)), 0).x;
      hs += vec2<u32>(h, h >> 4u) & vec2<u32>(0x0f0f0f0fu);
    }
  }
  var best = 0u;
  for (var d = 0u; d < A.n_dirs; d++) {
    best = max(best, (hs[d % 2u] >> (8u * (d / 2u))) & 0xffu);
  }
  var acc = vec3<f32>(0.0);
  var cnt = 0.0;
  for (var d = 0u; d < A.n_dirs; d++) {
    let s = (hs[d % 2u] >> (8u * (d / 2u))) & 0xffu;
    if f32(s) >= A.select_frac * f32(best) {
      acc += textureLoad(dirs, p, d, 0).rgb;
      cnt += 1.0;
    }
  }
  textureStore(rgb_out, p, vec4<f32>(acc / cnt, 0.0));
}
