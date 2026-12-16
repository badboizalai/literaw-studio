// SPEC-P06 — Layout uniform/binding + hàm WGSL của N09 (gọi trong Color Mega-Pass, IMP-GPU-008). Status: Draft.
// Đích: crates/literaw-gpu/shaders/color/curve.wgsl. Rust: CurveParamsGpu (curve_types.rs), offset kiểm bằng naga (TC-UNIT-CRV-007).
// Phụ thuộc: color/drt.wgsl (SPEC-P05: DrtParams, drt_t, drt_t_inv), color/transfer.wgsl (SPEC-P04: srgb_oetf/eotf).

struct CurveParams {                     // offset size
  flags  : vec4<u32>,                    //   0    16  (has_curve, clamp_count_enable, lut_size = 4096, impl = 1)
  consts : vec4<f32>,                    //  16    16  (y_max, v_max, 0, 0)
}                                        // size 32

// Bindings trong Mega-Pass (group 1 = tham số point-op):
// @group(1) @binding(2) var<uniform> CP : CurveParams;
// @group(1) @binding(3) var<storage, read> curve_lut : array<f32, 12288>;   // [R 4096][G 4096][B 4096]

fn curve_lookup(c: u32, q: f32) -> f32 {
  let n = 4096u;
  let base = c * n;
  if (q <= 0.0) {
    let s = (curve_lut[base + 1u] - curve_lut[base]) * f32(n - 1u);
    return curve_lut[base] + q * s;
  }
  if (q >= 1.0) {
    let s = (curve_lut[base + n - 1u] - curve_lut[base + n - 2u]) * f32(n - 1u);
    return curve_lut[base + n - 1u] + (q - 1.0) * s;
  }
  let t = q * f32(n - 1u);
  let i = min(u32(floor(t)), n - 2u);
  let f = t - f32(i);
  return mix(curve_lut[base + i], curve_lut[base + i + 1u], f);
}

fn sanitize(x: vec3<f32>) -> vec3<f32> {
  // NaN/Inf → 0 (REQ-P06-14). x != x phát hiện NaN; abs(x) > 3.4e38 phát hiện Inf.
  let bad = (x != x) | (abs(x) > vec3<f32>(3.0e38));
  return select(x, vec3<f32>(0.0), bad);
}

fn ext_oetf(y: vec3<f32>) -> vec3<f32> { return sign(y) * srgb_oetf(abs(y)); }
fn ext_eotf(q: vec3<f32>) -> vec3<f32> { return sign(q) * srgb_eotf(abs(q)); }

// Π → L_c → Π⁻¹ (plan §2.3). d = DrtParams của SPEC-P05.
fn curve_apply(x_in: vec3<f32>, d: DrtParams) -> vec3<f32> {
  let x = sanitize(x_in);
  let v = d.m_in * x;
  let s = max(1.0, max(v.x, max(v.y, v.z)) / CP.consts.y);
  let vh = v / s;
  let vp = max(vh, vec3<f32>(0.0));
  let r = vh - vp;
  let y = d.m_in_inv * drt_t(vp, d.curve);
  let q = ext_oetf(y);
  let qn = vec3<f32>(curve_lookup(0u, q.x), curve_lookup(1u, q.y), curve_lookup(2u, q.z));
  let y2 = ext_eotf(qn);
  let w = clamp(d.m_in * y2, vec3<f32>(0.0), vec3<f32>(CP.consts.x));
  return s * (d.m_in_inv * (drt_t_inv(w, d.curve, CP.consts.x) + r));
}
