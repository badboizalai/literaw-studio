// SPEC-P04 T-P04-10 — Oklab (Ottosson 2020, plan §3.7), bản GPU của literaw_color::oklab.
// Thư viện không binding/entry point.

// Căn bậc ba lẻ: pow + 1 bước Newton để sai số `pow` của từng vendor không lọt vào kết quả.
fn cbrt_signed(x: vec3<f32>) -> vec3<f32> {
  let a = abs(x);
  let y = pow(max(a, vec3<f32>(1e-30)), vec3<f32>(1.0 / 3.0));
  let r = y - (y * y * y - a) / (3.0 * y * y);
  return sign(x) * select(vec3<f32>(0.0), r, a > vec3<f32>(1e-30));
}

fn oklab_from_linear(c: vec3<f32>, to_lms: mat3x3<f32>, m2: mat3x3<f32>) -> vec3<f32> {
  return m2 * cbrt_signed(to_lms * c);
}

fn linear_from_oklab(lab: vec3<f32>, m2_inv: mat3x3<f32>, to_rgb: mat3x3<f32>) -> vec3<f32> {
  let l = m2_inv * lab;
  return to_rgb * (l * l * l);
}

// Ma trận của `OklabWork` (M1' = M1·M_R2020→sRGB), cột-major, cho kernel không mang chúng trong
// uniform (P05 vibsat, P07 HSL). Test `oklab_constants_match_cpu` so với bản dựng từ primaries.
const OKLAB_M1 = mat3x3<f32>(
  vec3<f32>(0.6167557872, 0.2651330640, 0.1001026342),
  vec3<f32>(0.3601983994, 0.6358393641, 0.2039065194),
  vec3<f32>(0.0230458134, 0.0990275718, 0.6959908464),
);
const OKLAB_M1_INV = mat3x3<f32>(
  vec3<f32>(2.1399067357, -0.8847358625, -0.0485737580),
  vec3<f32>(-1.2463895088, 2.1632309821, -0.4545031429),
  vec3<f32>(0.1064827730, -0.2784951194, 1.5030769009),
);
const OKLAB_M2 = mat3x3<f32>(
  vec3<f32>(0.2104542553, 1.9779984951, 0.0259040371),
  vec3<f32>(0.7936177850, -2.4285922050, 0.7827717662),
  vec3<f32>(-0.0040720468, 0.4505937099, -0.8086757660),
);
const OKLAB_M2_INV = mat3x3<f32>(
  vec3<f32>(0.9999999985, 1.0000000089, 1.0000000547),
  vec3<f32>(0.3963377922, -0.1055613423, -0.0894841821),
  vec3<f32>(0.2158037581, -0.0638541748, -1.2914855379),
);

fn oklab_from_rec2020(c: vec3<f32>) -> vec3<f32> {
  return oklab_from_linear(c, OKLAB_M1, OKLAB_M2);
}

fn rec2020_from_oklab(lab: vec3<f32>) -> vec3<f32> {
  return linear_from_oklab(lab, OKLAB_M2_INV, OKLAB_M1_INV);
}
