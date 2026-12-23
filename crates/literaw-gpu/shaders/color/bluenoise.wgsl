// SPEC-P04 T-P04-10 — ngưỡng blue-noise 64×64 tĩnh trong (0, 1) (assets/bluenoise64.r16).
// Thư viện không binding/entry point; `p` là toạ độ toàn ảnh để tile và full cho cùng bit.

fn blue_noise(mask: texture_2d<f32>, p: vec2<u32>) -> f32 {
  return textureLoad(mask, p % vec2<u32>(64u), 0).r;
}
