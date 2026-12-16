// SPEC-P05 — Layout uniform/binding + hàm WGSL dùng chung. Status: Draft.
// Đích: crates/literaw-gpu/shaders/{color/drt.wgsl, color/skin.wgsl, color/vibsat.wgsl, hl/*.wgsl, tone/*.wgsl, presence/*.wgsl}.
// Rust: #[repr(C)] + bytemuck (tone_types.rs); offset kiểm bằng naga reflect (TC-UNIT-TONE-005).
// mat3x3<f32> trong uniform: 3 cột × vec3 đệm 16 B ⇒ size 48, align 16. Mọi struct là bội 16 B.

// ───────────────────────────── DRT v1 (plan §7) — binding(0) của N18 (SPEC-P04 OutputParams) ─────────────────────────────
struct DrtParams {                       // offset size
  m_in       : mat3x3<f32>,              //   0    48  inset: (1−s)·I + s·1·wᵀ
  m_in_inv   : mat3x3<f32>,              //  48    48  outset
  curve      : vec4<f32>,                //  96    16  (c, k^c, 1/c, k)
  misc       : vec4<f32>,                // 112    16  (grey, y_max = 1−2⁻¹⁰, version = 1, 0)
}                                        // size 128

fn drt_t(x: vec3<f32>, cv: vec4<f32>) -> vec3<f32> {
  let xc = pow(max(x, vec3<f32>(1e-20)), vec3<f32>(cv.x));    // WGSL pow(0, y) không xác định ⇒ sàn 1e-20 (CPU ref dùng cùng sàn)
  return xc / (xc + vec3<f32>(cv.y));
}
fn drt_t_inv(y: vec3<f32>, cv: vec4<f32>, y_max: f32) -> vec3<f32> {
  let yc = clamp(y, vec3<f32>(0.0), vec3<f32>(y_max));
  return vec3<f32>(cv.w) * pow(yc / (vec3<f32>(1.0) - yc), vec3<f32>(cv.z));
}
fn drt_forward(x: vec3<f32>, d: DrtParams) -> vec3<f32> {
  return d.m_in_inv * drt_t(d.m_in * x, d.curve);
}
fn drt_inverse(y: vec3<f32>, d: DrtParams) -> vec3<f32> {
  return d.m_in_inv * drt_t_inv(d.m_in * y, d.curve, d.misc.y);
}

// ───────────────────────────── Highlight reconstruction — giai đoạn H trong N04 (plan §3) ─────────────────────────────
struct HlParams {                        // offset size
  clip_level : vec4<f32>,                //   0    16  (L_R, L_G, L_B, L_min) — 0.995·wb_ref
  ring       : vec4<f32>,                //  16    16  (ring_lo 0.25, ring_hi 0.9, blend_lo 0.95, max_gain 8)
  field_size : vec4<u32>,                //  32    16  (w¼, h¼, scale 4, method 0 off|1 clip|2 opposed)
  roi_origin : vec4<u32>,                //  48    16  (x, y) tile trong toạ độ L0; zw = 0
}                                        // size 64
// hl_apply.wgsl:
// @group(0) @binding(0) var<uniform> HP : HlParams;
// @group(0) @binding(1) var src   : texture_2d<f32>;                       // camera × wb_ref, rgba16float (A = clip bits)
// @group(0) @binding(2) var field : texture_2d<f32>;                       // ĉ (1/4 res) rgba16float
// @group(0) @binding(3) var fsamp : sampler;                               // linear, clamp-to-edge
// @group(0) @binding(4) var dst   : texture_storage_2d<rgba16float, write>;
// @compute @workgroup_size(16, 16)
// hl_ring / hl_pull / hl_push: @workgroup_size(8, 8), rgba32float pyramid (mỗi mức 1 dispatch).

