// SPEC-M01 N14: ordered pointwise adjustments over prepared alpha planes.
struct LocalPointwise {
  tone: ToneParams,
  wb: array<vec4<f32>, 3>,
  color: vec4<f32>,
  controls: vec4<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba32float, write>;
@group(0) @binding(2) var<storage, read> layers: array<LocalPointwise>;
@group(0) @binding(3) var<storage, read> alpha: array<f32>;

fn local_adjust(rgb: vec3<f32>, p: LocalPointwise) -> vec3<f32> {
  var out = rgb;
  if (p.controls.z != 0.0) {
    out = vec3<f32>(dot(p.wb[0].xyz, out), dot(p.wb[1].xyz, out), dot(p.wb[2].xyz, out));
  }
  out *= p.controls.x;
  if (p.controls.y != 0.0) {
    let ell = log_lum(out, p.tone);
    let adjusted = tone_pointwise(ell + tone_delta_hs(ell, p.tone), p.tone);
    out *= tone_gain(ell, adjusted, p.tone);
  }
  if (any(p.color.xyz != vec3<f32>(0.0))) {
    let lab = oklab_from_rec2020(out);
    // P05 vibsat_chroma with vibrance = 0 gives C' = C * (1 + saturation).
    out = rec2020_from_oklab(vec3<f32>(lab.x, lab.yz * (1.0 + p.color.x) + lab.x * p.color.yz));
  }
  return out;
}

@compute @workgroup_size(16, 16)
fn n14_local(@builtin(global_invocation_id) gid: vec3<u32>) {
  let size = textureDimensions(src);
  if (any(gid.xy >= size)) {
    return;
  }
  let coord = vec2<i32>(gid.xy);
  let source = textureLoad(src, coord, 0);
  var rgb = source.rgb;
  let pixel = gid.y * size.x + gid.x;
  let area = size.x * size.y;
  for (var i = 0u; i < arrayLength(&layers); i += 1u) {
    let a = alpha[i * area + pixel];
    if (a > 0.0) {
      rgb += min(a, 1.0) * (local_adjust(rgb, layers[i]) - rgb);
    }
  }
  textureStore(dst, coord, vec4<f32>(rgb, source.a));
}
