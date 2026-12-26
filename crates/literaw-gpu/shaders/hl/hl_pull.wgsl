// SPEC-P05 T-P05-09 — push-pull bước pull 2×2 cho trường sắc độ (Gortler et al. 1996, plan §3).
// CPU ref: literaw_core::nodes::highlight::opposed::Field::push_pull.

@group(0) @binding(0) var<uniform> P : HlPass;
@group(0) @binding(1) var<storage, read_write> cells : array<vec4<f32>>;

@compute @workgroup_size(8, 8)
fn hl_pull(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= P.coarse.size)) {
    return;
  }
  let base = gid.xy * 2u;
  var acc = vec4<f32>(0.0);
  for (var dy = 0u; dy < 2u; dy = dy + 1u) {
    for (var dx = 0u; dx < 2u; dx = dx + 1u) {
      let p = base + vec2<u32>(dx, dy);
      if (all(p < P.fine.size)) {
        acc += 0.25 * cells[cell_index(P.fine, p)];
      }
    }
  }
  cells[cell_index(P.coarse, gid.xy)] = acc;
}
