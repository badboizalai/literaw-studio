// SPEC-P05 T-P05-01 — layout uniform dùng chung cho Presence (N10).
// Khớp byte với `PresenceParamsGpu` trong crates/literaw-core/src/nodes/presence.rs
// (test naga: TC-UNIT-TONE-005).

struct PresenceParams {                  // offset size
  k      : vec4<f32>,                    //   0    16  (k_tex, k_clar, d = dehaze/100, skin_protect 0|1)
  tex    : vec4<f32>,                    //  16    16  (sigma1 px, sigma2 px, edge_tau 0.25, gain_clamp_log2 4)
  clar   : vec4<f32>,                    //  32    16  (mid_sigma 2.5, protect_factor 0.5, 0, 0)
  haze   : vec4<f32>,                    //  48    16  (norm_s, omega 0.95, t0 0.1, neg_veil 0.5)
  atmos  : vec4<f32>,                    //  64    16  (A_r, A_g, A_b, s của lưới dehaze — node N10 ghi)
  skin   : vec4<f32>,                    //  80    16  (h_center rad, h_core rad, h_edge rad, 0)
  skin_c : vec4<f32>,                    //  96    16  (c_lo0, c_lo1, c_hi0, c_hi1)
  skin_l : vec4<f32>,                    // 112    16  (l_lo0, l_lo1, l_hi0, l_hi1)
  grid   : vec4<f32>,                    // 128    16  (1/w_coef, 1/h_coef, s, level_scale)
  roi    : vec4<u32>,                    // 144    16
}                                        // size 160
