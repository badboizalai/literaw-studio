// SPEC-P04 T-P04-10 — OETF/EOTF (plan §3.8), bản GPU của literaw_color::transfer.
// Thư viện không binding/entry point. Đầu vào âm tính là 0.

// sRGB / Display P3 (IEC 61966-2-1).
fn srgb_oetf(l: vec3<f32>) -> vec3<f32> {
  let c = max(l, vec3<f32>(0.0));
  let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
  return select(hi, 12.92 * c, c <= vec3<f32>(0.0031308));
}

fn srgb_eotf(e: vec3<f32>) -> vec3<f32> {
  let c = max(e, vec3<f32>(0.0));
  let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
  return select(hi, c / 12.92, c <= vec3<f32>(0.04045));
}

fn gamma_oetf(l: vec3<f32>, gamma: f32) -> vec3<f32> {
  return pow(max(l, vec3<f32>(0.0)), vec3<f32>(1.0 / gamma));
}
