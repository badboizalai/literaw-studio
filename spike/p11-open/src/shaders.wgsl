@group(0) @binding(0) var mosaic: texture_2d<u32>;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(3) var<storage, read_write> packed: array<u32>;

fn m(p: vec2<i32>) -> f32 { return f32(textureLoad(mosaic, p, 0).r) / 16383.0; }

// Timing stand-ins: channel assignment ignores the real CFA phase.
@compute @workgroup_size(8, 8)
fn bin_bayer(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let p = vec2<i32>(id.xy) * 2;
  let g = 0.5 * (m(p + vec2(1, 0)) + m(p + vec2(0, 1)));
  textureStore(dst, id.xy, vec4(m(p), g, m(p + vec2(1, 1)), 1.0));
}

@compute @workgroup_size(8, 8)
fn bin_xtrans(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let p = vec2<i32>(id.xy) * 3;
  var c = vec3<f32>(0.0);
  for (var y = 0; y < 3; y++) {
    for (var x = 0; x < 3; x++) { c[(x + y) % 3] += m(p + vec2(x, y)) / 3.0; }
  }
  textureStore(dst, id.xy, vec4(c, 1.0));
}

fn s(p: vec2<i32>) -> vec4<f32> {
  return textureLoad(src, clamp(p, vec2(0), vec2<i32>(textureDimensions(src)) - 1), 0);
}

@compute @workgroup_size(8, 8)
fn down(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let p = vec2<i32>(id.xy) * 2;
  textureStore(dst, id.xy, 0.25 * (s(p) + s(p + vec2(1, 0)) + s(p + vec2(0, 1)) + s(p + vec2(1, 1))));
}

@compute @workgroup_size(8, 8)
fn k_exposure(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  textureStore(dst, id.xy, s(vec2<i32>(id.xy)) * vec4(2.1, 1.0, 1.6, 1.0) * exp2(0.3));
}

@compute @workgroup_size(8, 8)
fn k_tone(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let m3 = mat3x3<f32>(1.6, -0.2, 0.0, -0.5, 1.4, -0.4, -0.1, -0.2, 1.4);
  let c = max(m3 * s(vec2<i32>(id.xy)).rgb, vec3(0.0));
  textureStore(dst, id.xy, vec4(pow(c, vec3(0.8)) / (1.0 + c), 1.0));
}

@compute @workgroup_size(8, 8)
fn k_sat(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let c = s(vec2<i32>(id.xy)).rgb;
  let l = dot(c, vec3(0.2627, 0.678, 0.0593));
  textureStore(dst, id.xy, vec4(mix(vec3(l), c, 1.2), 1.0));
}

// Two 5x5 spatial passes stand in for denoise and sharpen.
@compute @workgroup_size(8, 8)
fn k_blur(@builtin(global_invocation_id) id: vec3<u32>) {
  if (any(id.xy >= textureDimensions(dst))) { return; }
  let p = vec2<i32>(id.xy);
  let c = s(p).rgb;
  var sum = vec3<f32>(0.0);
  var w = 0.0;
  for (var y = -2; y <= 2; y++) {
    for (var x = -2; x <= 2; x++) {
      let v = s(p + vec2(x, y)).rgb;
      let k = exp(-dot(v - c, v - c) * 20.0 - f32(x * x + y * y) * 0.2);
      sum += v * k;
      w += k;
    }
  }
  textureStore(dst, id.xy, vec4(sum / w, 1.0));
}

@compute @workgroup_size(8, 8)
fn pack(@builtin(global_invocation_id) id: vec3<u32>) {
  let d = textureDimensions(src);
  if (any(id.xy >= d)) { return; }
  packed[id.y * d.x + id.x] = pack4x8unorm(textureLoad(src, id.xy, 0));
}
