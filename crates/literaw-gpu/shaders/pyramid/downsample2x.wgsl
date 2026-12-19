// SPEC-P11 T-P11-02 — Thu nhỏ 2× bằng trung bình 2×2 trong linear (REQ-P11-01, IMP-PIPE-006).
// Đầu ra ceil(w/2) × ceil(h/2); cạnh lẻ lặp pixel biên.
// Khớp `downsample2x` trong `crates/literaw-core/src/pyramid/cpu_ref.rs`.

@group(0) @binding(0) var src : texture_2d<f32>;
@group(0) @binding(1) var dst : texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn downsample2x(@builtin(global_invocation_id) gid : vec3<u32>) {
  if (any(gid.xy >= textureDimensions(dst))) {
    return;
  }
  let last = vec2<i32>(textureDimensions(src)) - vec2<i32>(1);
  let p = vec2<i32>(gid.xy) * 2;
  let q = min(p + vec2<i32>(1), last);
  let sum = textureLoad(src, p, 0) + textureLoad(src, vec2<i32>(q.x, p.y), 0)
    + textureLoad(src, vec2<i32>(p.x, q.y), 0) + textureLoad(src, q, 0);
  textureStore(dst, vec2<i32>(gid.xy), sum * 0.25);
}
