// SPEC-R02 REQ-R02-14, blemish-rules.md §7. Only the low band moves, so texture stays.
struct DarkCircleUniforms {
  size: vec2<u32>,
  amount: f32,
  opacity: f32,
  reference_left: vec4<f32>,
  reference_right: vec4<f32>,
}

struct DarkCircleSample {
  low: vec3<f32>,
  left: f32,
  right: f32,
}

@group(0) @binding(0) var<uniform> params: DarkCircleUniforms;
@group(0) @binding(1) var<storage, read> rgba: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read> samples: array<DarkCircleSample>;
@group(0) @binding(3) var<storage, read_write> output: array<vec4<u32>>;

fn correct(src: vec4<u32>, field: DarkCircleSample) -> vec4<u32> {
  let alpha = max(field.left, field.right);
  if (alpha <= 0.0) {
    return src;
  }
  let side = select(params.reference_left, params.reference_right, field.right > field.left);
  let gap = side.xyz - field.low;
  let strength = params.amount * alpha;
  let delta = vec3<f32>(min(strength * 0.8 * max(gap.x, 0.0), 0.10), strength * 0.6 * gap.yz);
  if (all(delta == vec3<f32>(0.0))) {
    return src;
  }
  let lab = oklab_from_rec2020(bitcast<vec3<f32>>(src.xyz)) + params.opacity * delta;
  return vec4<u32>(bitcast<vec3<u32>>(rec2020_from_oklab(lab)), src.w);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= params.size)) {
    return;
  }
  let i = id.y * params.size.x + id.x;
  output[i] = correct(rgba[i], samples[i]);
}
