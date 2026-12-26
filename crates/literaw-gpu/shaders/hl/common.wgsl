// SPEC-P05 T-P05-01 — layout uniform dùng chung cho Highlight reconstruction (giai đoạn H trong N04).
// Khớp byte với `HlParamsGpu` trong crates/literaw-core/src/nodes/exposure.rs
// (test naga: TC-UNIT-TONE-005).

const HL_EPS : f32 = 1e-8;
const HL_F16_MAX : f32 = 65504.0;

struct HlParams {                        // offset size
  clip_level : vec4<f32>,                //   0    16  (L_R, L_G, L_B, L_min) — 0.995*wb_ref
  ring       : vec4<f32>,                //  16    16  (ring_lo 0.25, ring_hi 0.9, blend_lo 0.95, max_gain 8)
  field_size : vec4<u32>,                //  32    16  (w1/4, h1/4, scale 4, method 0 off|1 clip|2 opposed)
  roi_origin : vec4<u32>,                //  48    16  (x, y) tile trong toạ độ L0; zw = 0
}                                        // size 64

// Các mức RGBA32F nằm liên tiếp trong một buffer; push ghi đè từng ô sau khi đọc.
struct HlLevel {
  size   : vec2<u32>,
  offset : u32,
  pad    : u32,
}

struct HlPass {
  fine   : HlLevel,
  coarse : HlLevel,
}

fn cell_index(level : HlLevel, pos : vec2<u32>) -> u32 {
  return level.offset + pos.y * level.size.x + pos.x;
}
