// SPEC-R04 — pointwise application of the layers evaluated on the common face ROI.
// Spatial fields and CIELAB cap scales are prepared before dispatch so a tile never
// estimates its own percentile, contrast, Gaussian neighborhood or morphology.

struct FeatureUniforms {
    s_brighten: f32,
    s_vessel: f32,
    s_detail: f32,
    s_teeth: f32,
    lip_sat: f32,
    lip_hue_rad: f32,
    lip_gloss: f32,
    iris_lambda: f32,
    sclera_c_floor: f32,
    teeth_b_floor: f32,
    iod_px: f32,
    p97_l: f32,
    opacity_eye: f32,
    opacity_teeth: f32,
    opacity_lip: f32,
    flags: u32,
}

struct FeatureParameters {
    size: vec2<u32>,
    teeth_gate: vec2<f32>,
    sclera_red: vec4<f32>,
    eye_scales: vec4<f32>,
    teeth_scales: vec2<f32>,
    lip_highlight_edge: f32,
    pad: f32,
}

// 28 bytes per pixel. A04's R8 weights retain their original codes.
struct PackedSample {
    vessel_l: f32,
    detail_l: f32,
    detail_min: f32,
    detail_max: f32,
    lip_l: f32,
    alpha: u32,
    eye: u32,
}

struct FeaturePixel {
    l: f32,
    a: f32,
    b: f32,
}

struct FeatureSample {
    sclera: f32,
    iris: f32,
    vesselness: f32,
    vessel_l: f32,
    detail: f32,
    detail_l: f32,
    detail_min: f32,
    detail_max: f32,
    teeth: f32,
    lips: f32,
    lip_l: f32,
    pupil: u32,
}

@group(0) @binding(0) var<uniform> u: FeatureUniforms;
@group(0) @binding(1) var<storage, read> p: FeatureParameters;
@group(0) @binding(2) var<storage, read> source: array<FeaturePixel>;
@group(0) @binding(3) var<storage, read> samples: array<PackedSample>;
@group(0) @binding(4) var<storage, read_write> output: array<FeaturePixel>;

fn feature_gamut(lab: vec3<f32>) -> bool {
    return all(rec2020_from_oklab(lab) >= vec3<f32>(0.0));
}

fn fit_feature_gamut(original: vec3<f32>, lab: vec3<f32>, keep_ab: bool) -> vec3<f32> {
    if all(lab == original) || feature_gamut(lab) {
        return lab;
    }
    if keep_ab && !feature_gamut(original) {
        return original;
    }
    if !keep_ab && lab.x <= 0.0 {
        return vec3<f32>(0.0);
    }
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 0u; i < 12u; i += 1u) {
        let mid = (lo + hi) * 0.5;
        var candidate = vec3<f32>(lab.x, lab.yz * mid);
        if keep_ab {
            candidate = vec3<f32>(original.x + mid * (lab.x - original.x), original.yz);
        }
        if feature_gamut(candidate) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if keep_ab {
        return vec3<f32>(original.x + lo * (lab.x - original.x), original.yz);
    }
    return vec3<f32>(lab.x, lab.yz * lo);
}

fn brighten_delta(l: f32, gain: f32, knee: f32, limit: f32) -> f32 {
    let boosted = l * gain;
    var soft = boosted;
    if boosted > knee {
        let span = 0.931 - knee;
        soft = knee + span * tanh(min(10.0, (boosted - knee) / span));
    }
    return max(l, min(soft, l + limit)) - l;
}

