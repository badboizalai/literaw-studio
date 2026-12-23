// N18 (SPEC-P04 plan §3.8): working → DRT v1 → gamut map Oklab → OETF hoặc LUT ICC → lượng tử hóa.
// Ghép sau color/{common,oklab,transfer,lut3d,bluenoise}.wgsl. Cùng công thức với
// `OutputTransform` (literaw-core) và `GamutMap` (literaw-color).

struct OutputParams {                    // offset size
  work_to_target   : mat3x3<f32>,        //   0    48  Rec.2020 display-linear → đích tuyến tính
  work_to_lms      : mat3x3<f32>,        //  48    48  Oklab M1'
  lms_to_work      : mat3x3<f32>,        //  96    48
  oklab_m2         : mat3x3<f32>,        // 144    48
  oklab_m2_inv     : mat3x3<f32>,        // 192    48
  transfer         : u32,                // 240     4  0 linear | 1 sRGB | 2 gamma | 3 γ2.4 | 4 LUT ICC
  gamma            : f32,                // 244     4  563/256 cho AdobeRGB-compatible
  knee             : f32,                // 248     4  0.99
  search_iters     : u32,                // 252     4  8
  out_bits         : u32,                // 256     4  8 | 16 | 32 (chọn entry point)
  dither           : u32,                // 260     4  0 | 1
  lut_size         : u32,                // 264     4  65 khi transfer = 4
  roi_origin_x     : u32,                // 268     4  toạ độ toàn ảnh của pixel (0, 0)
  roi_origin_y     : u32,                // 272     4
  _pad0            : u32,                // 276
  _pad1            : u32,                // 280
  _pad2            : u32,                // 284
}                                        // size 288

@group(0) @binding(0) var<uniform> DRT : DrtParams;
@group(0) @binding(1) var<uniform> OP : OutputParams;
@group(0) @binding(2) var src : texture_2d<f32>;
@group(0) @binding(3) var bn : texture_2d<f32>;
@group(0) @binding(4) var lut : texture_3d<f32>;
@group(0) @binding(5) var dst8 : texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(6) var dst16 : texture_storage_2d<rgba16uint, write>;
@group(0) @binding(7) var dst32 : texture_storage_2d<rgba32float, write>;

const GAMUT_EPS = 1e-6;

fn oklab_from_work(c: vec3<f32>) -> vec3<f32> {
  return oklab_from_linear(c, OP.work_to_lms, OP.oklab_m2);
}

// Đích tuyến tính của `lab` với chroma nhân `r`.
fn target_at(lab: vec3<f32>, r: f32) -> vec3<f32> {
  let c = vec3<f32>(lab.x, lab.yz * r);
  return OP.work_to_target * linear_from_oklab(c, OP.oklab_m2_inv, OP.lms_to_work);
}

fn gamut_margin(t: vec3<f32>) -> f32 {
  let d = min(t, 1.0 - t);
  return min(d.x, min(d.y, d.z)) + GAMUT_EPS;
}

// Rec.2020 display-linear → đích tuyến tính trong [0, 1].
fn gamut_map(y: vec3<f32>) -> vec3<f32> {
  let t = OP.work_to_target * y;
  let in_target = clamp(t, vec3<f32>(0.0), vec3<f32>(1.0));
  let lab = oklab_from_work(y);
  let m_t = gamut_margin(t);
  // r = C'/C. Màu trong gamut có C_b ≥ C nên tìm trên [C, C/k], màu ngoài gamut trên [0, C].
  var lo = 0.0;
  var hi = 1.0;
  var m_lo : f32;
  var m_hi = m_t;
  if (m_t >= 0.0) {
    lo = 1.0;
    hi = 1.0 / OP.knee;
    m_lo = m_t;
    m_hi = gamut_margin(target_at(lab, hi));
    if (m_hi >= 0.0) {
      return in_target; // C ≤ k·C_b
    }
  } else {
    m_lo = gamut_margin(target_at(lab, 0.0));
  }
  for (var i = 0u; i < OP.search_iters; i++) {
    let mid = 0.5 * (lo + hi);
    let m = gamut_margin(target_at(lab, mid));
    if (m >= 0.0) {
      lo = mid;
      m_lo = m;
    } else {
      hi = mid;
      m_hi = m;
    }
  }
  m_lo = max(m_lo, 0.0);
  let cb = lo + (hi - lo) * m_lo / (m_lo - m_hi);
  let k = OP.knee;
  if (k * cb >= 1.0) {
    return in_target;
  }
  let width = max((1.0 - k) * cb, 1e-6);
  // tanh của một số backend tràn khi đối số lớn; tanh(10) = 1 ở f32.
  let r = k * cb + width * tanh(min((1.0 - k * cb) / width, 10.0));
  return clamp(target_at(lab, r), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn oetf(v: vec3<f32>) -> vec3<f32> {
  switch (OP.transfer) {
    case 1u: { return srgb_oetf(v); }
    case 2u: { return gamma_oetf(v, OP.gamma); }
    case 3u: { return gamma_oetf(v, 2.4); }
    case 4u: { return lut3d_tetra(lut, srgb_oetf(v), OP.lut_size); }
    default: { return v; }
  }
}

fn encoded(p: vec2<u32>) -> vec3<f32> {
  return oetf(gamut_map(drt_forward(textureLoad(src, p, 0).rgb, DRT)));
}

@compute @workgroup_size(16, 16, 1)
fn output_u8(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  var threshold = 0.5;
  if (OP.dither != 0u) {
    threshold = blue_noise(bn, id.xy + vec2<u32>(OP.roi_origin_x, OP.roi_origin_y));
  }
  let q = clamp(floor(encoded(id.xy) * 255.0 + threshold), vec3<f32>(0.0), vec3<f32>(255.0));
  textureStore(dst8, id.xy, vec4<f32>(q / 255.0, 1.0));
}

@compute @workgroup_size(16, 16, 1)
fn output_u16(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  let q = clamp(floor(encoded(id.xy) * 65535.0 + 0.5), vec3<f32>(0.0), vec3<f32>(65535.0));
  textureStore(dst16, id.xy, vec4<u32>(vec3<u32>(q), 65535u));
}

@compute @workgroup_size(16, 16, 1)
fn output_f32(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  textureStore(dst32, id.xy, vec4<f32>(encoded(id.xy), 1.0));
}
