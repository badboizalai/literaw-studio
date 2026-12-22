// N04 finalize (SPEC-P03 plan §3.7): rgb / wb_ref, A = bitmask kênh clip trong 3×3 của mosaic N01.
// Cùng công thức với `finalize_px` (literaw-core).

@group(0) @binding(0) var<uniform> U : DemosaicParams;
@group(0) @binding(1) var<uniform> A : AlgoParams;
@group(0) @binding(2) var rgb : texture_2d<f32>;
@group(0) @binding(3) var m : texture_2d<f32>;
@group(0) @binding(4) var out : texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16, 1)
fn finalize(@builtin(global_invocation_id) id : vec3<u32>) {
  let p = vec2<i32>(id.xy);
  let size = vec2<i32>(textureDimensions(m));
  if (any(p >= size)) {
    return;
  }
  var bits = 0u;
  for (var dy = -1; dy <= 1; dy++) {
    for (var dx = -1; dx <= 1; dx++) {
      // Ngoài tile chỉ xảy ra trong halo; lõi luôn đủ lân cận.
      let q = clamp(p + vec2<i32>(dx, dy), vec2<i32>(0), size - 1);
      let c = cfa_color(q);
      if (textureLoad(m, q, 0).r >= A.clip_frac * U.wb_ref[c]) {
        bits |= 1u << c;
      }
    }
  }
  textureStore(out, p, vec4<f32>(textureLoad(rgb, p, 0).rgb / U.wb_ref.rgb, f32(bits)));
}
