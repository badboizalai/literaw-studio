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
