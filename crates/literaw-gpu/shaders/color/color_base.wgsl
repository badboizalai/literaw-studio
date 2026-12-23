// N05+N06 (SPEC-P04 plan §3.3–3.5, §4): camera-native → ×wb_mul → cam_to_work → nén gamut
// → (HAS_DCP) HSM/LookTable → working.
// Ghép sau color/common.wgsl. Cùng công thức với `color_base_px` (literaw-core) và
// `DcpTables::apply` (literaw-color).

@group(0) @binding(0) var<uniform> CB : ColorBaseParams;
@group(0) @binding(1) var src : texture_2d<f32>;
@group(0) @binding(2) var dst : texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var<storage, read> hsm : array<vec4<f32>>; // [HSM1 | HSM2 | Look], (ΔH°, S, V, 0)

override HAS_DCP : bool = false;

const F16_MAX = 65504.0;
// Dưới mức này coi là đen: GPU làm tròn số subnormal về 0 nên `d / v` có thể thành 0/0.
const HSV_MIN_V = 1e-30;

// `a` = kênh lớn nhất, > 0. So sánh ở dạng nhân để không chia cho `a` bị GPU làm tròn về 0.
fn compress_channel(c: f32, a: f32) -> f32 {
  let r = a - c;
  if (r <= CB.gc_t * a) {
    return c;
  }
  if (r >= CB.gc_l * a) {
    return 0.0; // d ≥ L: kẹp có chủ đích (plan §3.4)
  }
  let x = max(r / a - CB.gc_t, 0.0);
  let d = CB.gc_t + x / pow(1.0 + pow(x / CB.gc_s, CB.gc_p), 1.0 / CB.gc_p);
  return max(c, a - min(d, 1.0) * a);
}

fn gamut_compress(c: vec3<f32>) -> vec3<f32> {
  let a = max(c.r, max(c.g, c.b));
  if (a <= 0.0) {
    return vec3<f32>(0.0);
  }
  return vec3<f32>(compress_channel(c.r, a), compress_channel(c.g, a), compress_channel(c.b, a));
}

fn wrap6(h: f32) -> f32 {
  return h - 6.0 * floor(h / 6.0);
}

// Hue ∈ [0, 6); cần max(c) > 0. Kênh âm cho s > 1.
fn rgb_to_hsv(c: vec3<f32>) -> vec3<f32> {
  let v = max(c.r, max(c.g, c.b));
  let d = v - min(c.r, min(c.g, c.b));
  if (d <= 0.0) {
    return vec3<f32>(0.0, 0.0, v);
  }
  var h = 4.0 + (c.r - c.g) / d;
  if (v == c.r) {
    h = (c.g - c.b) / d;
  } else if (v == c.g) {
    h = 2.0 + (c.b - c.r) / d;
  }
  return vec3<f32>(wrap6(h), d / v, v);
}

fn hsv_to_rgb(c: vec3<f32>) -> vec3<f32> {
  let n = vec3<f32>(5.0, 3.0, 1.0) + c.x;
  let k = n - 6.0 * floor(n / 6.0);
  return c.z - c.z * c.y * clamp(min(k, 4.0 - k), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn srgb_oetf(v: f32) -> f32 {
  if (v <= 0.0031308) {
    return 12.92 * v;
  }
  return 1.055 * pow(v, 1.0 / 2.4) - 0.055;
}

// Tam tuyến tính, hue quấn vòng, S và V kẹp. Thứ tự bảng: V ngoài cùng, rồi H, rồi S.
fn hsm_lookup(h: f32, s: f32, v: f32, base: u32, dims: vec4<u32>) -> vec3<f32> {
  var vi = v;
  if (dims.w == 1u) {
    vi = srgb_oetf(v);
  }
  let last = dims.yz - 1u;
  let fh = h * f32(dims.x) / 6.0;
  let f = clamp(vec2<f32>(s, vi), vec2<f32>(0.0), vec2<f32>(1.0)) * vec2<f32>(last);
  let h0 = u32(fh) % dims.x;
  let h1 = (h0 + 1u) % dims.x;
  let lo = vec2<u32>(f);
  let hi = min(lo + 1u, last);
  let t = fract(f);
  var planes : array<vec3<f32>, 2>;
  for (var i = 0u; i < 2u; i++) {
    let p = base + select(lo.y, hi.y, i == 1u) * dims.x * dims.y;
    let r0 = p + h0 * dims.y;
    let r1 = p + h1 * dims.y;
    let a = mix(hsm[r0 + lo.x].xyz, hsm[r0 + hi.x].xyz, t.x);
    let b = mix(hsm[r1 + lo.x].xyz, hsm[r1 + hi.x].xyz, t.x);
    planes[i] = mix(a, b, fract(fh));
  }
  return mix(planes[0], planes[1], t.y);
}

fn hsv_adjust(c: vec3<f32>, e: vec3<f32>) -> vec3<f32> {
  return vec3<f32>(
    wrap6(c.x + e.x / 60.0),
    clamp(c.y * e.y, 0.0, 1.0),
    clamp(c.z * e.z, 0.0, F16_MAX),
  );
}

fn dcp_apply(c: vec3<f32>) -> vec3<f32> {
  let pp = CB.work_to_prophoto * c;
  if (max(pp.r, max(pp.g, pp.b)) <= HSV_MIN_V) {
    return c;
  }
  var hsv = rgb_to_hsv(pp);
  var look_base = 0u;
  if ((CB.flags & 1u) != 0u) {
    let len = CB.hsm_dims.x * CB.hsm_dims.y * CB.hsm_dims.z;
    var e = hsm_lookup(hsv.x, hsv.y, hsv.z, 0u, CB.hsm_dims);
    look_base = len;
    if ((CB.flags & 2u) != 0u) {
      e = mix(hsm_lookup(hsv.x, hsv.y, hsv.z, len, CB.hsm_dims), e, CB.hsm_blend);
      look_base = 2u * len;
    }
    hsv = hsv_adjust(hsv, e);
  }
  if ((CB.flags & 4u) != 0u) {
    hsv = hsv_adjust(hsv, hsm_lookup(hsv.x, hsv.y, hsv.z, look_base, CB.look_dims));
  }
  let d = CB.prophoto_to_work * hsv_to_rgb(hsv);
  return clamp(c + CB.intensity * (d - c), vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
}

@compute @workgroup_size(16, 16, 1)
fn color_base(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  let cam = clamp(textureLoad(src, id.xy, 0).rgb, vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
  var work = gamut_compress(CB.cam_to_work * (cam * CB.wb_mul.rgb));
  if (HAS_DCP) {
    work = dcp_apply(min(work, vec3<f32>(F16_MAX)));
  }
  let lit = clamp(work * CB.exposure_gain, vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
  textureStore(dst, id.xy, vec4<f32>(lit, 1.0));
}
