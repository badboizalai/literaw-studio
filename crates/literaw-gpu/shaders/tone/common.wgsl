// SPEC-P05 T-P05-01 — layout uniform + hàm dùng chung cho Tone vùng (N08).
// Khớp byte với `ToneParamsGpu` trong crates/literaw-core/src/nodes/tone.rs
// (test naga: TC-UNIT-TONE-005).

struct ToneParams {                      // offset size
  amps     : vec4<f32>,                  //   0    16  (A_h, A_s, A_w, A_b) EV
  w_hs     : vec4<f32>,                  //  16    16  (h_lo -1, h_hi 3, s_lo -5, s_hi 0)
  w_wb     : vec4<f32>,                  //  32    16  (w_lo 2, w_hi 7, b_lo -8, b_hi -3)
  contrast : vec4<f32>,                  //  48    16  (kappa, phi_lo 2, phi_hi 6, gain_clamp_log2 8)
  luma     : vec4<f32>,                  //  64    16  (0.2627, 0.6780, 0.0593, grey 0.1845)
  grid     : vec4<f32>,                  //  80    16  (1/w_coef, 1/h_coef, s, level_scale)
  roi      : vec4<u32>,                  //  96    16  (origin x, y @level, full w, full h)
}                                        // size 112

fn ss(a: f32, b: f32, x: f32) -> f32 {
  return smoothstep(a, b, x);
}

fn tone_delta_hs(base: f32, tp: ToneParams) -> f32 {
  return tp.amps.x * ss(tp.w_hs.x, tp.w_hs.y, base)
       + tp.amps.y * (1.0 - ss(tp.w_hs.z, tp.w_hs.w, base));
}

fn contrast_phi(u: f32, lo: f32, hi: f32) -> f32 {
  if (u <= lo) {
    return u;
  }
  let w = hi - lo;
  let t = min((u - lo) / w, 1.0);
  return lo + w * (t - t * t * t + 0.5 * t * t * t * t);
}

fn tone_pointwise(l1: f32, tp: ToneParams) -> f32 {
  let l2 = l1
         + tp.amps.z * ss(tp.w_wb.x, tp.w_wb.y, l1)
         + tp.amps.w * (1.0 - ss(tp.w_wb.z, tp.w_wb.w, l1));
  return l2 + tp.contrast.x * sign(l2) * contrast_phi(abs(l2), tp.contrast.y, tp.contrast.z);
}

fn tone_gain(l: f32, l3: f32, tp: ToneParams) -> f32 {
  let g = clamp(l3 - l, -tp.contrast.w, tp.contrast.w);
  return exp2(g);
}

fn log_lum(rgb: vec3<f32>, tp: ToneParams) -> f32 {
  let y = dot(rgb, tp.luma.xyz);
  return log2(max(y, exp2(-20.0)) / tp.luma.w);
}
