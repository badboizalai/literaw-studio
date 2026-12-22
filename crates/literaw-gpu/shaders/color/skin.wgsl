// SPEC-P08 T-P08-05 — protect_weight (DEC-037, Lab D50), bản GPU của literaw_color::skin.
// Thư viện không binding/entry point: nối sau color/common.wgsl (DrtParams, drt_t, drt_t_inv).

// Rec.2020 linear → XYZ D50 (Bradford), mỗi hàng đã chia cho trắng D50. Cột-major.
const SKIN_RGB_TO_XYZ_N = mat3x3<f32>(
  vec3<f32>(0.6984532645, 0.2790590051, -0.0023420390),
  vec3<f32>(0.1718324242, 0.6753180057, 0.0363321532),
  vec3<f32>(0.1297143113, 0.0456229891, 0.9660098859),
);

// Hàng 0−1 và 1−2 của ma trận trên: a*, b* không phải trừ hai căn bậc ba gần bằng nhau (f32).
const SKIN_ROW_A = vec3<f32>(0.4193942594, -0.5034855815, 0.0840913222);
const SKIN_ROW_B = vec3<f32>(0.2814010441, 0.6389858525, -0.9203868968);

// f(t0) − f(t1), với dt = t0 − t1: (a³−b³)/(a²+ab+b²) khi cả hai ở nhánh căn bậc ba.
fn skin_f_diff(t0: f32, t1: f32, f0: f32, f1: f32, dt: f32) -> f32 {
  if (min(t0, t1) > 216.0 / 24389.0) {
    return dt / (f0 * f0 + f0 * f1 + f1 * f1);
  }
  return f0 - f1;
}

fn skin_lab_f(t: vec3<f32>) -> vec3<f32> {
  let cube = pow(max(t, vec3<f32>(0.0)), vec3<f32>(1.0 / 3.0));
  let lin = (t * (24389.0 / 27.0) + 16.0) / 116.0;
  return select(lin, cube, t > vec3<f32>(216.0 / 24389.0));
}

// `perceptual_luma` của P06: sRGB OETF(min(T(clamp(Y, 0, v_max)), y_max)).
fn skin_perceptual_luma(y: f32, d: DrtParams) -> f32 {
  let v_max = drt_t_inv(vec3<f32>(d.misc.y), d.curve, d.misc.y).x;
  let t = min(drt_t(vec3<f32>(clamp(y, 0.0, v_max)), d.curve).x, d.misc.y);
  if (t <= 0.0031308) {
    return 12.92 * t;
  }
  return 1.055 * pow(t, 1.0 / 2.4) - 0.055;
}

// w ∈ [0,1]; mask_ai = 1 khi không có mask AI. Kênh NaN/Inf tính là 0.
fn protect_weight(x_in: vec3<f32>, mask_ai: f32, d: DrtParams) -> f32 {
  let exp_bits = vec3<u32>(0x7f800000u);
  let bad = (bitcast<vec3<u32>>(x_in) & exp_bits) == exp_bits;
  let x = select(x_in, vec3<f32>(0.0), bad);
  let y = dot(x, vec3<f32>(0.2627, 0.6780, 0.0593));
  if (y <= 1e-6) {
    return 0.0;
  }
  let v = x * (0.18 / y);
  let t = SKIN_RGB_TO_XYZ_N * v;
  let f = skin_lab_f(t);
  let ab = vec2<f32>(
    500.0 * skin_f_diff(t.x, t.y, f.x, f.y, dot(SKIN_ROW_A, v)),
    200.0 * skin_f_diff(t.y, t.z, f.y, f.z, dot(SKIN_ROW_B, v)),
  );
  let c = length(ab);
  // Cổng C* bằng 0 tại đây; thoát sớm để không gọi atan2(0, 0).
  if (c <= 4.0) {
    return 0.0;
  }
  let h = degrees(atan2(ab.y, ab.x));
  if (h <= 20.0 || h >= 75.0) {
    return 0.0;
  }
  let pi = 3.14159265359;
  var wh = 0.5 * (1.0 + cos(pi * (h - 48.0) / 27.0));
  if (h < 48.0) {
    wh = 0.5 * (1.0 - cos(pi * (h - 20.0) / 28.0));
  }
  let wc = smoothstep(4.0, 8.0, c) * (1.0 - smoothstep(45.0, 60.0, c));
  let lp = skin_perceptual_luma(y, d);
  let wl = smoothstep(0.05, 0.12, lp) * (1.0 - smoothstep(0.97, 1.0, lp));
  return wh * wc * wl * clamp(mask_ai, 0.0, 1.0);
}
