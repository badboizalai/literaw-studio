// SPEC-P05 T-P05-09 — trường sắc độ vòng biên ở 1/scale độ phân giải (plan §3); ghép sau hl/common.wgsl.
// CPU ref: literaw_core::nodes::highlight::opposed.

@group(0) @binding(0) var<uniform> HP : HlParams;
@group(0) @binding(1) var src : texture_2d<f32>; // camera × wb_ref, A = clip bits (0..7)
@group(0) @binding(2) var<storage, read_write> cells : array<vec4<f32>>; // (ω·c, ω)

@compute @workgroup_size(16, 16)
fn hl_ring(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= HP.field_size.xy)) {
    return;
  }
  let src_dim = textureDimensions(src);
  let scale = max(HP.field_size.z, 1u);
  let inv_area = 1.0 / f32(scale * scale);
  let l_min = HP.clip_level.w;
  let base = gid.xy * scale;

  var acc_rgb = vec3<f32>(0.0);
  var acc_w = 0.0;

  for (var dy = 0u; dy < scale; dy = dy + 1u) {
    let y = base.y + dy;
    if (y >= src_dim.y) {
      continue;
    }
    for (var dx = 0u; dx < scale; dx = dx + 1u) {
      let x = base.x + dx;
      if (x >= src_dim.x) {
        continue;
      }
      let px = textureLoad(src, vec2<u32>(x, y), 0);
      let finite = all((bitcast<vec4<u32>>(px) & vec4<u32>(0x7fffffffu)) < vec4<u32>(0x7f800000u));
      if (!finite || px.a >= 0.5) {
        continue;
      }
      let mean = (px.r + px.g + px.b) / 3.0;
      let rel = mean / l_min;
      if (rel >= HP.ring.x && rel <= 1.0 && mean > 0.0) {
        let w = smoothstep(HP.ring.x, HP.ring.y, rel) * inv_area;
        acc_rgb += w * (px.rgb / mean);
        acc_w += w;
      }
    }
  }

  cells[gid.y * HP.field_size.x + gid.x] = vec4<f32>(acc_rgb, acc_w);
}
