// N05+N06 (SPEC-P04 plan §3.3–3.4, §4): camera-native → ×wb_mul → cam_to_work → nén gamut → working.
// Ghép sau color/common.wgsl. Cùng công thức với `color_base_px` (literaw-core).

@group(0) @binding(0) var<uniform> CB : ColorBaseParams;
@group(0) @binding(1) var src : texture_2d<f32>;
@group(0) @binding(2) var dst : texture_storage_2d<rgba16float, write>;

const F16_MAX = 65504.0;

// `a` = kênh lớn nhất, > 0. So sánh ở dạng nhân để không chia cho `a` bị GPU làm tròn về 0.
fn compress_channel(c: f32, a: f32) -> f32 {
  let r = a - c;
  if (r <= CB.gc_t * a) {
    return c;
  }
  if (r >= CB.gc_l * a) {
    return 0.0; // d ≥ L: kẹp có chủ đích (plan §3.4)
  }
  let x = max(r / a - CB.gc_t, 0.0);
  let d = CB.gc_t + x / pow(1.0 + pow(x / CB.gc_s, CB.gc_p), 1.0 / CB.gc_p);
  return max(c, a - min(d, 1.0) * a);
}

fn gamut_compress(c: vec3<f32>) -> vec3<f32> {
  let a = max(c.r, max(c.g, c.b));
  if (a <= 0.0) {
    return vec3<f32>(0.0);
  }
  return vec3<f32>(compress_channel(c.r, a), compress_channel(c.g, a), compress_channel(c.b, a));
}

@compute @workgroup_size(16, 16, 1)
fn color_base(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  let cam = clamp(textureLoad(src, id.xy, 0).rgb, vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX));
  let work = gamut_compress(CB.cam_to_work * (cam * CB.wb_mul.rgb));
  textureStore(dst, id.xy, vec4<f32>(min(work * CB.exposure_gain, vec3<f32>(F16_MAX)), 1.0));
}
