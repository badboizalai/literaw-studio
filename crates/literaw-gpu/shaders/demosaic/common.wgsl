// SPEC-P03 T-P03-01 — layout uniform dùng chung cho kernel demosaic (N01/N04).
// Khớp byte với `DemosaicParams`/`AlgoParams` trong crates/literaw-core/src/nodes/demosaic/mod.rs
// (test naga: TC-UNIT-DEMOS-007). Bindings `U`/`A` do PassBuilder khai báo khi include tệp này.

struct DemosaicParams {
  tile_origin  : vec2<i32>,        //   0      8   gốc vùng padded trong toạ độ L0 (có thể âm = pad ảo)
  tile_size    : vec2<u32>,        //   8      8   kích thước padded (kể cả halo)
  image_size   : vec2<u32>,        //  16      8   W,H ảnh active (để phản xạ biên)
  core_origin  : vec2<u32>,        //  24      8   gốc vùng lõi trong tile
  core_size    : vec2<u32>,        //  32      8
  cfa_period   : u32,              //  40      4   2 | 6
  algo         : u32,              //  44      4   DemosaicAlgo as u32
  black        : array<vec4<f32>, 9>, //  48  144  black_per_cfa[36], index = (y%P)*P + x%P
  inv_range    : array<vec4<f32>, 9>, // 192  144  1/(white − black[i])
  cfa          : array<vec4<u32>, 9>, // 336  144  màu CFA 0=R 1=G 2=B tại pha (0,0) của ẢNH
  wb_ref       : vec4<f32>,        // 480     16   WB as-shot [R,G,B,1] chuẩn hóa G=1
}                                  // size = 496

struct AlgoParams {                // hằng số thuật toán — đổi = tăng impl_version
  eps          : f32,              //   0
  clip_frac    : f32,              //   4
  green_clamp  : f32,              //   8
  decide_tau   : f32,              //  12
  homog_k      : f32,              //  16
  select_frac  : f32,              //  20
  n_dirs       : u32,              //  24
  pass_index   : u32,              //  28
}                                  // size = 32

// Màu CFA (0=R 1=G 2=B) tại toạ độ p trong tile; cộng tile_origin để ra pha của ảnh.
fn cfa_color(p: vec2<i32>) -> u32 {
  let per = i32(U.cfa_period);
  let gy = ((U.tile_origin.y + p.y) % per + per) % per;
  let gx = ((U.tile_origin.x + p.x) % per + per) % per;
  let i  = u32(gy * per + gx);
  return U.cfa[i / 4u][i % 4u];
}
