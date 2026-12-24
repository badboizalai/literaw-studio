// SPEC-P07 T-P07-01 — layout uniform Color grading (N12). Khớp byte với `GradingParamsGpu`
// trong crates/literaw-core/src/nodes/grading/mod.rs (test naga: TC-UNIT-HSL-006).

struct GradingParams {                   // offset size
  tint_sm : vec4<f32>,                   //   0    16
  tint_hg : vec4<f32>,                   //  16    16
  lum     : vec4<f32>,                   //  32    16  λ_L·(l_s, l_m, l_h, l_g)/100
  masks   : vec4<f32>,                   //  48    16  (c_s, c_h, τ, has_grading)
  lp      : vec4<f32>,                   //  64    16  (y_max, v_max, 0, 0)
  pad     : vec4<f32>,                   //  80    16
}                                        // size 96

@group(1) @binding(5) var<uniform> GP : GradingParams;

// (Δa/L, Δb/L, EV) theo L_p của pixel vào N12 (plan §2.7–§2.10). Caller đổi Oklab và nhân 2^EV.
fn grading_apply(lp: f32) -> vec3<f32> {
  let tau = GP.masks.z;
  let ms = 1.0 - smoothstep(GP.masks.x - tau, GP.masks.x + tau, lp);
  let mh = smoothstep(GP.masks.y - tau, GP.masks.y + tau, lp);
  let mm = max(0.0, 1.0 - ms - mh);
  let m = vec3<f32>(ms, mm, mh) / (ms + mm + mh);
  let t = m.x * GP.tint_sm.xy + m.y * GP.tint_sm.zw + m.z * GP.tint_hg.xy + GP.tint_hg.zw;
  return vec3<f32>(t, dot(m, GP.lum.xyz) + GP.lum.w);
}
