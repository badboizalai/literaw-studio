// SPEC-P12 T-P12-10 — N19 output sharpening trên GPU (REQ-P12-14, plan §2.4, DEC-020, DEC-037).
// Ghép sau color/oklab.wgsl và color/transfer.wgsl.
// Tham chiếu CPU f64: `literaw_core::nodes::output_sharpen::OutputSharpenResolved`.
//
// 3 pass:
//   1. extract_f / extract_u16 : encoded RGB đích → Oklab (L, a, b)
//   2. blur_h                  : Gauss 1D ngang trên L (bán kính ⌈3σ⌉, kẹp biên)
//   3. apply_u8 / apply_u16 / apply_f32 : Gauss 1D dọc + kẹp overshoot 3×3 + ngưỡng nhiễu mềm +
//      mask da tùy chọn (1 − 0,7·w_da) → Oklab→RGB→OETF→lượng tử hóa.

struct OutputSharpenParams {              // offset  size
  target_to_lms   : mat3x3<f32>,          //   0      48  linear target RGB → LMS (cột-major)
  lms_to_target   : mat3x3<f32>,          //  48      48  LMS → linear target RGB (cột-major)
  sigma           : f32,                  //  96       4  σ Gauss (px đầu ra)
  amount          : f32,                  // 100       4  lực USM k
  threshold       : f32,                  // 104       4  ngưỡng nhiễu mềm t = 0,004
  overshoot       : f32,                  // 108       4  giới hạn overshoot Oklab L = 0,024
  skin_reduce     : f32,                  // 112       4  0,7 khi bật skin_protect, ngược lại 0
  gamma           : f32,                  // 116       4  563/256 cho AdobeRGB, 2,4 cho Rec.2020
  transfer        : u32,                  // 120       4  1 sRGB/P3 | 2 AdobeRGB | 3 Rec.2020
  radius_px       : u32,                  // 124       4  ⌈3σ⌉
  has_skin_mask   : u32,                  // 128       4  0 | 1
  out_bits        : u32,                  // 132       4  8 | 16 | 32
  roi_origin_x    : u32,                  // 136       4  toạ độ toàn ảnh X của góc tile
  roi_origin_y    : u32,                  // 140       4  toạ độ toàn ảnh Y của góc tile
  full_out_w      : u32,                  // 144       4  chiều rộng ảnh xuất đầy đủ
  full_out_h      : u32,                  // 148       4  chiều cao ảnh xuất đầy đủ
  _pad0           : u32,                  // 152       4
  _pad1           : u32,                  // 156       4
}                                         // size 160

@group(0) @binding(0) var<uniform> P : OutputSharpenParams;
@group(0) @binding(1) var src_f : texture_2d<f32>;
@group(0) @binding(2) var src_u16 : texture_2d<u32>;
@group(0) @binding(3) var lab_src : texture_2d<f32>;
@group(0) @binding(4) var blur_h_src : texture_2d<f32>;
@group(0) @binding(5) var skin_mask : texture_2d<f32>;
@group(0) @binding(6) var lab_dst : texture_storage_2d<rgba32float, write>;
@group(0) @binding(7) var blur_dst : texture_storage_2d<r32float, write>;
@group(0) @binding(8) var dst8 : texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(9) var dst16 : texture_storage_2d<rgba16uint, write>;
@group(0) @binding(10) var dst32 : texture_storage_2d<rgba32float, write>;

fn finite3(v: vec3<f32>) -> vec3<f32> {
  return select(vec3<f32>(0.0), v, (v == v) & (abs(v) <= vec3<f32>(3.4028235e38)));
}

fn decode_target(e: vec3<f32>) -> vec3<f32> {
  let c = clamp(finite3(e), vec3<f32>(0.0), vec3<f32>(1.0));
  switch (P.transfer) {
    case 1u: { return srgb_eotf(c); }
    case 2u: { return pow(c, vec3<f32>(P.gamma)); }
    case 3u: { return pow(c, vec3<f32>(2.4)); }
    default: { return c; }
  }
}

