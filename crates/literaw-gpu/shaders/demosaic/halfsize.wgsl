// SPEC-P03 T-P03-06 — half-size superpixel (REQ-P03-06, plan §3.6). Ghép sau `demosaic/common.wgsl`.
// Tham chiếu CPU: `literaw_core::nodes::demosaic::halfsize::halfsize_cpu`.
// Quy ước uniform: `U.tile_origin` = pha khối (x = px, y = py), `(0, 0)` cho Bayer;
// `U.tile_size` = kích thước đầu ra; màu CFA đọc từ `U.cfa` như N01 (không dùng mosaic đã pad).

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(2) var m_in : texture_2d<f32>;
@group(0) @binding(3) var out_img : texture_storage_2d<rgba16float, write>;

fn color_of(x: i32, y: i32) -> u32 {
  let per = i32(U.cfa_period);
  let i = u32((y % per) * per + x % per);
  return U.cfa[i / 4u][i % 4u];
}

fn superpixel(id: vec3<u32>, s: i32) {
  if any(id.xy >= U.tile_size) { return; }
  var sum = vec3<f32>(0.0);
  var cnt = vec3<f32>(0.0);
  let base = U.tile_origin + vec2<i32>(id.xy) * s;
  for (var dy = 0; dy < s; dy++) {
    for (var dx = 0; dx < s; dx++) {
      let p = base + vec2<i32>(dx, dy);
      let c = color_of(p.x, p.y);
      sum[c] += textureLoad(m_in, p, 0).x;
      cnt[c] += 1.0;
    }
  }
  textureStore(out_img, vec2<i32>(id.xy), vec4<f32>(sum / cnt, 1.0));
}

@compute @workgroup_size(16, 16, 1)
fn superpixel2(@builtin(global_invocation_id) id: vec3<u32>) {
  superpixel(id, 2);
}

@compute @workgroup_size(16, 16, 1)
fn superpixel3(@builtin(global_invocation_id) id: vec3<u32>) {
  superpixel(id, 3);
}