// ───────────────────────────── Tone vùng — N08 (plan §4) ─────────────────────────────
struct ToneParams {                      // offset size
  amps     : vec4<f32>,                  //   0    16  (A_h, A_s, A_w, A_b) EV
  w_hs     : vec4<f32>,                  //  16    16  (h_lo −1, h_hi 3, s_lo −5, s_hi 0)
  w_wb     : vec4<f32>,                  //  32    16  (w_lo 2, w_hi 7, b_lo −8, b_hi −3)
  contrast : vec4<f32>,                  //  48    16  (κ, φ_lo 2, φ_hi 6, gain_clamp_log2 8)
  luma     : vec4<f32>,                  //  64    16  (0.2627, 0.6780, 0.0593, grey 0.1845)
  grid     : vec4<f32>,                  //  80    16  (1/w_coef, 1/h_coef, s, level_scale)
  roi      : vec4<u32>,                  //  96    16  (origin x, y @level, full w, full h)
}                                        // size 112
// tone_apply.wgsl:
// @group(0) @binding(0) var<uniform> TP : ToneParams;
// @group(0) @binding(1) var src  : texture_2d<f32>;                        // working rgba16float
// @group(0) @binding(2) var coef : texture_2d<f32>;                        // (ā, b̄) rg32float — guided; llf: ℓ1 r32float
// @group(0) @binding(3) var csamp: sampler;                                // linear, clamp-to-edge (rg32float cần feature FLOAT32_FILTERABLE ⇒ nếu thiếu: bilinear thủ công)
// @group(0) @binding(4) var dst  : texture_storage_2d<rgba16float, write>;
// override TONE_METHOD : u32 = 0u;   // 0 guided | 1 llf
// @compute @workgroup_size(16, 16)
// box_h: @workgroup_size(256,1,1) var<workgroup> row : array<vec2<f32>, 288>;   // r_s ≤ 16
// box_v: @workgroup_size(16,16,1) var<workgroup> col : array<vec2<f32>, 768>;   // (16+32)×16
// llf_*: @workgroup_size(8, 8), kernel 5-tap [1 4 6 4 1]/16.

fn ss(a: f32, b: f32, x: f32) -> f32 { return smoothstep(a, b, x); }   // WGSL smoothstep(low, high, x) — Hermite
fn tone_delta_hs(base: f32, tp: ToneParams) -> f32 {
  return tp.amps.x * ss(tp.w_hs.x, tp.w_hs.y, base) + tp.amps.y * (1.0 - ss(tp.w_hs.z, tp.w_hs.w, base));
}
fn contrast_phi(u: f32, lo: f32, hi: f32) -> f32 {                     // ∫(1 − ss(lo,hi,·)), lo=2, hi=6
  if (u <= lo) { return u; }
  let w = hi - lo;
  let t = min((u - lo) / w, 1.0);
  return lo + w * (t - t * t * t + 0.5 * t * t * t * t);
}
fn tone_pointwise(l1: f32, tp: ToneParams) -> f32 {
  let l2 = l1 + tp.amps.z * ss(tp.w_wb.x, tp.w_wb.y, l1) + tp.amps.w * (1.0 - ss(tp.w_wb.z, tp.w_wb.w, l1));
  return l2 + tp.contrast.x * sign(l2) * contrast_phi(abs(l2), tp.contrast.y, tp.contrast.z);
}
fn tone_gain(l: f32, l3: f32, tp: ToneParams) -> f32 {
  let g = clamp(l3 - l, -tp.contrast.w, tp.contrast.w);
  return exp2(g);
}
fn log_lum(rgb: vec3<f32>, tp: ToneParams) -> f32 {
  let y = dot(rgb, tp.luma.xyz);
  return log2(max(y, exp2(-20.0)) / tp.luma.w);
}

