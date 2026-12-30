// SPEC-R03 REQ-R03-05, CHG-0088. Detail is the redder of the two normalized blurs.
struct ChromaSample {
  fine: vec2<f32>,
  coarse: vec2<f32>,
  flush: f32,
  face_alpha: f32,
  body_alpha: f32,
  valid: u32,
}

struct RednessUniforms {
  size: vec2<u32>,
  amount: f32,
  opacity: f32,
  sigma_a: f32,
  keep_flush: f32,
  pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> params: RednessUniforms;
@group(0) @binding(1) var<uniform> drt: DrtParams;
@group(0) @binding(2) var<storage, read> rgba: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> n15_input: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> samples: array<ChromaSample>;
@group(0) @binding(5) var<storage, read_write> output: array<vec4<u32>>;

const LUMA = vec3<f32>(0.2627, 0.6780, 0.0593);

fn redness_gate(base: vec2<f32>, detail: vec2<f32>, flush: f32) -> f32 {
  let excess = detail.x - base.x - 0.5 * params.sigma_a;
  if (excess <= 0.0) {
    return 0.0;
  }
  let cross_ab = detail.x * base.y - detail.y * base.x;
  let dot_ab = dot(detail, base);
  if (cross_ab == 0.0 && dot_ab == 0.0) {
    return 0.0;
  }
  let hue_gap = degrees(atan2(cross_ab, dot_ab));
  let limit = 2.0 * params.sigma_a;
  var excess_gate = 1.0;
  if (limit > 1.1920929e-7) {
    excess_gate = smoothstep(0.0, limit, excess);
  } else if (excess < limit) {
    excess_gate = 0.0;
  }
  return excess_gate * smoothstep(1.0, 4.0, hue_gap) * (1.0 - params.keep_flush * flush);
}

fn correct(src: vec4<u32>, reference_rgb: vec3<f32>, field: ChromaSample) -> vec4<u32> {
  if (field.valid == 0u || field.face_alpha <= 0.0) {
    return src;
  }
  let omega = redness_gate(field.coarse, field.fine, field.flush);
  if (omega == 0.0) {
    return src;
  }
  let weight = params.opacity * protect_weight(reference_rgb, field.face_alpha, drt);
  let strength = params.amount * 0.85 * weight * omega;
  if (strength == 0.0) {
    return src;
  }
  let rgb = bitcast<vec3<f32>>(src.xyz);
  let lab = oklab_from_rec2020(rgb);
  let floor_a = field.coarse.x;
  let before = dot(rgb, LUMA);
  if (!(lab.y > floor_a && before > 0.0)) {
    return src;
  }
  let delta = field.fine - field.coarse;
  var gain = min(strength, (lab.y - floor_a) / delta.x);
  var corrected = rgb;
  // Luminance restoration also scales a. Recheck the floor after scaling.
  for (var step = 0u; step < 3u; step++) {
    let candidate = rec2020_from_oklab(vec3<f32>(lab.x, lab.yz - gain * delta));
    corrected = candidate * (before / dot(candidate, LUMA));
    let after = oklab_from_rec2020(corrected).y;
    if (after >= floor_a) {
      break;
    }
    gain *= (lab.y - floor_a) / (lab.y - after);
  }
  return vec4<u32>(bitcast<vec3<u32>>(corrected), src.w);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= params.size)) {
    return;
  }
  let i = id.y * params.size.x + id.x;
  output[i] = correct(rgba[i], n15_input[i].xyz, samples[i]);
}
