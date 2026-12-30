// SPEC-R03 REQ-R03-02..04. Normalized Gaussian bands and reference are prepared on the host.
struct ChromaSample {
  fine: vec2<f32>,
  coarse: vec2<f32>,
  flush: f32,
  face_alpha: f32,
  body_alpha: f32,
  valid: u32,
}

struct EvenUniforms {
  size: vec2<u32>,
  amount: f32,
  opacity: f32,
  reference: vec2<f32>,
  keep_flush: f32,
  pad: f32,
  body_shift: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: EvenUniforms;
@group(0) @binding(1) var<uniform> drt: DrtParams;
// Use raw bits for exact identity and alpha preservation.
@group(0) @binding(2) var<storage, read> rgba: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> n15_input: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> samples: array<ChromaSample>;
@group(0) @binding(5) var<storage, read_write> output: array<vec4<u32>>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= params.size)) {
    return;
  }
  let i = id.y * params.size.x + id.x;
  let src = rgba[i];
  let field = samples[i];
  let reference_rgb = n15_input[i].xyz;
  var delta = vec3<f32>(0.0);
  if (field.face_alpha > 0.0 && field.valid != 0u && params.amount > 0.0) {
    let weight = params.opacity * protect_weight(reference_rgb, field.face_alpha, drt);
    let band = field.fine - field.coarse;
    let phi = 1.0 - select(0.0, params.keep_flush * field.flush, band.x > 0.0);
    delta = vec3<f32>(0.0, -weight * params.amount *
      (0.8 * phi * band + 0.5 * (field.coarse - params.reference)));
  }
  if (field.body_alpha > 0.0 && any(params.body_shift.xyz != vec3<f32>(0.0))) {
    let weight = params.opacity * protect_weight(reference_rgb, field.body_alpha, drt);
    delta += weight * params.body_shift.xyz;
  }
  if (all(delta == vec3<f32>(0.0))) {
    output[i] = src;
    return;
  }
  let lab = oklab_from_rec2020(bitcast<vec3<f32>>(src.xyz));
  let rgb = rec2020_from_oklab(lab + delta);
  output[i] = vec4<u32>(bitcast<vec3<u32>>(rgb), src.w);
}
