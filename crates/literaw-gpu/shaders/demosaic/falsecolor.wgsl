// SPEC-P03 T-P03-12 — Khử màu giả hậu kỳ bằng median chênh màu 3×3 (plan §3.5, §4).
// PassBuilder ghép `common.wgsl` phía trước tệp này (cung cấp struct `DemosaicParams`).
// Bindings (@group(0)):
//   0: U (DemosaicParams, uniform)
//   2: rgb_in  (rgba32float sampled, textureLoad)
//   3: rgb_out (rgba32float write-only storage)

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(2) var rgb_in : texture_2d<f32>;
@group(0) @binding(3) var rgb_out : texture_storage_2d<rgba32float, write>;

// Vùng đệm 10×10×vec2<f32> = 800 B (8×8 + viền 1 px mỗi phía, plan §4).
var<workgroup> tile_chroma : array<vec2<f32>, 100>;

// Mạng so sánh cố định 19 compare-swap (không phân nhánh), song song cả Δr và Δb.
// Khớp từng phép toán với `median9` trong `crates/literaw-core/src/nodes/demosaic/falsecolor.rs`.
fn median9_vec2(
  a0: vec2<f32>, a1: vec2<f32>, a2: vec2<f32>,
  a3: vec2<f32>, a4: vec2<f32>, a5: vec2<f32>,
  a6: vec2<f32>, a7: vec2<f32>, a8: vec2<f32>,
) -> vec2<f32> {
  var v0 = a0; var v1 = a1; var v2 = a2;
  var v3 = a3; var v4 = a4; var v5 = a5;
  var v6 = a6; var v7 = a7; var v8 = a8;
  var lo: vec2<f32>;
  var hi: vec2<f32>;

  // Bộ ba 0..2 (3)
  lo = min(v0, v1); hi = max(v0, v1); v0 = lo; v1 = hi;
  lo = min(v1, v2); hi = max(v1, v2); v1 = lo; v2 = hi;
  lo = min(v0, v1); hi = max(v0, v1); v0 = lo; v1 = hi;

  // Bộ ba 3..5 (3)
  lo = min(v3, v4); hi = max(v3, v4); v3 = lo; v4 = hi;
  lo = min(v4, v5); hi = max(v4, v5); v4 = lo; v5 = hi;
  lo = min(v3, v4); hi = max(v3, v4); v3 = lo; v4 = hi;

  // Bộ ba 6..8 (3)
  lo = min(v6, v7); hi = max(v6, v7); v6 = lo; v7 = hi;
  lo = min(v7, v8); hi = max(v7, v8); v7 = lo; v8 = hi;
  lo = min(v6, v7); hi = max(v6, v7); v6 = lo; v7 = hi;

  // max(v0, v3, v6) -> v6 (2)
  lo = min(v0, v3); hi = max(v0, v3); v0 = lo; v3 = hi;
  lo = min(v3, v6); hi = max(v3, v6); v3 = lo; v6 = hi;

  // min(v2, v5, v8) -> v2 (2)
  lo = min(v5, v8); hi = max(v5, v8); v5 = lo; v8 = hi;
  lo = min(v2, v5); hi = max(v2, v5); v2 = lo; v5 = hi;

  // median(v1, v4, v7) -> v4 (3)
  lo = min(v1, v4); hi = max(v1, v4); v1 = lo; v4 = hi;
  lo = min(v4, v7); hi = max(v4, v7); v4 = lo; v7 = hi;
  lo = min(v1, v4); hi = max(v1, v4); v1 = lo; v4 = hi;

  // median(v2, v4, v6) -> v4 (3)
  lo = min(v2, v4); hi = max(v2, v4); v2 = lo; v4 = hi;
  lo = min(v4, v6); hi = max(v4, v6); v4 = lo; v6 = hi;
  lo = min(v2, v4); hi = max(v2, v4); v2 = lo; v4 = hi;

  return v4;
}

@compute @workgroup_size(8, 8, 1)
fn median_chroma(
  @builtin(global_invocation_id) gid : vec3<u32>,
  @builtin(local_invocation_id) lid : vec3<u32>,
  @builtin(workgroup_id) wg_id : vec3<u32>,
) {
  let tile_max = max(vec2<i32>(U.tile_size) - vec2<i32>(1), vec2<i32>(0));
  let wg_origin = vec2<i32>(wg_id.xy * vec2<u32>(8u)) - vec2<i32>(1);
  let flat_id = lid.y * 8u + lid.x;

  // 64 luồng nạp chung 100 phần tử (Δr, Δb) trong khối 10×10 trước workgroupBarrier().
  for (var idx = flat_id; idx < 100u; idx = idx + 64u) {
    let sx = i32(idx % 10u);
    let sy = i32(idx / 10u);
    let p = clamp(wg_origin + vec2<i32>(sx, sy), vec2<i32>(0), tile_max);
    let px = textureLoad(rgb_in, p, 0);
    tile_chroma[idx] = vec2<f32>(px.r - px.g, px.b - px.g);
  }
  workgroupBarrier();

  if (gid.x >= U.tile_size.x || gid.y >= U.tile_size.y) {
    return;
  }

  let r0 = lid.y * 10u + lid.x;
  let r1 = r0 + 10u;
  let r2 = r1 + 10u;
  let med = median9_vec2(
    tile_chroma[r0], tile_chroma[r0 + 1u], tile_chroma[r0 + 2u],
    tile_chroma[r1], tile_chroma[r1 + 1u], tile_chroma[r1 + 2u],
    tile_chroma[r2], tile_chroma[r2 + 1u], tile_chroma[r2 + 2u],
  );

  let center = textureLoad(rgb_in, vec2<i32>(gid.xy), 0);
  let out_px = vec4<f32>(center.g + med.x, center.g, center.g + med.y, center.a);
  textureStore(rgb_out, vec2<i32>(gid.xy), out_px);
}