// ───────────────────────────── Presence — N10 (plan §5) ─────────────────────────────
struct PresenceParams {                  // offset size
  k      : vec4<f32>,                    //   0    16  (k_tex, k_clar, d = dehaze/100, skin_protect 0|1)
  tex    : vec4<f32>,                    //  16    16  (σ₁ px, σ₂ px, edge_tau 0.25, gain_clamp_log2 4)
  clar   : vec4<f32>,                    //  32    16  (mid_sigma 2.5, protect_factor 0.5, 0, 0)
  haze   : vec4<f32>,                    //  48    16  (norm_s, ω 0.95, t0 0.1, neg_veil 0.5)
  atmos  : vec4<f32>,                    //  64    16  (A_r, A_g, A_b, 0)
  skin   : vec4<f32>,                    //  80    16  (h_center rad, h_core rad, h_edge rad, 0)
  skin_c : vec4<f32>,                    //  96    16  (c_lo0, c_lo1, c_hi0, c_hi1)
  skin_l : vec4<f32>,                    // 112    16  (l_lo0, l_lo1, l_hi0, l_hi1)
  grid   : vec4<f32>,                    // 128    16  (1/w_coef, 1/h_coef, s, level_scale)
  roi    : vec4<u32>,                    // 144    16
}                                        // size 160
// presence_apply.wgsl:
// @group(0) @binding(0) var<uniform> PP : PresenceParams;
// @group(0) @binding(1) var src      : texture_2d<f32>;                    // working rgba16float
// @group(0) @binding(2) var clar_ab  : texture_2d<f32>;                    // (ā, b̄) clarity rg32float
// @group(0) @binding(3) var haze_ab  : texture_2d<f32>;                    // (ā, b̄) guided(dc) rg32float
// @group(0) @binding(4) var tex_dog  : texture_2d<f32>;                    // D_t r32float (cùng tile)
// @group(0) @binding(5) var lsamp    : sampler;
// @group(0) @binding(6) var dst      : texture_storage_2d<rgba16float, write>;
// override HAS_DEHAZE : bool; override HAS_CLARITY : bool; override HAS_TEXTURE : bool; override SKIN_PROTECT : bool;
// @compute @workgroup_size(16, 16)

// ───────────────────────────── Skin weight + Vibrance/Saturation (plan §6) — fn dùng ở N10, N11 (P07) ─────────────────────────────
struct SkinBand { h: vec4<f32>, c: vec4<f32>, l: vec4<f32> }           // như PresenceParams.skin/skin_c/skin_l
fn hue_dist(a: f32, b: f32) -> f32 {                                    // rad, ∈ [0, π]
  let d = abs(a - b) % 6.28318530718;
  return min(d, 6.28318530718 - d);
}
fn skin_weight(lch: vec3<f32>, sb: SkinBand) -> f32 {                  // lch = (L, C, h rad) Oklab
  let wh = 1.0 - smoothstep(sb.h.y, sb.h.z, hue_dist(lch.z, sb.h.x));
  let wc = smoothstep(sb.c.x, sb.c.y, lch.y) * (1.0 - smoothstep(sb.c.z, sb.c.w, lch.y));
  let wl = smoothstep(sb.l.x, sb.l.y, lch.x) * (1.0 - smoothstep(sb.l.z, sb.l.w, lch.x));
  return wh * wc * wl;
}

struct VibSatParams {                    // offset size — nhúng vào uniform N11 (SPEC-P07)
  vs      : vec4<f32>,                   //   0    16  (vib/100, sat/100, c_ref 0.25, vib_pow 1.5)
  protect : vec4<f32>,                   //  16    16  (vib_skin_protect 0.8, 0, 0, 0)
}                                        // size 32
// oklab_from_rec2020 / rec2020_from_oklab: SPEC-P04 color/oklab.wgsl (cbrt đa thức xác định).
fn vibsat_chroma(c: f32, w_skin: f32, p: VibSatParams) -> f32 {
  let v = p.vs.x * pow(1.0 - min(c / p.vs.z, 1.0), p.vs.w) * (1.0 - p.protect.x * w_skin);
  let c1 = c * (1.0 + v);                // vibrance trước
  return max(c1 * (1.0 + p.vs.y), 0.0);  // saturation sau; s = −1 ⇒ 0 (xám)
}
