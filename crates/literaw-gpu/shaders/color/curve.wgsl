// SPEC-P06 — N09 tone curve và độ sáng cảm nhận dùng chung P07/P09 (contracts/curve_uniforms.wgsl).
// Thư viện không entry point: nối sau color/common.wgsl (DrtParams) và color/transfer.wgsl (sRGB).
// Tham chiếu CPU: literaw_color::curvespace và `lut_lookup` của literaw-core.

// Khớp CurveParamsGpu trong literaw-core/src/nodes/curve/mod.rs.
struct CurveParams {                     // offset size
  flags  : vec4<u32>,                    //   0    16  (has_curve, clamp_count_enable, lut_size = 4096, impl = 1)
  consts : vec4<f32>,                    //  16    16  (y_max, v_max, 0, 0)
}                                        // size 32

@group(1) @binding(2) var<uniform> CP : CurveParams;
@group(1) @binding(3) var<storage, read> curve_lut : array<f32, 12288>; // [R 4096][G 4096][B 4096]

// Ngoài [0, 1]: ngoại suy theo đoạn đầu/cuối (plan §2.7).
fn curve_lookup(c: u32, q: f32) -> f32 {
  let n = 4096u;
  let base = c * n;
  let scale = f32(n - 1u);
  if (q <= 0.0) {
    return curve_lut[base] + q * (curve_lut[base + 1u] - curve_lut[base]) * scale;
  }
  if (q >= 1.0) {
    let last = curve_lut[base + n - 1u];
    return last + (q - 1.0) * (last - curve_lut[base + n - 2u]) * scale;
  }
  let t = q * scale;
  let i = min(u32(t), n - 2u);
  let v = curve_lut[base + i];
  return v + (t - f32(i)) * (curve_lut[base + i + 1u] - v);
}

// Kênh NaN/±Inf tính là 0 (REQ-P06-14). So bit vì trình dịch được phép bỏ `x != x`.
fn sanitize(x: vec3<f32>) -> vec3<f32> {
  let exp_bits = vec3<u32>(0x7f800000u);
  return select(x, vec3<f32>(0.0), (bitcast<vec3<u32>>(x) & exp_bits) == exp_bits);
}

fn ext_oetf(y: vec3<f32>) -> vec3<f32> { return sign(y) * srgb_oetf(abs(y)); }
fn ext_eotf(q: vec3<f32>) -> vec3<f32> { return sign(q) * srgb_eotf(abs(q)); }

// Ψ: độ sáng cảm nhận vô hướng (SPEC-P07 L_p, SPEC-P09 N10D).
fn perceptual_luma(rgb: vec3<f32>, d: DrtParams, y_max: f32, v_max: f32) -> f32 {
  let y = clamp(dot(sanitize(rgb), vec3<f32>(0.2627, 0.6780, 0.0593)), 0.0, v_max);
  let t = drt_t(vec3<f32>(y), d.curve).x;
  return srgb_oetf(vec3<f32>(min(t, y_max))).x;
}

// Ψ⁻¹.
fn perceptual_luma_inv(p: f32, d: DrtParams, y_max: f32) -> f32 {
  let t = srgb_eotf(vec3<f32>(clamp(p, 0.0, 1.0))).x;
  return drt_t_inv(vec3<f32>(t), d.curve, y_max).x;
}

// Π → L_c → Π⁻¹ (plan §2.3).
fn curve_apply(x_in: vec3<f32>, d: DrtParams) -> vec3<f32> {
  let v = d.m_in * sanitize(x_in);
  let s = max(1.0, max(v.x, max(v.y, v.z)) / CP.consts.y);
  let vh = v / s;
  let vp = max(vh, vec3<f32>(0.0));
  let r = vh - vp;
  let q = ext_oetf(d.m_in_inv * drt_t(vp, d.curve));
  let qn = vec3<f32>(curve_lookup(0u, q.x), curve_lookup(1u, q.y), curve_lookup(2u, q.z));
  let w = d.m_in * ext_eotf(qn);
  return s * (d.m_in_inv * (drt_t_inv(w, d.curve, CP.consts.x) + r));
}
