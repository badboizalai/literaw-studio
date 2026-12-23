// SPEC-P03 T-P03-16 — HQ-Bayer (REQ-P03-05, plan §3.3). Ghép sau `demosaic/common.wgsl`.
// Tham chiếu CPU: `literaw_core::nodes::demosaic::hq::hq_cpu` (cùng công thức, cùng thứ tự cộng).
// Clean-room: cài đặt chỉ từ plan §3.3 và tham chiếu CPU; không đọc mã GPL.
// Thứ tự pass: `hq_green_hv` → `hq_decide` → `hq_rb` → `hq_refine_green` → `hq_refine` →
// `median_chroma` (falsecolor.wgsl) → `hq_clamp`.

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(1) var<uniform> A : AlgoParams;
@group(0) @binding(2) var m : texture_2d<f32>;

// Kết quả tạm: binding là input ở pass sau, output ở pass sinh ra nó. `green_hv` (green theo H, V)
// chỉ sống tới `hq_rb` nên `refined` (green đã tinh chỉnh, màu còn lại tại R/B) dùng lại texture đó.
@group(0) @binding(3) var green_hv : texture_2d<f32>;
@group(0) @binding(3) var green_hv_out : texture_storage_2d<rg32float, write>;
@group(0) @binding(3) var refined : texture_2d<f32>;
@group(0) @binding(3) var refined_out : texture_storage_2d<rg32float, write>;
// Trọng số hướng H ∈ {0, ½, 1} tại R/B; 0 tại G.
@group(0) @binding(4) var horiz : texture_2d<f32>;
@group(0) @binding(4) var horiz_out : texture_storage_2d<r32float, write>;
@group(0) @binding(5) var rgb : texture_2d<f32>;
@group(0) @binding(6) var rgb_out : texture_storage_2d<rgba32float, write>;

const X = vec2<i32>(1, 0);
const Y = vec2<i32>(0, 1);

// Ra ngoài tile thì kẹp, như `idx` của CPU.
fn at(p: vec2<i32>) -> vec2<i32> {
  return clamp(p, vec2<i32>(0), vec2<i32>(U.tile_size) - 1);
}

fn mos(p: vec2<i32>) -> f32 {
  return textureLoad(m, at(p), 0).x;
}

fn load_horiz(p: vec2<i32>) -> f32 {
  return textureLoad(horiz, at(p), 0).x;
}

fn load_rgb(p: vec2<i32>) -> vec3<f32> {
  return textureLoad(rgb, at(p), 0).rgb;
}

// Trộn giá trị trục H và V theo trọng số hướng k.
fn along(k: f32, h: f32, v: f32) -> f32 {
  return k * h + (1.0 - k) * v;
}

// Bước 1: green theo trục d tại R/B, FIR [−¼, ½, ½, ½, −¼].
fn fir(p: vec2<i32>, d: vec2<i32>) -> f32 {
  return 0.5 * (mos(p - d) + mos(p) + mos(p + d)) - 0.25 * (mos(p - 2 * d) + mos(p + 2 * d));
}

@compute @workgroup_size(16, 16, 1)
fn hq_green_hv(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var g = vec2<f32>(mos(p));
  if cfa_color(p) != 1u { g = vec2<f32>(fir(p, X), fir(p, Y)); }
  textureStore(green_hv_out, p, vec4<f32>(g, 0.0, 0.0));
}

// Bước 2: |Δ_x (m − Ĝ_H)|, |Δ_y (m − Ĝ_V)| của khối 8×8 + viền 2 px (12×12×8 B = 1 152 B).
var<workgroup> gradients : array<vec2<f32>, 144>;

// (m − Ĝ_H, m − Ĝ_V); bằng 0 tại G.
fn diff_hv(p: vec2<i32>) -> vec2<f32> {
  return mos(p) - textureLoad(green_hv, at(p), 0).xy;
}

@compute @workgroup_size(8, 8, 1)
fn hq_decide(
  @builtin(global_invocation_id) id: vec3<u32>,
  @builtin(local_invocation_id) lid: vec3<u32>,
  @builtin(workgroup_id) wg: vec3<u32>,
) {
  let origin = vec2<i32>(wg.xy * 8u) - 2;
  for (var i = lid.y * 8u + lid.x; i < 144u; i += 64u) {
    let q = origin + vec2<i32>(vec2<u32>(i % 12u, i / 12u));
    gradients[i] = vec2<f32>(
      abs(diff_hv(q + X).x - diff_hv(q - X).x),
      abs(diff_hv(q + Y).y - diff_hv(q - Y).y),
    );
  }
  workgroupBarrier();
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  var k = 0.0;
  if cfa_color(p) != 1u {
    var c = vec2<f32>(0.0);
    for (var v = 0u; v < 5u; v++) {
      for (var u = 0u; u < 5u; u++) {
        c += gradients[(lid.y + v) * 12u + lid.x + u];
      }
    }
    // `<=` để vùng phẳng (hai tổng bằng 0) lấy trung bình.
    if abs(c.x - c.y) <= A.decide_tau * (c.x + c.y) {
      k = 0.5;
    } else if c.x < c.y {
      k = 1.0;
    }
  }
  textureStore(horiz_out, p, vec4<f32>(k, 0.0, 0.0, 0.0));
}

