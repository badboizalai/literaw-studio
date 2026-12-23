// SPEC-P04 T-P04-10 — tra LUT 3D tetrahedral (REQ-P04-13), bản GPU của literaw_color::lut::tetra.
// Thư viện không binding/entry point; miền vào [0, 1], `n` ≥ 2 nút mỗi trục.

fn lut3d_tetra(lut: texture_3d<f32>, e: vec3<f32>, n: u32) -> vec3<f32> {
  let p = clamp(e, vec3<f32>(0.0), vec3<f32>(1.0)) * f32(n - 1u);
  let i = min(vec3<u32>(p), vec3<u32>(n - 2u));
  let f = p - vec3<f32>(i);
  // Đường c000 → c111 đi theo trục có phần lẻ giảm dần; phá hòa r > g > b như CPU.
  let r_first = f.x >= f.y && f.x >= f.z;
  let g_first = !r_first && f.y > f.z;
  let r_last = f.x < f.y && f.x < f.z;
  let g_last = !r_last && f.y < f.z;
  let first = select(select(vec3<u32>(0u, 0u, 1u), vec3<u32>(0u, 1u, 0u), g_first), vec3<u32>(1u, 0u, 0u), r_first);
  let last = select(select(vec3<u32>(0u, 0u, 1u), vec3<u32>(0u, 1u, 0u), g_last), vec3<u32>(1u, 0u, 0u), r_last);
  let hi = max(f.x, max(f.y, f.z));
  let lo = min(f.x, min(f.y, f.z));
  let mid = f.x + f.y + f.z - hi - lo;
  let v0 = textureLoad(lut, i, 0).rgb;
  let v1 = textureLoad(lut, i + first, 0).rgb;
  let v2 = textureLoad(lut, i + vec3<u32>(1u) - last, 0).rgb;
  let v3 = textureLoad(lut, i + vec3<u32>(1u), 0).rgb;
  return v0 + hi * (v1 - v0) + mid * (v2 - v1) + lo * (v3 - v2);
}
