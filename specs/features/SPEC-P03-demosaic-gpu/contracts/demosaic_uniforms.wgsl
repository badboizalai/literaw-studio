// SPEC-P03 — Layout uniform/binding cho kernel demosaic. Status: Draft.
// Vị trí đích: crates/literaw-gpu/shaders/demosaic/common.wgsl (được #include bằng PassBuilder template, IMP-GPU-003).
// Phía Rust: struct #[repr(C)] + bytemuck::Pod khớp từng byte; test `size_of == 496` + naga reflect offset (TC-UNIT-DEMOS-007).
// Quy tắc WGSL uniform: vec4/array<vec4> align 16; array stride phải bội 16 → dùng vec4 để đóng gói 36 phần tử.

struct DemosaicParams {
                                   // offset  size
  tile_origin  : vec2<i32>,        //   0      8   gốc vùng padded trong toạ độ L0 (có thể âm = pad ảo)
  tile_size    : vec2<u32>,        //   8      8   kích thước padded (kể cả halo)
  image_size   : vec2<u32>,        //  16      8   W,H ảnh active (để phản xạ biên)
  core_origin  : vec2<u32>,        //  24      8   gốc vùng lõi trong tile (= halo, trừ khi chạm biên)
  core_size    : vec2<u32>,        //  32      8
  cfa_period   : u32,              //  40      4   2 | 6
  algo         : u32,              //  44      4   DemosaicAlgo as u32
  black        : array<vec4<f32>, 9>, //  48  144  black_per_cfa[36] (Bayer dùng 4 phần tử đầu, index = (y%P)*P + x%P)
  inv_range    : array<vec4<f32>, 9>, // 192  144  1/(white − black[i])
  cfa          : array<vec4<u32>, 9>, // 336  144  màu CFA 0=R 1=G 2=B tại pha (0,0) của ẢNH; tile cộng tile_origin
  wb_ref       : vec4<f32>,        // 480     16   WB as-shot [R,G,B,1] chuẩn hóa G=1
}                                  // size = 496 (bội 16 ✓)

struct AlgoParams {                // hằng số thuật toán (LiteRAW tự chọn, hiệu chỉnh T-P03-02) — đổi = tăng impl_version
  eps          : f32,              //   0   1e-5
  clip_frac    : f32,              //   4   0.995 (REQ-P03-02)
  green_clamp  : f32,              //   8   0.25  (RCD bước 3: biên kẹp ±25%)
  decide_tau   : f32,              //  12   0.1   (HQ bước 2)
  homog_k      : f32,              //  16   8.0   (Markesteijn bước 5)
  select_frac  : f32,              //  20   0.875 (Markesteijn bước 6)
  n_dirs       : u32,              //  24   4 (M1) | 8 (M3)
  pass_index   : u32,              //  28   lượt hiện tại (M3: 0..2)
}                                  // size = 32

// ───────── Bindings (mỗi kernel một bind group @group(0)) ─────────
// @binding(0) var<uniform> U : DemosaicParams;
// @binding(1) var<uniform> A : AlgoParams;
// n01_normalize:   @binding(2) var mosaic : texture_2d<u32>;                       // R16Uint, textureLoad
//                  @binding(3) var m_out  : texture_storage_2d<r32float, write>;
// rcd_*:           @binding(2) var m      : texture_2d<f32>;                       // r32float sampled (textureLoad, không filter)
//                  @binding(3) var tmp_a  : texture_storage_2d<r32float, read_write>; // d (V/H) | L (lpf) | q (P/Q)
//                  @binding(4) var tmp_b  : texture_storage_2d<r32float, read_write>;
//                  @binding(5) var rgb    : texture_storage_2d<rgba32float, read_write>;
// markesteijn_*:   @binding(2) var m      : texture_2d<f32>;
//                  @binding(3) var<storage, read> X : XtransTables;
//                  @binding(4) var dirs   : texture_storage_2d_array<rgba16float, read_write>; // layer = hướng (4|8) — cần Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES cho rgba16float read_write;
//                                                                                              //   fallback: 2 lần dispatch ping-pong write-only (Q kỹ thuật T-P03-10)
//                  @binding(5) var deriv  : texture_storage_2d_array<r32float, read_write>;
//                  @binding(6) var homog  : texture_storage_2d_array<r32uint, read_write>;
// finalize:        @binding(2) var rgb    : texture_2d<f32>;      // rgba32float
//                  @binding(3) var m      : texture_2d<f32>;      // N01 (để tính clip bitmask)
//                  @binding(4) var out    : texture_storage_2d<rgba16float, write>;

struct XtransTap { dx: i32, dy: i32, w: f32, same_color_step: i32 }   // 16 B
struct XtransTables {
  n_dirs        : u32,
  halfsize_py   : u32,
  halfsize_px   : u32,
  _pad          : u32,
  taps          : array<XtransTap>,  // [phase 36][dir ≤8][tap 6] → ≤ 1 728 × 16 B ≈ 27 KiB (runtime-sized)
}

// ───────── Helper bắt buộc (dùng chung CPU ref: cùng công thức) ─────────
fn cfa_color(p: vec2<i32>) -> u32 {
  let per = i32(U.cfa_period);
  let gy = ((U.tile_origin.y + p.y) % per + per) % per;
  let gx = ((U.tile_origin.x + p.x) % per + per) % per;
  let i  = u32(gy * per + gx);
  return U.cfa[i / 4u][i % 4u];
}
// reflect_cfa(x, n, period): ánh xạ x ∉ [0,n) về trong ảnh, giữ x' ≡ x (mod period) — plan §3.1.
// safe_div(a, b) = a / (b + A.eps)  — mọi phép chia tỉ lệ (REQ-P03-13).