fn encode_target(l: vec3<f32>) -> vec3<f32> {
  let c = clamp(finite3(l), vec3<f32>(0.0), vec3<f32>(1.0));
  switch (P.transfer) {
    case 1u: { return srgb_oetf(c); }
    case 2u: { return gamma_oetf(c, P.gamma); }
    case 3u: { return gamma_oetf(c, 2.4); }
    default: { return c; }
  }
}

fn gauss_weight(offset: i32) -> f32 {
  let t = f32(offset) / P.sigma;
  return exp(-0.5 * t * t);
}

fn sample_skin_weight(local_pos: vec2<u32>) -> f32 {
  if (P.has_skin_mask == 0u || P.skin_reduce <= 0.0) {
    return 0.0;
  }
  let mdim = textureDimensions(skin_mask);
  if (mdim.x == 0u || mdim.y == 0u || P.full_out_w == 0u || P.full_out_h == 0u) {
    return 0.0;
  }
  let gx = f32(P.roi_origin_x + local_pos.x);
  let gy = f32(P.roi_origin_y + local_pos.y);
  let u = (gx + 0.5) / f32(P.full_out_w);
  let v = (gy + 0.5) / f32(P.full_out_h);
  let mx = clamp(u * f32(mdim.x) - 0.5, 0.0, f32(mdim.x - 1u));
  let my = clamp(v * f32(mdim.y) - 0.5, 0.0, f32(mdim.y - 1u));
  let x0 = i32(floor(mx));
  let y0 = i32(floor(my));
  let x1 = min(x0 + 1, i32(mdim.x) - 1);
  let y1 = min(y0 + 1, i32(mdim.y) - 1);
  let fx = mx - f32(x0);
  let fy = my - f32(y0);
  let w00 = textureLoad(skin_mask, vec2<i32>(x0, y0), 0).x;
  let w10 = textureLoad(skin_mask, vec2<i32>(x1, y0), 0).x;
  let w01 = textureLoad(skin_mask, vec2<i32>(x0, y1), 0).x;
  let w11 = textureLoad(skin_mask, vec2<i32>(x1, y1), 0).x;
  let top = w00 + (w10 - w00) * fx;
  let bot = w01 + (w11 - w01) * fx;
  return clamp(top + (bot - top) * fy, 0.0, 1.0);
}

// Trả về `(changed, encoded_rgb)`. Khi `changed == false`, caller giữ nguyên pixel gốc.
struct SharpenResult {
  changed: bool,
  rgb: vec3<f32>,
}

fn compute_sharpened(pos: vec2<u32>, dims: vec2<u32>) -> SharpenResult {
  let lab = textureLoad(lab_src, vec2<i32>(pos), 0).xyz;
  let r = i32(P.radius_px);
  let max_y = i32(dims.y) - 1;
  var acc = 0.0;
  var wsum = 0.0;
  for (var o = -r; o <= r; o++) {
    let sy = clamp(i32(pos.y) + o, 0, max_y);
    let w = gauss_weight(o);
    acc += w * textureLoad(blur_h_src, vec2<i32>(i32(pos.x), sy), 0).x;
    wsum += w;
  }
  let blur = acc / wsum;
  let d = lab.x - blur;
  let gate = smoothstep(0.5 * P.threshold, 1.5 * P.threshold, abs(d));
  let d_eff = d * gate;
  if (abs(d_eff) <= 1e-7) {
    return SharpenResult(false, vec3<f32>(0.0));
  }

  let max_x = i32(dims.x) - 1;
  var l_min = lab.x;
  var l_max = lab.x;
  for (var dy = -1; dy <= 1; dy++) {
    let sy = clamp(i32(pos.y) + dy, 0, max_y);
    for (var dx = -1; dx <= 1; dx++) {
      let sx = clamp(i32(pos.x) + dx, 0, max_x);
      let lv = textureLoad(lab_src, vec2<i32>(sx, sy), 0).x;
      l_min = min(l_min, lv);
      l_max = max(l_max, lv);
    }
  }

  let lo_bound = max(0.0, l_min - P.overshoot);
  let hi_bound = min(1.0, l_max + P.overshoot);
  let full_l = clamp(lab.x + P.amount * d_eff, lo_bound, hi_bound);
  let w_skin = sample_skin_weight(pos);
  let skin_factor = 1.0 - P.skin_reduce * w_skin;
  let l_out = clamp(lab.x + skin_factor * (full_l - lab.x), 0.0, 1.0);
  if (abs(l_out - lab.x) <= 1e-7) {
    return SharpenResult(false, vec3<f32>(0.0));
  }

  let linear = clamp(
    linear_from_oklab(vec3<f32>(l_out, lab.yz), OKLAB_M2_INV, P.lms_to_target),
    vec3<f32>(0.0),
    vec3<f32>(1.0),
  );
  return SharpenResult(true, encode_target(linear));
}

