// SPEC-P03 T-P03-08 — RCD Bayer (REQ-P03-03, plan §3.2). Ghép sau `demosaic/common.wgsl`.
// Tham chiếu CPU: `literaw_core::nodes::demosaic::rcd::rcd_cpu` (cùng công thức, cùng thứ tự cộng).
// Clean-room: cài đặt chỉ từ plan §3.2 và tham chiếu CPU; không đọc mã GPL.
// Thứ tự pass: `rcd_vh` → `rcd_lpf` → `rcd_green` → `rcd_pq` → `rcd_rb_at_rb` → `rcd_rb_at_g`.
// Mỗi pass đọc texture của pass trước và chỉ ghi write-only nên không cần `rgba32float` read_write
// (ngoài WebGPU core) như chú thích của contract, và không có tranh chấp đọc/ghi khi lấy lân cận.

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(1) var<uniform> A : AlgoParams;
@group(0) @binding(2) var m : texture_2d<f32>;

// Kết quả tạm: binding là input ở pass sau, output ở pass sinh ra nó. `vh` và `pq` lưu giá trị trước
// tinh chỉnh; pass đọc tự tinh chỉnh (`refined_*`). `low` chỉ sống tới `rcd_green` nên `pq` dùng lại
// đúng texture đó.
@group(0) @binding(3) var vh : texture_2d<f32>;
@group(0) @binding(3) var vh_out : texture_storage_2d<r32float, write>;
@group(0) @binding(4) var low : texture_2d<f32>;
@group(0) @binding(4) var low_out : texture_storage_2d<r32float, write>;
@group(0) @binding(4) var pq : texture_2d<f32>;
@group(0) @binding(4) var pq_out : texture_storage_2d<r32float, write>;
@group(0) @binding(5) var green : texture_2d<f32>;
@group(0) @binding(5) var green_out : texture_storage_2d<r32float, write>;
// Màu còn lại tại R/B (B tại R, R tại B); 0 tại G.
@group(0) @binding(6) var other : texture_2d<f32>;
@group(0) @binding(6) var other_out : texture_storage_2d<r32float, write>;
@group(0) @binding(7) var rgb_out : texture_storage_2d<rgba32float, write>;

const N = vec2<i32>(0, -1);
const S = vec2<i32>(0, 1);
const E = vec2<i32>(1, 0);
const W = vec2<i32>(-1, 0);
const NW = vec2<i32>(-1, -1);
const SE = vec2<i32>(1, 1);
const NE = vec2<i32>(1, -1);
const SW = vec2<i32>(-1, 1);

// Ra ngoài tile thì kẹp, như `Grid::idx` của CPU.
fn at(p: vec2<i32>) -> vec2<i32> {
  return clamp(p, vec2<i32>(0), vec2<i32>(U.tile_size) - 1);
}

fn mos(p: vec2<i32>) -> f32 {
  return textureLoad(m, at(p), 0).x;
}

// Tổng 3 mẫu gradient bình phương (bậc 1 + ¼ bậc 2) dọc hướng d.
fn energy(p: vec2<i32>, d: vec2<i32>) -> f32 {
  var e = 0.0;
  for (var k = -1; k <= 1; k++) {
    let q = p + k * d;
    let first = mos(q - d) - mos(q + d);
    let second = 2.0 * mos(q) - mos(q - 2 * d) - mos(q + 2 * d);
    e += first * first + 0.25 * second * second;
  }
  return e;
}

fn directional_ratio(p: vec2<i32>, a: vec2<i32>, b: vec2<i32>) -> f32 {
  let ea = energy(p, a);
  let eb = energy(p, b);
  return ea / (ea + eb + A.eps);
}

// Lấy trung bình 4 lân cận nếu nó dứt khoát hơn (xa ½ hơn) giá trị tại chỗ.
fn refine(own: f32, near: vec4<f32>) -> f32 {
  let mean = (near.x + near.y + near.z + near.w) / 4.0;
  return select(own, mean, abs(mean - 0.5) > abs(own - 0.5));
}

fn load_vh(p: vec2<i32>) -> f32 {
  return textureLoad(vh, at(p), 0).x;
}

fn load_pq(p: vec2<i32>) -> f32 {
  return textureLoad(pq, at(p), 0).x;
}

// Chỉ gọi tại p ∈ {R, B}.
fn refined_vh(p: vec2<i32>) -> f32 {
  return refine(load_vh(p), vec4<f32>(load_vh(p + N), load_vh(p + S), load_vh(p + E), load_vh(p + W)));
}

fn refined_pq(p: vec2<i32>) -> f32 {
  return refine(load_pq(p), vec4<f32>(load_pq(p + NW), load_pq(p + SE), load_pq(p + NE), load_pq(p + SW)));
}

// Trung bình ước lượng `est` = (phía +d, phía −d), w_δ = 1/(ε + |m(p) − m(p+2δ)| + |m(p+δ) − m(p−δ)|).
fn weighted_pair(p: vec2<i32>, d: vec2<i32>, est: vec2<f32>) -> f32 {
  let c = mos(p);
  let across = abs(mos(p + d) - mos(p - d));
  let w0 = 1.0 / (A.eps + abs(c - mos(p + 2 * d)) + across);
  let w1 = 1.0 / (A.eps + abs(c - mos(p - 2 * d)) + across);
  return (w0 * est.x + w1 * est.y) / (w0 + w1);
}

