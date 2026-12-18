// SPEC-P05 T-P05-01 — layout uniform dùng chung cho DRT v1, SkinBand và VibSat (N18, N10, N11).
// Khớp byte với `DrtParamsGpu`, `VibSatParamsGpu` trong crates/literaw-core/src/nodes/wb.rs
// (test naga: TC-UNIT-TONE-005).

struct DrtParams {                       // offset size
  m_in       : mat3x3<f32>,              //   0    48  inset: (1-s)*I + s*1*w^T
  m_in_inv   : mat3x3<f32>,              //  48    48  outset
  curve      : vec4<f32>,                //  96    16  (c, k^c, 1/c, k)
  misc       : vec4<f32>,                // 112    16  (grey, y_max = 1-2^-10, version = 1, 0)
}                                        // size 128

fn drt_t(x: vec3<f32>, cv: vec4<f32>) -> vec3<f32> {
  let xc = pow(max(x, vec3<f32>(1e-20)), vec3<f32>(cv.x));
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

struct SkinBand {
  h : vec4<f32>,
  c : vec4<f32>,
  l : vec4<f32>,
}

fn hue_dist(a: f32, b: f32) -> f32 {
  let d = abs(a - b) % 6.28318530718;
  return min(d, 6.28318530718 - d);
}

fn skin_weight(lch: vec3<f32>, sb: SkinBand) -> f32 {
  let wh = 1.0 - smoothstep(sb.h.y, sb.h.z, hue_dist(lch.z, sb.h.x));
  let wc = smoothstep(sb.c.x, sb.c.y, lch.y) * (1.0 - smoothstep(sb.c.z, sb.c.w, lch.y));
  let wl = smoothstep(sb.l.x, sb.l.y, lch.x) * (1.0 - smoothstep(sb.l.z, sb.l.w, lch.x));
  return wh * wc * wl;
}

struct VibSatParams {                    // offset size
  vs      : vec4<f32>,                   //   0    16  (vib/100, sat/100, c_ref 0.25, vib_pow 1.5)
  protect : vec4<f32>,                   //  16    16  (vib_skin_protect 0.8, 0, 0, 0)
}                                        // size 32

fn vibsat_chroma(c: f32, w_skin: f32, p: VibSatParams) -> f32 {
  let v = p.vs.x * pow(1.0 - min(c / p.vs.z, 1.0), p.vs.w) * (1.0 - p.protect.x * w_skin);
  let c1 = c * (1.0 + v);
  return max(c1 * (1.0 + p.vs.y), 0.0);
}
