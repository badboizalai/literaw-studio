// Color Mega-Pass (IMP-GPU-008): các point-op màu gộp một pass, Rec.2020 linear → Rec.2020 linear.
// N09 (SPEC-P06 T-P06-07): curve_apply.
// N11 (SPEC-P07 T-P07-05): vibsat_apply (P05) → hsl_apply, dùng chung một lần đổi Oklab.
// N12 (SPEC-P07 T-P07-09): grading_apply, sau N11.
// N13 (SPEC-P08 T-P08-08): look_apply, sau N12.
// Host và thứ tự ghép: src/megapass.rs. Tham chiếu CPU: `CurveNode`, `HslNode`, `GradingNode`,
// `LookResolved` (literaw-core).

@group(0) @binding(0) var src : texture_2d<f32>;
@group(0) @binding(1) var dst : texture_storage_2d<rgba16float, write>;
@group(1) @binding(0) var<uniform> drt : DrtParams;

// Host bật nhánh khi phần đó khác trung tính (REQ-P06-10, REQ-P07-08, REQ-P08-08).
override HAS_CURVE : bool = false;
override HAS_VIBSAT : bool = false;
override HAS_HSL : bool = false;
override HAS_GRADING : bool = false;
override HAS_LOOK : bool = false;

const F16_MAX = 65504.0;

// SKIN_BAND_V1 (góc đổi sang rad) và VIBSAT_CONSTS_V1 của literaw-core; `HslParams` không mang chúng.
const SKIN_BAND_V1 = SkinBand(
  vec4<f32>(1.01229096616, 0.24434609528, 0.59341194568, 0.0),
  vec4<f32>(0.015, 0.03, 0.16, 0.22),
  vec4<f32>(0.25, 0.35, 1.1, 1.3),
);
const VIB_C_REF = 0.25;
const VIB_POW = 1.5;
const VIB_SKIN_PROTECT = 0.8;

// Kênh NaN/±Inf tính là 0 (REQ-P07-15). So bit vì trình dịch được phép bỏ `x != x`.
fn finite_or_zero(x: vec3<f32>) -> vec3<f32> {
  let exp_bits = vec3<u32>(0x7f800000u);
  return select(x, vec3<f32>(0.0), (bitcast<vec3<u32>>(x) & exp_bits) == exp_bits);
}

fn n11_apply(rgb: vec3<f32>) -> vec3<f32> {
  var lab = oklab_from_rec2020(rgb);
  let c = length(lab.yz);
  // Gate HSL bằng 0: giữ nguyên bit, không qua vòng Oklab.
  if (!HAS_VIBSAT && c <= HP.consts.x) {
    return rgb;
  }
  var h = 0.0;
  if (c > 0.0) {
    h = atan2(lab.z, lab.y);
  }
  if (HAS_VIBSAT) {
    let p = VibSatParams(
      vec4<f32>(HP.vibsat.xy, VIB_C_REF, VIB_POW),
      vec4<f32>(VIB_SKIN_PROTECT, 0.0, 0.0, 0.0),
    );
    let c1 = vibsat_apply(vec3<f32>(lab.x, c, h), SKIN_BAND_V1, p);
    lab = vec3<f32>(lab.x, lab.yz * (c1 / max(c, 1e-20)));
  }
  var ev = 0.0;
  if (HAS_HSL) {
    let r = hsl_apply(lab, h);
    lab = r.xyz;
    ev = r.w;
  }
  return rec2020_from_oklab(lab) * exp2(ev);
}

fn n12_apply(rgb: vec3<f32>) -> vec3<f32> {
  let g = grading_apply(perceptual_luma(rgb, drt, GP.lp.x, GP.lp.y));
  var out = rgb;
  // Không tint ⇒ không qua vòng Oklab.
  if (any(g.xy != vec2<f32>(0.0))) {
    let lab = oklab_from_rec2020(rgb);
    out = rec2020_from_oklab(vec3<f32>(lab.x, lab.yz + lab.x * g.xy));
  }
  return out * exp2(g.z);
}

@compute @workgroup_size(16, 16, 1)
fn color_mega(@builtin(global_invocation_id) id : vec3<u32>) {
  if (any(id.xy >= textureDimensions(src))) {
    return;
  }
  var rgb = finite_or_zero(textureLoad(src, id.xy, 0).rgb);
  if (HAS_CURVE) {
    rgb = curve_apply(rgb, drt);
  }
  let x11 = rgb;
  if (HAS_VIBSAT || HAS_HSL) {
    rgb = n11_apply(rgb);
  }
  if (HAS_GRADING) {
    rgb = n12_apply(rgb);
  }
  if (HAS_LOOK) {
    rgb = look_apply_with_color_stack(rgb, x11, look_mask(id.xy), drt);
  }
  // Âm và > 1 được giữ; chỉ kẹp theo tầm binary16 của texture ra.
  textureStore(dst, id.xy, vec4<f32>(clamp(rgb, vec3<f32>(-F16_MAX), vec3<f32>(F16_MAX)), 1.0));
}