fn enhance_eye(lab: vec3<f32>, s: FeatureSample) -> vec3<f32> {
    if u.opacity_eye == 0.0 || s.pupil != 0u ||
        (s.sclera == 0.0 && s.iris == 0.0 && s.detail == 0.0) {
        return lab;
    }
    if (u.flags & 1u) != 0u &&
        (lab.x > u.p97_l || ((u.flags & 2u) == 0u && lab.x >= u.p97_l)) {
        return lab;
    }
    var l = lab.x;
    var ab = lab.yz;
    var sclera_changed = false;
    let w = s.sclera * u.opacity_eye;
    if w > 0.0 && u.s_brighten > 0.0 {
        l += (w * brighten_delta(l, exp2(0.2 * u.s_brighten), 0.900, 0.103 * u.s_brighten)) * p.eye_scales.x;
        let c = length(ab);
        if c > u.sclera_c_floor {
            let c2 = u.sclera_c_floor + (c - u.sclera_c_floor) * (1.0 - 0.5 * u.s_brighten);
            ab += (w * (ab * (c2 / c) - ab)) * p.eye_scales.y;
        }
        sclera_changed = l != lab.x || any(ab != lab.yz);
    }
    if s.iris > 0.0 && u.s_brighten > 0.0 && u.iris_lambda > 0.0 {
        let gain = exp2(0.12 * u.s_brighten * u.iris_lambda);
        l += s.iris * u.opacity_eye * brighten_delta(l, gain, 0.850, 0.069 * u.s_brighten);
    }
    if w > 0.0 && u.s_vessel > 0.0 {
        let redness = (lab.y - p.sclera_red.x) / max(p.sclera_red.z, 1e-5);
        let vessel = w * smoothstep(1.0, 2.5, redness) * (0.4 + 0.6 * s.vesselness);
        let dl = 0.6 * u.s_vessel * vessel * max(0.0, s.vessel_l - lab.x) * p.eye_scales.z;
        let dab = -0.8 * u.s_vessel * vessel * (lab.yz - p.sclera_red.xy) * p.eye_scales.z;
        sclera_changed = sclera_changed || dl != 0.0 || any(dab != vec2<f32>(0.0));
        l += dl;
        ab += dab;
    }
    if s.detail > 0.0 && u.s_detail > 0.0 && p.eye_scales.w > 0.0 {
        let sharpened = l + 0.8 * u.s_detail * p.eye_scales.w * (l - s.detail_l);
        let limited = clamp(sharpened, s.detail_min - 0.005, s.detail_max + 0.005);
        l += s.detail * u.opacity_eye * (limited - l);
    }
    return fit_feature_gamut(lab, vec3<f32>(l, ab), !sclera_changed);
}

fn whiten_teeth(lab: vec3<f32>, s: FeatureSample) -> vec3<f32> {
    if s.teeth == 0.0 || u.opacity_teeth == 0.0 || u.s_teeth == 0.0 {
        return lab;
    }
    let gate = 1.0 - smoothstep(p.teeth_gate.x, p.teeth_gate.y, lab.y);
    let w = s.teeth * gate * u.opacity_teeth;
    let dl = brighten_delta(lab.x, exp2(0.17 * u.s_teeth), 0.880, 0.086 * u.s_teeth);
    let a = lab.y - max(0.0, lab.y) * 0.3 * u.s_teeth;
    var b = lab.z;
    if (u.flags & 4u) != 0u && b > u.teeth_b_floor {
        b = u.teeth_b_floor + (b - u.teeth_b_floor) * (1.0 - 0.6 * u.s_teeth);
    }
    let pixel = lab + (w * vec3<f32>(dl, a - lab.y, b - lab.z)) * p.teeth_scales.xyy;
    return fit_feature_gamut(lab, pixel, false);
}

fn color_lips(lab: vec3<f32>, s: FeatureSample) -> vec3<f32> {
    let w = s.lips * u.opacity_lip;
    if w == 0.0 || (u.lip_sat == 0.0 && u.lip_hue_rad == 0.0 && u.lip_gloss == 0.0) {
        return lab;
    }
    let gloss = u.lip_gloss * smoothstep(0.0, max(1e-5, p.lip_highlight_edge), lab.x - s.lip_l);
    let scale = (1.0 + 0.4 * u.lip_sat) * (1.0 - 0.5 * gloss);
    let si = sin(u.lip_hue_rad);
    let co = cos(u.lip_hue_rad);
    let ab = scale * vec2<f32>(lab.y * co - lab.z * si, lab.y * si + lab.z * co);
    let dl = 0.08 * gloss * max(0.0, 1.0 - lab.x);
    return fit_feature_gamut(lab, lab + w * vec3<f32>(dl, ab - lab.yz), false);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= p.size) {
        return;
    }
    let i = id.y * p.size.x + id.x;
    let pixel = source[i];
    let aux = samples[i];
    let weights = unpack4x8unorm(aux.alpha);
    let s = FeatureSample(
        weights.x,
        f32(aux.eye & 32767u) / 32767.0,
        weights.y,
        aux.vessel_l,
        f32(aux.eye >> 16u) / 65535.0,
        aux.detail_l,
        aux.detail_min,
        aux.detail_max,
        weights.z,
        weights.w,
        aux.lip_l,
        aux.eye & 32768u,
    );
    let eye = enhance_eye(vec3<f32>(pixel.l, pixel.a, pixel.b), s);
    let teeth = whiten_teeth(eye, s);
    let lip = color_lips(teeth, s);
    output[i] = FeaturePixel(lip.x, lip.y, lip.z);
}