// RGB tại G từ chênh màu C − G của hai lân cận theo mỗi trục.
fn fill_at_g(p: vec2<i32>, h: vec2<f32>, v: vec2<f32>) -> vec3<f32> {
  let g = mos(p);
  let ch = g + 0.5 * (h.x + h.y);
  let cv = g + 0.5 * (v.x + v.y);
  return select(vec3<f32>(cv, g, ch), vec3<f32>(ch, g, cv), cfa_color(p + X) == 0u);
}

// Green tại R/B theo hướng đã chọn.
fn chosen_green(p: vec2<i32>) -> f32 {
  let g = textureLoad(green_hv, at(p), 0).xy;
  return along(load_horiz(p), g.x, g.y);
}

fn chosen_diff(p: vec2<i32>) -> f32 {
  return mos(p) - chosen_green(p);
}

fn chosen_at_g(p: vec2<i32>) -> vec3<f32> {
  return fill_at_g(
    p,
    vec2<f32>(chosen_diff(p - X), chosen_diff(p + X)),
    vec2<f32>(chosen_diff(p - Y), chosen_diff(p + Y)),
  );
}

// (R, G, B) tại p ∈ {R, B}, c là màu mosaic tại p.
fn rgb_at_rb(c: u32, own: f32, g: f32, rest: f32) -> vec3<f32> {
  return select(vec3<f32>(rest, g, own), vec3<f32>(own, g, rest), c == 0u);
}

// Bước 3: R/B tại G, rồi màu còn lại tại R/B theo hướng đã chọn.
@compute @workgroup_size(16, 16, 1)
fn hq_rb(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let c = cfa_color(p);
  var out : vec3<f32>;
  if c == 1u {
    out = chosen_at_g(p);
  } else {
    let o = 2u - c;
    let w = chosen_at_g(p - X);
    let e = chosen_at_g(p + X);
    let n = chosen_at_g(p - Y);
    let s = chosen_at_g(p + Y);
    let h = 0.5 * ((w[o] - w.g) + (e[o] - e.g));
    let v = 0.5 * ((n[o] - n.g) + (s[o] - s.g));
    let g = chosen_green(p);
    out = rgb_at_rb(c, mos(p), g, g + along(load_horiz(p), h, v));
  }
  textureStore(rgb_out, p, vec4<f32>(out, 0.0));
}

// Bước 4a: green tại R/B: G = C + LP(G − C), LP = [⅓, ⅓, ⅓] theo hướng đã chọn.
@compute @workgroup_size(16, 16, 1)
fn hq_refine_green(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let c = cfa_color(p);
  var out = vec2<f32>(mos(p), 0.0);
  if c != 1u {
    let own = load_rgb(p);
    let w = load_rgb(p - X);
    let e = load_rgb(p + X);
    let n = load_rgb(p - Y);
    let s = load_rgb(p + Y);
    let d = own.g - own[c];
    let h = ((w.g - w[c]) + d + (e.g - e[c])) / 3.0;
    let v = ((n.g - n[c]) + d + (s.g - s[c])) / 3.0;
    out = vec2<f32>(own[c] + along(load_horiz(p), h, v), own[2u - c]);
  }
  textureStore(refined_out, p, vec4<f32>(out, 0.0, 0.0));
}

fn refined_diff(p: vec2<i32>) -> f32 {
  return mos(p) - textureLoad(refined, at(p), 0).x;
}

fn refined_at_g(p: vec2<i32>) -> vec3<f32> {
  return fill_at_g(
    p,
    vec2<f32>(refined_diff(p - X), refined_diff(p + X)),
    vec2<f32>(refined_diff(p - Y), refined_diff(p + Y)),
  );
}

// Bước 4b: R/B tại G từ green mới, rồi màu còn lại O tại R/B: O = C + LP(O − C).
@compute @workgroup_size(16, 16, 1)
fn hq_refine(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  let c = cfa_color(p);
  var out : vec3<f32>;
  if c == 1u {
    out = refined_at_g(p);
  } else {
    let o = 2u - c;
    let own = mos(p);
    let mid = textureLoad(refined, p, 0).xy;
    let w = refined_at_g(p - X);
    let e = refined_at_g(p + X);
    let n = refined_at_g(p - Y);
    let s = refined_at_g(p + Y);
    let d = mid.y - own;
    let h = ((w[o] - w[c]) + d + (e[o] - e[c])) / 3.0;
    let v = ((n[o] - n[c]) + d + (s[o] - s[c])) / 3.0;
    out = rgb_at_rb(c, own, mid.x, own + along(load_horiz(p), h, v));
  }
  textureStore(rgb_out, p, vec4<f32>(out, 0.0));
}

// Kẹp âm sau median: `median_chroma` dùng chung với Markesteijn, vốn không kẹp.
@compute @workgroup_size(16, 16, 1)
fn hq_clamp(@builtin(global_invocation_id) id: vec3<u32>) {
  if any(id.xy >= U.tile_size) { return; }
  let p = vec2<i32>(id.xy);
  textureStore(rgb_out, p, vec4<f32>(max(load_rgb(p), vec3<f32>(0.0)), 0.0));
}
