// SPEC-P07 T-P07-01 — layout uniform HSL (N11). Khớp byte với `HslParamsGpu`
// trong crates/literaw-core/src/nodes/hsl/mod.rs (test naga: TC-UNIT-HSL-006).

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
