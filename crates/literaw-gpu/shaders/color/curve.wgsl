// SPEC-P06 T-P06-01 — khai báo layout uniform của N09 (khớp CurveParamsGpu trong literaw-core/src/nodes/curve/mod.rs).
// Hàm curve_lookup / curve_apply sẽ thêm ở các task sau.

struct CurveParams {                     // offset size
  flags  : vec4<u32>,                    //   0    16  (has_curve, clamp_count_enable, lut_size = 4096, impl = 1)
  consts : vec4<f32>,                    //  16    16  (y_max, v_max, 0, 0)
}                                        // size 32
