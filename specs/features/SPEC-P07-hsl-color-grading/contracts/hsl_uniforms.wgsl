// SPEC-P07 — Layout uniform + hàm WGSL của N11 (HSL) và N12 (grading), gọi trong Color Mega-Pass (IMP-GPU-008). Status: Approved.
// Đích: crates/literaw-gpu/shaders/color/{hsl,grading}.wgsl. Rust: HslParamsGpu / GradingParamsGpu (hsl_types.rs);
// offset kiểm bằng naga reflect (TC-UNIT-HSL-006).
// Phụ thuộc: color/oklab.wgsl (SPEC-P04: oklab_from_rec2020, rec2020_from_oklab),
//            color/common.wgsl & color/vibsat.wgsl (SPEC-P05: DrtParams, SkinBand, VibSatParams, vibsat_apply),
//            color/curve.wgsl (SPEC-P06: perceptual_luma qua DrtParams).
// Lưu ý REQ-P07-15: đầu vào rgb được sanitize NaN/±Inf → 0 trước khi vào oklab_from_rec2020 / perceptual_luma.

struct HslParams {                       // offset size
  centers : array<vec4<f32>, 2>,         //   0    32  c_k (độ) — 8 dải
  gap_pos : array<vec4<f32>, 2>,         //  32    32
  gap_neg : array<vec4<f32>, 2>,         //  64    32
  hue     : array<vec4<f32>, 2>,         //  96    32  D_k (độ)
  sat     : array<vec4<f32>, 2>,         // 128    32  s_k/100
  lum     : array<vec4<f32>, 2>,         // 160    32  E_L·l_k/100 (EV)
  consts  : vec4<f32>,                   // 192    16  (gate_lo, gate_hi, has_hsl, has_vibsat)
  vibsat  : vec4<f32>,                   // 208    16  (vibrance/100, saturation/100, 0, 0)
}                                        // size 224

struct GradingParams {                   // offset size
  tint_sm : vec4<f32>,                   //   0    16
  tint_hg : vec4<f32>,                   //  16    16
  lum     : vec4<f32>,                   //  32    16  λ_L·(l_s, l_m, l_h, l_g)/100
  masks   : vec4<f32>,                   //  48    16  (c_s, c_h, τ, has_grading)
  lp      : vec4<f32>,                   //  64    16  (y_max, v_max, 0, 0)
  pad     : vec4<f32>,                   //  80    16
}                                        // size 96

// @group(1) @binding(4) var<uniform> HP : HslParams;
// @group(1) @binding(5) var<uniform> GP : GradingParams;

fn arr8(a: array<vec4<f32>, 2>, k: u32) -> f32 { return a[k / 4u][k % 4u]; }
fn ssmooth(e0: f32, e1: f32, x: f32) -> f32 { let u = clamp((x - e0) / (e1 - e0), 0.0, 1.0); return u * u * (3.0 - 2.0 * u); }
fn wrap360(x: f32) -> f32 { return x - 360.0 * floor(x / 360.0); }

// Trả (k, w_k) với dải kế tiếp k+1 có trọng số 1 − w_k (REQ-P07-03).
fn band_pair(h: f32) -> vec2<f32> {
  var k = 7u;                                     // mặc định: đoạn magenta → red (quấn vòng)
  for (var i = 0u; i < 7u; i = i + 1u) {
    if (h >= arr8(HP.centers, i) && h < arr8(HP.centers, i + 1u)) { k = i; }
  }
  let t = wrap360(h - arr8(HP.centers, k)) / arr8(HP.gap_pos, k);
  let c = cos(1.5707963 * t);
  return vec2<f32>(f32(k), c * c);
}

fn hsl_apply(rgb: vec3<f32>) -> vec3<f32> {
  let lab = oklab_from_rec2020(rgb);
  let C = length(lab.yz);
  let h = select(0.0, wrap360(degrees(atan2(lab.z, lab.y))), C > 0.0);
  let g = ssmooth(HP.consts.x, HP.consts.y, C);
  let kw = band_pair(h);
  let k = u32(kw.x); let k1 = (k + 1u) % 8u; let w0 = kw.y; let w1 = 1.0 - w0;
  let dh = g * (w0 * arr8(HP.hue, k) + w1 * arr8(HP.hue, k1));
  let sg = max(0.0, 1.0 + g * (w0 * arr8(HP.sat, k) + w1 * arr8(HP.sat, k1)));
  let ev = g * (w0 * arr8(HP.lum, k) + w1 * arr8(HP.lum, k1));
  let hr = radians(h + dh);
  let lab2 = vec3<f32>(lab.x, sg * C * cos(hr), sg * C * sin(hr));
  return rec2020_from_oklab(lab2) * exp2(ev);
}

fn grading_apply(rgb: vec3<f32>, d: DrtParams) -> vec3<f32> {
  let lp = perceptual_luma(rgb, d, GP.lp.x, GP.lp.y);       // SPEC-P06
  let cs = GP.masks.x; let ch = GP.masks.y; let tau = GP.masks.z;
  let ms0 = 1.0 - ssmooth(cs - tau, cs + tau, lp);
  let mh0 = ssmooth(ch - tau, ch + tau, lp);
  let mm0 = max(0.0, 1.0 - ms0 - mh0);
  let m = vec3<f32>(ms0, mm0, mh0) / (ms0 + mm0 + mh0);
  let lab = oklab_from_rec2020(rgb);
  let t = m.x * GP.tint_sm.xy + m.y * GP.tint_sm.zw + m.z * GP.tint_hg.xy + GP.tint_hg.zw;
  let lab2 = vec3<f32>(lab.x, lab.yz + lab.x * t);
  let ev = m.x * GP.lum.x + m.y * GP.lum.y + m.z * GP.lum.z + GP.lum.w;
  return rec2020_from_oklab(lab2) * exp2(ev);
}
