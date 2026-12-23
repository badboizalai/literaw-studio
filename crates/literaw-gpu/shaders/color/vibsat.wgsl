// SPEC-P05 T-P05-19 — vibsat_apply (REQ-P05-17b), bản GPU của literaw_core::ops::vibsat::apply.
// Thư viện không binding/entry point: nối sau color/common.wgsl (SkinBand, skin_weight, VibSatParams, vibsat_chroma).
// Đầu vào (L, C, h rad) trên OkLCh; L và h giữ nguyên, trả về C'. Chuyển Oklab ở caller (N11, T-P04-10).

fn vibsat_apply(lch: vec3<f32>, sb: SkinBand, p: VibSatParams) -> f32 {
  return vibsat_chroma(lch.y, skin_weight(lch, sb), p);
}
