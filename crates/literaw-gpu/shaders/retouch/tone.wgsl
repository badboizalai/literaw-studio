// SPEC-R03 REQ-R03-06..09. The canonical ROI solve supplies one effective Amount.
struct ToneUniforms {
  size: vec2<u32>,
  amount: f32,
  q90_l: f32,
  preset: vec4<f32>,
  max_dh_ab: f32,
  min_c_ratio: f32,
  max_c_ratio: f32,
  c_floor_ok: f32,
}

@group(0) @binding(0) var<uniform> params: ToneUniforms;
@group(0) @binding(1) var<uniform> drt: DrtParams;
@group(0) @binding(2) var<storage, read> rgba: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> n15_input: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> alpha: array<f32>;
@group(0) @binding(5) var<storage, read_write> output: array<vec4<u32>>;

// MT-1: apply the display transform, then compute the D50 chroma coordinates.
fn measured_ab(rgb: vec3<f32>) -> vec2<f32> {
  let display_rgb = drt_forward(rgb, drt);
  let xyz = SKIN_RGB_TO_XYZ_N * display_rgb;
  let f = skin_lab_f(xyz);
  return vec2<f32>(
    500.0 * skin_f_diff(xyz.x, xyz.y, f.x, f.y, dot(SKIN_ROW_A, display_rgb)),
    200.0 * skin_f_diff(xyz.y, xyz.z, f.y, f.z, dot(SKIN_ROW_B, display_rgb)),
  );
}

fn tone_candidate(lch: vec3<f32>, strength: f32) -> vec3<f32> {
  let preset = params.preset;
  let candidate_l = lch.x * (1.0 + strength * preset.x / 70.0);
  var lightness = candidate_l;
  if (candidate_l > lch.x) {
    lightness = lch.x + (candidate_l - lch.x) * (1.0 - smoothstep(0.95, 1.0, lch.x));
  }
  if (lightness > params.q90_l && preset.w > 0.0) {
    lightness = params.q90_l + (lightness - params.q90_l) * (1.0 - preset.w * strength);
  }
  if (lch.x >= 1.0) {
    lightness = min(lch.x, lightness);
  }
  let chroma = max(lch.y * (1.0 + strength * (preset.z - 1.0)), min(lch.y, params.c_floor_ok));
  return vec3<f32>(lightness, chroma, lch.z + radians(strength * preset.y));
}

fn render_lch(lch: vec3<f32>) -> vec3<f32> {
  return rec2020_from_oklab(vec3<f32>(lch.x, lch.y * vec2<f32>(cos(lch.z), sin(lch.z))));
}

fn within_caps(before: vec2<f32>, lightness: f32, rgb: vec3<f32>) -> bool {
  if (lightness >= 1.0 && oklab_from_rec2020(rgb).x > lightness) {
    return false;
  }
  let after = measured_ab(rgb);
  let before_c = length(before);
  let after_c = length(after);
  if (before_c == 0.0) {
    return after_c == 0.0;
  }
  if (after_c < params.min_c_ratio * before_c || after_c > params.max_c_ratio * before_c) {
    return false;
  }
  let cross_ab = before.x * after.y - before.y * after.x;
  return abs(degrees(atan2(cross_ab, dot(before, after)))) <= params.max_dh_ab;
}

fn correct(src: vec4<u32>, reference_rgb: vec3<f32>, mask: f32) -> vec4<u32> {
  if (mask <= 0.0) {
    return src;
  }
  let strength = params.amount * protect_weight(reference_rgb, mask, drt);
  if (strength == 0.0) {
    return src;
  }
  let rgb = bitcast<vec3<f32>>(src.xyz);
  let lab = oklab_from_rec2020(rgb);
  let chroma = length(lab.yz);
  var hue = 0.0;
  if (chroma > 0.0) {
    hue = atan2(lab.z, lab.y);
  }
  let lch = vec3<f32>(lab.x, chroma, hue);
  let candidate = tone_candidate(lch, strength);
  let before = measured_ab(rgb);
  let full = render_lch(candidate);
  if (within_caps(before, lab.x, full)) {
    return vec4<u32>(bitcast<vec3<u32>>(full), src.w);
  }
  var output_bits = src;
  var accepted = 0.0;
  var rejected = 1.0;
  for (var step = 0u; step < 12u; step++) {
    let fraction = (accepted + rejected) * 0.5;
    let trial = render_lch(lch + fraction * (candidate - lch));
    if (within_caps(before, lab.x, trial)) {
      accepted = fraction;
      output_bits = vec4<u32>(bitcast<vec3<u32>>(trial), src.w);
    } else {
      rejected = fraction;
    }
  }
  return output_bits;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= params.size)) {
    return;
  }
  let i = id.y * params.size.x + id.x;
  output[i] = correct(rgba[i], n15_input[i].xyz, alpha[i]);
}