@compute @workgroup_size(16, 16, 1)
fn extract_f(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(src_f);
  if (any(id.xy >= dims)) {
    return;
  }
  let linear = decode_target(textureLoad(src_f, vec2<i32>(id.xy), 0).rgb);
  let lab = oklab_from_linear(linear, P.target_to_lms, OKLAB_M2);
  textureStore(lab_dst, id.xy, vec4<f32>(lab, 1.0));
}

@compute @workgroup_size(16, 16, 1)
fn extract_u16(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(src_u16);
  if (any(id.xy >= dims)) {
    return;
  }
  let raw = textureLoad(src_u16, vec2<i32>(id.xy), 0).rgb;
  let linear = decode_target(vec3<f32>(raw) / 65535.0);
  let lab = oklab_from_linear(linear, P.target_to_lms, OKLAB_M2);
  textureStore(lab_dst, id.xy, vec4<f32>(lab, 1.0));
}

@compute @workgroup_size(16, 16, 1)
fn blur_h(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(lab_src);
  if (any(id.xy >= dims)) {
    return;
  }
  let r = i32(P.radius_px);
  let max_x = i32(dims.x) - 1;
  var acc = 0.0;
  var wsum = 0.0;
  for (var o = -r; o <= r; o++) {
    let sx = clamp(i32(id.x) + o, 0, max_x);
    let w = gauss_weight(o);
    acc += w * textureLoad(lab_src, vec2<i32>(sx, i32(id.y)), 0).x;
    wsum += w;
  }
  textureStore(blur_dst, id.xy, vec4<f32>(acc / wsum, 0.0, 0.0, 0.0));
}

@compute @workgroup_size(16, 16, 1)
fn apply_u8(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(src_f);
  if (any(id.xy >= dims)) {
    return;
  }
  let res = compute_sharpened(id.xy, dims);
  if (!res.changed) {
    let orig = textureLoad(src_f, vec2<i32>(id.xy), 0);
    textureStore(dst8, id.xy, vec4<f32>(orig.rgb, 1.0));
    return;
  }
  let q = clamp(floor(res.rgb * 255.0 + 0.5), vec3<f32>(0.0), vec3<f32>(255.0));
  textureStore(dst8, id.xy, vec4<f32>(q / 255.0, 1.0));
}

@compute @workgroup_size(16, 16, 1)
fn apply_u16(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(src_u16);
  if (any(id.xy >= dims)) {
    return;
  }
  let res = compute_sharpened(id.xy, dims);
  if (!res.changed) {
    let orig = textureLoad(src_u16, vec2<i32>(id.xy), 0);
    textureStore(dst16, id.xy, vec4<u32>(orig.rgb, 65535u));
    return;
  }
  let q = clamp(floor(res.rgb * 65535.0 + 0.5), vec3<f32>(0.0), vec3<f32>(65535.0));
  textureStore(dst16, id.xy, vec4<u32>(vec3<u32>(q), 65535u));
}

@compute @workgroup_size(16, 16, 1)
fn apply_f32(@builtin(global_invocation_id) id : vec3<u32>) {
  let dims = textureDimensions(src_f);
  if (any(id.xy >= dims)) {
    return;
  }
  let res = compute_sharpened(id.xy, dims);
  if (!res.changed) {
    let orig = textureLoad(src_f, vec2<i32>(id.xy), 0);
    textureStore(dst32, id.xy, vec4<f32>(finite3(orig.rgb), 1.0));
    return;
  }
  textureStore(dst32, id.xy, vec4<f32>(clamp(res.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