// Bước 1: d = V/(V+H+ε), trước tinh chỉnh.
@compute @workgroup_size(16, 16, 1)
fn rcd_vh(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  textureStore(vh_out, p, vec4<f32>(directional_ratio(p, S, E), 0.0, 0.0, 0.0));
}

// Bước 2: lọc thông thấp trộn kênh.
@compute @workgroup_size(16, 16, 1)
fn rcd_lpf(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let axial = mos(p + N) + mos(p + S) + mos(p + E) + mos(p + W);
  let diagonal = mos(p + NW) + mos(p + NE) + mos(p + SW) + mos(p + SE);
  let l = (4.0 * mos(p) + 2.0 * axial + diagonal) / 16.0;
  textureStore(low_out, p, vec4<f32>(l, 0.0, 0.0, 0.0));
}

// Bước 3: ước lượng green từ phía k, hiệu chỉnh theo tỉ lệ thông thấp.
fn green_est(p: vec2<i32>, k: vec2<i32>, l: f32) -> f32 {
  let l2 = textureLoad(low, at(p + 2 * k), 0).x;
  return mos(p + k) * 2.0 * l / (l + l2 + A.eps);
}

@compute @workgroup_size(16, 16, 1)
fn rcd_green(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var g = mos(p);
  if cfa_color(p) != 1u {
    let l = textureLoad(low, p, 0).x;
    let v = weighted_pair(p, N, vec2<f32>(green_est(p, N, l), green_est(p, S, l)));
    let h = weighted_pair(p, E, vec2<f32>(green_est(p, E, l), green_est(p, W, l)));
    let d = refined_vh(p);
    let near = vec4<f32>(mos(p + N), mos(p + S), mos(p + E), mos(p + W));
    let lo = min(min(near.x, near.y), min(near.z, near.w));
    let hi = max(max(near.x, near.y), max(near.z, near.w));
    // Biên kẹp = 25% của (max − min) bốn green lân cận.
    let margin = A.green_clamp * (hi - lo);
    g = clamp((1.0 - d) * v + d * h, lo - margin, hi + margin);
  }
  textureStore(green_out, p, vec4<f32>(g, 0.0, 0.0, 0.0));
}

// Bước 4: q = P/(P+Q+ε), trước tinh chỉnh. Chỉ cần tại R/B (lân cận chéo của R/B cũng là R/B).
@compute @workgroup_size(16, 16, 1)
fn rcd_pq(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var q = 0.0;
  if cfa_color(p) != 1u { q = directional_ratio(p, SE, SW); }
  textureStore(pq_out, p, vec4<f32>(q, 0.0, 0.0, 0.0));
}

fn load_green(p: vec2<i32>) -> f32 {
  return textureLoad(green, at(p), 0).x;
}

// Chênh màu G − C tại R/B, C là màu mosaic tại p.
fn own_diff(p: vec2<i32>) -> f32 {
  return load_green(p) - mos(p);
}

// Bước 5: R tại B / B tại R từ chênh màu theo hai đường chéo.
@compute @workgroup_size(16, 16, 1)
fn rcd_rb_at_rb(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var v = 0.0;
  if cfa_color(p) != 1u {
    let a = weighted_pair(p, NW, vec2<f32>(own_diff(p + NW), own_diff(p + SE)));
    let b = weighted_pair(p, NE, vec2<f32>(own_diff(p + NE), own_diff(p + SW)));
    let q = refined_pq(p);
    v = load_green(p) - ((1.0 - q) * a + q * b);
  }
  textureStore(other_out, p, vec4<f32>(v, 0.0, 0.0, 0.0));
}

// (R, G, B) tại p ∈ {R, B}.
fn rgb_at_rb(p: vec2<i32>) -> vec3<f32> {
  let own = mos(p);
  let rest = textureLoad(other, at(p), 0).x;
  let g = load_green(p);
  return select(vec3<f32>(rest, g, own), vec3<f32>(own, g, rest), cfa_color(p) == 0u);
}

// (G − R, G − B) tại p ∈ {R, B}.
fn chroma(p: vec2<i32>) -> vec2<f32> {
  let c = rgb_at_rb(p);
  return c.gg - c.rb;
}

// Bước 6: R/B tại G, trung bình chênh màu theo trục; kẹp âm.
@compute @workgroup_size(16, 16, 1)
fn rcd_rb_at_g(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var rgb : vec3<f32>;
  if cfa_color(p) == 1u {
    let d = (refined_vh(p + N) + refined_vh(p + S) + refined_vh(p + E) + refined_vh(p + W)) / 4.0;
    let v = chroma(p + N) + chroma(p + S);
    let h = chroma(p + E) + chroma(p + W);
    let g = load_green(p);
    let rb = g - ((1.0 - d) * 0.5 * v + d * 0.5 * h);
    rgb = vec3<f32>(rb.x, g, rb.y);
  } else {
    rgb = rgb_at_rb(p);
  }
  textureStore(rgb_out, p, vec4<f32>(max(rgb, vec3<f32>(0.0)), 0.0));
}
