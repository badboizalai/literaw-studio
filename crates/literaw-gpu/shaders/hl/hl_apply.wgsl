// SPEC-P05 T-P05-07 — áp highlight reconstruction trên tile (plan §3); ghép sau hl/common.wgsl.
// CPU ref: literaw_core::nodes::highlight::clip. Binding 2, 3 (trường ĉ) dành cho `opposed` (T-P05-09).

@group(0) @binding(0) var<uniform> HP : HlParams;
@group(0) @binding(1) var src : texture_2d<f32>; // camera × wb_ref, A = clip bits
@group(0) @binding(4) var dst : texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(16, 16)
fn hl_apply(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= textureDimensions(dst))) {
    return;
  }
  var px = textureLoad(src, gid.xy, 0);
  if (HP.field_size.w == 1u && px.a > 0.0) {
    px = vec4<f32>(min(px.rgb, vec3<f32>(HP.clip_level.w)), px.a);
  }
  textureStore(dst, gid.xy, px);
}
