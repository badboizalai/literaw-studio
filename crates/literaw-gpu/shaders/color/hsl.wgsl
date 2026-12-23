// SPEC-P07 T-P07-01 — layout uniform HSL (N11). Khớp byte với `HslParamsGpu`
// trong crates/literaw-core/src/nodes/hsl/mod.rs (test naga: TC-UNIT-HSL-006).
// T-P07-05 — hsl_apply (plan §2.3–2.4), bản GPU của `literaw_core::nodes::hsl::hsl_apply`.
// Chuyển Oklab ở caller (color_mega.wgsl) để dùng chung với vibsat_apply.

struct HslParams {                       // offset size
  centers : array<vec4<f32>, 2>,         //   0    32  c_k (độ) — 8 dải
  gap_pos : array<vec4<f32>, 2>,         //  32    32
  gap_neg : array<vec4<f32>, 2>,         //  64    32
  hue     : array<vec4<f32>, 2>,         //  96    32  D_k (độ)
  sat     : array<vec4<f32>, 2>,         // 128    32  s_k/100
  lum     : array<vec4<f32>, 2>,         // 160    32  E_L·l_k/100 (EV)
  consts  : vec4<f32>,                   // 192    16  (gate_lo, gate_hi, has_hsl, has_vibsat)
  vibsat  : vec4<f32>,                   // 208    16  (vibrance/100, saturation/100, 0, 0)
}                                        // size 224

@group(1) @binding(4) var<uniform> HP : HslParams;

fn wrap360(x: f32) -> f32 {
  return x - 360.0 * floor(x / 360.0);
}

// lab: Oklab; h: hue của lab (rad). Trả (L, a', b', EV): caller nhân RGB với 2^EV.
fn hsl_apply(lab: vec3<f32>, h: f32) -> vec4<f32> {
  let deg = wrap360(degrees(h));
  // Tâm tăng dần; hue trước tâm đầu thuộc đoạn quấn vòng [c_7, c_0).
  var k = 7u;
  for (var i = 0u; i < 8u; i++) {
    if (deg >= HP.centers[i / 4u][i % 4u]) {
      k = i;
    }
  }
  let n = (k + 1u) % 8u;
  let t = wrap360(deg - HP.centers[k / 4u][k % 4u]) / HP.gap_pos[k / 4u][k % 4u];
  let w = cos(1.57079632679 * t);
  let w0 = w * w;
  // (D°, s, EV) nội suy giữa dải k và k+1, nhân gate chroma.
  let a = vec3<f32>(HP.hue[k / 4u][k % 4u], HP.sat[k / 4u][k % 4u], HP.lum[k / 4u][k % 4u]);
  let b = vec3<f32>(HP.hue[n / 4u][n % 4u], HP.sat[n / 4u][n % 4u], HP.lum[n / 4u][n % 4u]);
  let m = smoothstep(HP.consts.x, HP.consts.y, length(lab.yz)) * (w0 * a + (1.0 - w0) * b);
  // Xoay (a, b) theo Δh thay vì dựng lại từ h: sai số atan2 của vendor không lọt vào màu.
  let dh = radians(m.x);
  let r = vec2<f32>(
    lab.y * cos(dh) - lab.z * sin(dh),
    lab.y * sin(dh) + lab.z * cos(dh),
  );
  return vec4<f32>(lab.x, max(1.0 + m.y, 0.0) * r, m.z);
}
