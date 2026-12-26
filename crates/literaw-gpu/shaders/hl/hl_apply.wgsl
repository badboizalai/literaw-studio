// SPEC-P05 T-P05-07 / T-P05-09 — áp highlight reconstruction trên tile (plan §3); ghép sau hl/common.wgsl.
// CPU ref: literaw_core::nodes::highlight::{clip, opposed}.

@group(0) @binding(0) var<uniform> HP : HlParams;
@group(0) @binding(1) var src   : texture_2d<f32>; // camera × wb_ref, A = clip bits (0..7)
@group(0) @binding(2) var field : texture_2d<f32>; // ĉ (1/4 res) rgba16float
@group(0) @binding(3) var fsamp : sampler;         // linear, clamp-to-edge
@group(0) @binding(4) var dst   : texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16)
fn hl_apply(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= textureDimensions(dst))) {
    return;
  }
  let raw = textureLoad(src, gid.xy, 0);
  let finite = (bitcast<vec3<u32>>(raw.rgb) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u);
  let rgb_fin = select(vec3<f32>(0.0), raw.rgb, finite);
  let out_of_f16 = abs(rgb_fin) > vec3<f32>(HL_F16_MAX);
  var rgb = select(rgb_fin, clamp(rgb_fin, vec3<f32>(-HL_F16_MAX), vec3<f32>(HL_F16_MAX)), out_of_f16);
  let a_finite = (bitcast<u32>(raw.a) & 0x7fffffffu) < 0x7f800000u;
  let alpha_ch = select(0.0, raw.a, a_finite);

  let method = HP.field_size.w;
  if (method == 1u && alpha_ch > 0.0) {
    rgb = min(rgb, vec3<f32>(HP.clip_level.w));
  } else if (method == 2u && alpha_ch > 0.0) {
    let bits = u32(round(clamp(alpha_ch, 0.0, 7.0))) & 7u;
    if (bits != 0u) {
      let scale_f = f32(max(HP.field_size.z, 1u));
      let fdim = vec2<f32>(textureDimensions(field));
      let uv = (vec2<f32>(HP.roi_origin.xy + gid.xy) + vec2<f32>(0.5)) / (scale_f * fdim);
      let chroma = textureSampleLevel(field, fsamp, uv, 0.0).rgb;

      let levels = HP.clip_level.rgb;
      let clip_mask = vec3<bool>((bits & 1u) != 0u, (bits & 2u) != 0u, (bits & 4u) != 0u);

      var unclipped = 0.0;
      var unclipped_chroma = 0.0;
      var peak = 0.0;
      if (!clip_mask.x) {
        unclipped += rgb.r;
        unclipped_chroma += chroma.r;
      } else {
        peak = max(peak, rgb.r / max(levels.r, HL_EPS));
      }
      if (!clip_mask.y) {
        unclipped += rgb.g;
        unclipped_chroma += chroma.g;
      } else {
        peak = max(peak, rgb.g / max(levels.g, HL_EPS));
      }
      if (!clip_mask.z) {
        unclipped += rgb.b;
        unclipped_chroma += chroma.b;
      } else {
        peak = max(peak, rgb.b / max(levels.b, HL_EPS));
      }

      var s : f32;
      if (bits == 7u) {
        let r0 = rgb.r / max(chroma.r, HL_EPS);
        let r1 = rgb.g / max(chroma.g, HL_EPS);
        let r2 = rgb.b / max(chroma.b, HL_EPS);
        s = max(max(r0, r1), max(r2, 0.0));
      } else {
        s = unclipped / max(unclipped_chroma, HL_EPS);
      }

      let blend = smoothstep(HP.ring.z, 1.0, peak);
      let cap = min(HP.ring.w * levels, vec3<f32>(HL_F16_MAX));
      let goal = min(vec3<f32>(s) * chroma, cap);
      let blended = min(rgb + vec3<f32>(blend) * (goal - rgb), goal);
      let apply_ch = clip_mask & (goal > rgb);
      rgb = select(rgb, blended, apply_ch);
    }
  }
  textureStore(dst, gid.xy, vec4<f32>(rgb, alpha_ch));
}
