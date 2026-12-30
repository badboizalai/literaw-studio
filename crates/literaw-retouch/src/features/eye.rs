//! CPU reference for `eye_enhance` (REQ-R04-01, -03..06, -09, -11;
//! `feature-color-math.md` §3.1–3.4, §3.7, §4, §5).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::collections::VecDeque;

use literaw_ai::parsing::smoothstep;
use literaw_color::{measure::Mt0, oklab::OklabWork};

use super::{
    CapHit, EyeEnhanceParams, FeatureError, FeatureMasks, FeatureStats, caps,
    gamut::{fit_iris_lightness_gamut, gamut_map_chroma_work},
    soft_clip,
    stats::{FeatureRoi, PreparedFeatures},
    vessel::{vesselness_from_bits, vesselness_to_bits},
};
use crate::skin::gauss::{fine_gaussian, normalized_gaussian};

/// Soft-clip knee for sclera brightening (`feature-color-math.md` §3.1).
const SCLERA_KNEE_OK: f32 = 0.900;
/// Soft-clip knee for iris brightening (`feature-color-math.md` §3.2).
const IRIS_KNEE_OK: f32 = 0.850;
/// Detail sharpening overshoot bound against local 5×5 `[min, max]` (`feature-color-math.md` §3.4).
const DETAIL_OVERSHOOT_OK: f32 = 0.005;
/// Hard-cap constants in CIELAB D50 MT-1 (`feature-color-math.md` §5).
const SCLERA_L95_MAX_LAB: f64 = 92.0;
const SCLERA_DL_MAX_LAB: f64 = 12.0;
const SCLERA_C_FLOOR_ABS_LAB: f64 = 2.0;
const SCLERA_C_FLOOR_REL_LAB: f64 = 0.35;
const IRIS_DL_MAX_LAB: f64 = 8.0;
const VESSEL_MIN_RESIDUAL: f64 = 0.20;
const CAP_EPS: f64 = 1e-7;
const CAP_BISECT_STEPS: usize = 24;

/// Iris circle in ROI/tile pixel coordinates (SPEC-M03 `iris_*`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IrisCircle {
    /// Center X in pixel coordinates (pixel centers at `x + 0.5`).
    pub cx: f32,
    /// Center Y in pixel coordinates (pixel centers at `y + 0.5`).
    pub cy: f32,
    /// Iris radius in pixels.
    pub radius: f32,
}

/// Borrowed mask and geometry inputs for one `eye_enhance` ROI or tile pass.
#[derive(Debug, Clone, Copy)]
pub struct EyeInput<'a> {
    /// ROI/tile width in pixels.
    pub width: u32,
    /// ROI/tile height in pixels.
    pub height: u32,
    /// Sclera alpha mask (`[0, 1]`).
    pub sclera: &'a [f32],
    /// Iris alpha mask (`[0, 1]`).
    pub iris: &'a [f32],
    /// Eye band mask (`eye_l ∪ eye_r`, `[0, 1]`).
    pub eye: &'a [f32],
    /// Iris circles for normalized distance `ρ` and pupil protection (`ρ ≤ 0.30`).
    pub irises: &'a [IrisCircle],
}

impl<'a> EyeInput<'a> {
    /// Borrows the eye-related planes from [`FeatureMasks`].
    #[must_use]
    pub const fn from_feature_masks(
        masks: &FeatureMasks<'a>,
        width: u32,
        height: u32,
        irises: &'a [IrisCircle],
    ) -> Self {
        Self {
            width,
            height,
            sclera: masks.sclera,
            iris: masks.iris,
            eye: masks.eye,
            irises,
        }
    }
}

/// Output metadata from one `eye_enhance` pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EyeApplyReport {
    /// Per-[`CapHit`] pixel counts (non-zero entries only).
    pub cap_hits: Vec<(CapHit, u32)>,
}

/// Reusable CPU reference evaluator for `eye_enhance` (holds P04 `OklabWork` and `Mt0`).
pub struct EyeEnhancer {
    oklab: OklabWork,
    measure: Mt0,
}

impl EyeEnhancer {
    /// Builds the P04 color transforms (`OklabWork`, `Mt0`).
    ///
    /// # Errors
    /// Returns [`FeatureError`] if the P04 color matrices cannot be constructed.
    pub fn new() -> Result<Self, FeatureError> {
        let oklab = OklabWork::new().map_err(|e| FeatureError::Gpu(e.to_string()))?;
        let measure = Mt0::new().map_err(|e| FeatureError::Gpu(e.to_string()))?;
        Ok(Self { oklab, measure })
    }

    /// Applies `eye_enhance` in place on an Oklab ROI/tile (`[L, a, b]` per pixel) per
    /// `feature-color-math.md` §3.1–3.4, §3.7, §4, §5.
    ///
    /// `opacity` is normalized in `0.0..=1.0`. Protected pixels (catchlights and pupil disk
    /// `ρ ≤ 0.30`) and pixels with `w · |Δ| == 0` retain exact input bits.
    ///
    /// # Errors
    /// Returns [`FeatureError`] on mismatched plane dimensions.
    #[allow(clippy::too_many_lines)]
    pub fn apply(
        &self,
        stats: &FeatureStats,
        oklab_pixels: &mut [[f32; 3]],
        input: &EyeInput<'_>,
        params: &EyeEnhanceParams,
        opacity: f32,
    ) -> Result<EyeApplyReport, FeatureError> {
        let width = input.width as usize;
        let height = input.height as usize;
        let len = width
            .checked_mul(height)
            .ok_or_else(|| FeatureError::Gpu("eye ROI dimensions overflow".into()))?;
        if oklab_pixels.len() != len
            || input.sclera.len() != len
            || input.iris.len() != len
            || input.eye.len() != len
        {
            return Err(FeatureError::Gpu(
                "eye_enhance plane lengths do not match dimensions".into(),
            ));
        }
        let opacity = opacity.clamp(0.0, 1.0);
        if len == 0
            || opacity == 0.0
            || (params.brighten == 0 && params.vessel == 0 && params.detail == 0)
        {
            return Ok(EyeApplyReport::default());
        }

        let orig = oklab_pixels.to_vec();
        let s_bright = f32::from(params.brighten) / 100.0;
        let s_vessel = f32::from(params.vessel) / 100.0;
        let s_detail = f32::from(params.detail) / 100.0;

        // 1. Protected mask (catchlight >= p97 or > p97 on flat bg; pupil rho <= 0.30) and iris rho weight.
        let catchlight_rule = stats.sclera.or(stats.iris).and_then(|r| {
            if r.area_px > 0.0 && r.p97_l > 0.0 {
                let strict_above = r.p97_l <= r.l_med + 1e-4;
                Some((r.p97_l, strict_above))
            } else {
                None
            }
        });
        let mut protected = vec![false; len];
        let mut iris_rho_w = vec![1.0_f32; len];
        let mut sclera_idx = Vec::new();
        let mut iris_idx = Vec::new();
        let mut active_iris_count = 0_u32;
        let mut active_sclera_count = 0_u32;

        for y in 0..height {
            let py = y as f32 + 0.5;
            for x in 0..width {
                let idx = y * width + x;
                let px = x as f32 + 0.5;
                let min_rho = if input.irises.is_empty() {
                    f32::INFINITY
                } else {
                    input
                        .irises
                        .iter()
                        .filter(|circle| circle.radius > 0.0)
                        .map(|circle| (px - circle.cx).hypot(py - circle.cy) / circle.radius)
                        .fold(f32::INFINITY, f32::min)
                };
                let is_pupil = min_rho <= 0.30;
                let l_in = orig[idx][0];
                let is_catchlight = catchlight_rule
                    .is_some_and(|(p97, strict)| if strict { l_in > p97 } else { l_in >= p97 });
                protected[idx] = is_pupil || is_catchlight;
                iris_rho_w[idx] = if min_rho.is_infinite() {
                    1.0
                } else {
                    smoothstep(0.30, 0.45, min_rho)
                };
                if input.sclera[idx] >= 0.5 {
                    sclera_idx.push(idx);
                    if !protected[idx] {
                        active_sclera_count += 1;
                    }
                }
                if input.iris[idx] >= 0.5 {
                    iris_idx.push(idx);
                    if !protected[idx] && iris_rho_w[idx] > 0.0 {
                        active_iris_count += 1;
                    }
                }
            }
        }

        // 2. Precompute sclera brighten candidate deltas (§3.1).
        let mut sclera_delta = vec![[0.0_f32; 3]; len];
        let mut sclera_l_max_hits = 0_u32;
        let mut sclera_c_floor_hits = 0_u32;

        if params.brighten > 0
            && let Some(sc_stats) = stats.sclera
        {
            let c_fl = caps::SCLERA_C_FLOOR_ABS.max(caps::SCLERA_C_FLOOR_REL * sc_stats.c_med);
            let exp_gain = 2.0_f32.powf(0.2 * s_bright);
            let dl_cap = caps::SCLERA_DL_MAX_OK * s_bright;
            let c_factor = 1.0 - 0.5 * s_bright;
            for idx in 0..len {
                if protected[idx] {
                    continue;
                }
                let alpha = input.sclera[idx].clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let w_s = alpha * opacity;
                let [l_in, a_in, b_in] = orig[idx];
                let l1 = l_in * exp_gain;
                let l_sc = soft_clip(l1, SCLERA_KNEE_OK, caps::SCLERA_L_MAX_OK);
                let l_cap = l_in + dl_cap;
                let l2 = l_in.max(l_sc.min(l_cap));
                sclera_delta[idx][0] = w_s * (l2 - l_in);
                if alpha >= 0.5
                    && (l1 > SCLERA_KNEE_OK || l_in >= caps::SCLERA_L_MAX_OK || l1 > l_cap)
                {
                    sclera_l_max_hits += 1;
                }
                let chroma = a_in.hypot(b_in);
                if chroma > c_fl {
                    let c2 = c_fl + (chroma - c_fl) * c_factor;
                    let scale = c2 / chroma;
                    sclera_delta[idx][1] = w_s * (a_in * scale - a_in);
                    sclera_delta[idx][2] = w_s * (b_in * scale - b_in);
                } else if alpha >= 0.5 {
                    sclera_c_floor_hits += 1;
                }
            }
        }

        // 3. Precompute vessel deltas from layer input (§3.3, §4).
        let mut vessel_delta = vec![[0.0_f32; 3]; len];
        let mut vessel_check_idx = Vec::new();
        let mut vessel_excess_in = 0.0_f64;

        if params.vessel > 0
            && let Some(sc_stats) = stats.sclera
        {
            let sigma_a_eff = if sc_stats.sigma_a > 0.0 {
                sc_stats.sigma_a
            } else {
                let (mut lo_a, mut hi_a) = (f32::INFINITY, f32::NEG_INFINITY);
                for &idx in &sclera_idx {
                    lo_a = lo_a.min(orig[idx][1]);
                    hi_a = hi_a.max(orig[idx][1]);
                }
                let span = if lo_a < hi_a { hi_a - lo_a } else { 0.0 };
                (span / 4095.0).max(1e-5)
            };
            let l_plane: Vec<f32> = orig.iter().map(|p| p[0]).collect();
            let sigma_loc = 0.05 * stats.iod_px.max(0.0);
            let l_loc = if sigma_loc > 0.0 {
                normalized_gaussian(&l_plane, input.sclera, input.width, input.height, sigma_loc)
            } else {
                l_plane
            };
            let has_v_plane = stats.vesselness.len() == len;
            for idx in 0..len {
                if protected[idx] {
                    continue;
                }
                let alpha = input.sclera[idx].clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let v_val = if has_v_plane {
                    let decoded = vesselness_from_bits(stats.vesselness[idx]);
                    if decoded.is_finite() {
                        decoded.clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                } else {
                    1.0
                };
                let [l_in, a_in, b_in] = orig[idx];
                let w_v_raw = alpha
                    * smoothstep(1.0, 2.5, (a_in - sc_stats.a_med) / sigma_a_eff)
                    * (0.4 + 0.6 * v_val);
                if w_v_raw > 0.5 {
                    vessel_check_idx.push(idx);
                    vessel_excess_in += f64::from((a_in - sc_stats.a_med).max(0.0));
                }
                let w_v = w_v_raw * opacity;
                if w_v <= 0.0 {
                    continue;
                }
                vessel_delta[idx] = [
                    0.6 * s_vessel * w_v * (l_loc[idx] - l_in).max(0.0),
                    -caps::VESSEL_MAX_REMOVAL * s_vessel * w_v * (a_in - sc_stats.a_med),
                    -caps::VESSEL_MAX_REMOVAL * s_vessel * w_v * (b_in - sc_stats.b_med),
                ];
            }
        }

        // 4. Precompute detail band mask (§3.4).
        let w_detail = if params.detail > 0 {
            build_detail_mask(
                input.eye,
                &protected,
                width,
                height,
                stats.iod_px.max(0.0),
                opacity,
            )
        } else {
            Vec::new()
        };

        // 5. Measure input baseline in Lab D50 MT-1 for §5 hard-cap verification.
        let baseline = self.measure_baseline(&orig, &sclera_idx, &iris_idx);
        let lambda_lut = stats.iris_lambda_lut[usize::from(params.brighten)].clamp(0.0, 1.0);
        let a_med_ref = stats.sclera.map_or(0.0, |s| s.a_med);

        let eval =
            |sc_l: f32, sc_c: f32, v_sc: f32, iris_lam: f32, det_sc: f32| -> (Vec<[f32; 3]>, u32) {
                let mut cur = orig.clone();
                let mut changed = vec![false; len];
                let mut keep_ab = vec![false; len];

                // Sclera brighten + iris brighten + vessel (sequential per §4; vessel Δ on input).
                for idx in 0..len {
                    if protected[idx] {
                        continue;
                    }
                    let sc = [
                        sclera_delta[idx][0] * sc_l,
                        sclera_delta[idx][1] * sc_c,
                        sclera_delta[idx][2] * sc_c,
                    ];
                    let vs = [
                        vessel_delta[idx][0] * v_sc,
                        vessel_delta[idx][1] * v_sc,
                        vessel_delta[idx][2] * v_sc,
                    ];

                    let mut px = orig[idx];
                    let mut touched_sclera = false;
                    if sc[0] != 0.0 || sc[1] != 0.0 || sc[2] != 0.0 {
                        px[0] += sc[0];
                        px[1] += sc[1];
                        px[2] += sc[2];
                        touched_sclera = true;
                    }

                    // Iris brightening (§3.2): modifies ONLY L, keeping (a, b) exact.
                    let mut touched_iris = false;
                    if params.brighten > 0 && iris_lam > 0.0 {
                        let alpha_i = input.iris[idx].clamp(0.0, 1.0);
                        let w_i = alpha_i * iris_rho_w[idx] * opacity;
                        if w_i > 0.0 {
                            let l_base = px[0];
                            let l_ir = l_base * 2.0_f32.powf(0.12 * s_bright * iris_lam);
                            let l2 = l_base.max(
                                soft_clip(l_ir, IRIS_KNEE_OK, caps::SCLERA_L_MAX_OK)
                                    .min(l_base + caps::IRIS_DL_MAX_OK * s_bright),
                            );
                            let dl_i = w_i * (l2 - l_base);
                            if dl_i != 0.0 {
                                px[0] += dl_i;
                                touched_iris = true;
                            }
                        }
                    }

                    if vs[0] != 0.0 || vs[1] != 0.0 || vs[2] != 0.0 {
                        px[0] += vs[0];
                        px[1] += vs[1];
                        px[2] += vs[2];
                        touched_sclera = true;
                    }

                    if touched_sclera || touched_iris {
                        cur[idx] = px;
                        changed[idx] = true;
                        keep_ab[idx] = touched_iris && !touched_sclera;
                    }
                }

                // Detail sharpening (§3.4) with separable 5×5 min/max clamp.
                if params.detail > 0 && det_sc > 0.0 {
                    let l_src: Vec<f32> = cur.iter().map(|p| p[0]).collect();
                    let sigma_d = 0.008 * stats.iod_px.max(0.0);
                    let l_blur = if sigma_d > 0.0 {
                        let ones = vec![1.0_f32; len];
                        fine_gaussian(&l_src, &ones, input.width, input.height, sigma_d)
                    } else {
                        l_src.clone()
                    };
                    let (min5, max5) = min_max_5x5(&l_src, width, height);
                    let gain = 0.8 * s_detail * det_sc;
                    for idx in 0..len {
                        let wd = w_detail[idx];
                        if wd <= 0.0 || protected[idx] {
                            continue;
                        }
                        let l_s = l_src[idx];
                        let l_sharp = l_s + gain * (l_s - l_blur[idx]);
                        let l_clamped = l_sharp.clamp(
                            min5[idx] - DETAIL_OVERSHOOT_OK,
                            max5[idx] + DETAIL_OVERSHOOT_OK,
                        );
                        let dl_d = wd * (l_clamped - l_s);
                        if dl_d != 0.0 {
                            let was_changed = changed[idx];
                            cur[idx][0] = l_s + dl_d;
                            changed[idx] = true;
                            if !was_changed {
                                keep_ab[idx] = true;
                            }
                        }
                    }
                }

                // Gamut mapping (§3.7): skip unchanged pixels; iris / detail-only pixels keep (a, b).
                let mut gamut_hits = 0_u32;
                for idx in 0..len {
                    if !changed[idx] {
                        continue;
                    }
                    if keep_ab[idx] {
                        let (fitted_l, hit) =
                            fit_iris_lightness_gamut(&self.oklab, orig[idx], cur[idx][0]);
                        cur[idx][0] = fitted_l;
                        if hit {
                            gamut_hits += 1;
                        }
                    } else {
                        let (mapped, hit) = gamut_map_chroma_work(&self.oklab, cur[idx]);
                        cur[idx] = mapped;
                        if hit {
                            gamut_hits += 1;
                        }
                    }
                }
                (cur, gamut_hits)
            };

        let check_caps = |cand: &[[f32; 3]]| -> CapChecks {
            self.evaluate_caps(
                cand,
                &baseline,
                &sclera_idx,
                &iris_idx,
                &vessel_check_idx,
                a_med_ref,
                vessel_excess_in,
            )
        };

        // 6. Fast path at full candidate parameters, then targeted §5 bisection if any cap fails.
        let mut sc_l = 1.0_f32;
        let mut sc_c = 1.0_f32;
        let mut v_sc = 1.0_f32;
        let mut iris_lam = lambda_lut;
        let det_sc = 1.0_f32;
        let mut iris_contrast_throttled = params.brighten > 0 && lambda_lut < 1.0;

        let (mut best_pixels, mut gamut_hits) = eval(sc_l, sc_c, v_sc, iris_lam, det_sc);
        let mut checks = check_caps(&best_pixels);

        if !checks.all_ok() {
            // (a) Sclera chroma floor: throttle chroma desaturation first without limiting brightening.
            if !checks.has(CapChecks::SCLERA_C) && params.brighten > 0 {
                sclera_c_floor_hits = sclera_c_floor_hits.max(active_sclera_count);
                let (mut lo, mut hi) = (0.0_f32, sc_c);
                for _ in 0..20 {
                    let mid = 0.5 * (lo + hi);
                    let (cand, _) = eval(sc_l, mid, v_sc, iris_lam, det_sc);
                    if check_caps(&cand).has(CapChecks::SCLERA_C) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                sc_c = lo;
            }

            // (b) Vessel residual redness >= 20 %.
            if !checks.has(CapChecks::VESSEL) && params.vessel > 0 {
                let (mut lo, mut hi) = (0.0_f32, v_sc);
                for _ in 0..20 {
                    let mid = 0.5 * (lo + hi);
                    let (cand, _) = eval(sc_l, sc_c, mid, iris_lam, det_sc);
                    if check_caps(&cand).has(CapChecks::VESSEL) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                v_sc = lo;
            }

            // (c) Sclera L*95 / ΔL* caps: high-precision bisection preserves monotonicity.
            let (cand_post_cv, _) = eval(sc_l, sc_c, v_sc, iris_lam, det_sc);
            let checks_post_cv = check_caps(&cand_post_cv);
            if (!checks_post_cv.has(CapChecks::SCLERA_L95)
                || !checks_post_cv.has(CapChecks::SCLERA_DL))
                && params.brighten > 0
            {
                sclera_l_max_hits = sclera_l_max_hits.max(active_sclera_count);
                let (mut lo, mut hi) = (0.0_f32, sc_l);
                for _ in 0..CAP_BISECT_STEPS {
                    let mid = 0.5 * (lo + hi);
                    let (cand, _) = eval(mid, sc_c, v_sc, iris_lam, det_sc);
                    let c = check_caps(&cand);
                    if c.has(CapChecks::SCLERA_L95) && c.has(CapChecks::SCLERA_DL) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                sc_l = lo;
            }

            // (d) Iris ΔL* and sclera-iris contrast retention: reduce iris λ without disturbing sclera.
            let (cand_post_s, _) = eval(sc_l, sc_c, v_sc, iris_lam, det_sc);
            let checks_post_s = check_caps(&cand_post_s);
            if (!checks_post_s.has(CapChecks::IRIS_DL) || !checks_post_s.has(CapChecks::CONTRAST))
                && iris_lam > 0.0
            {
                if !checks_post_s.has(CapChecks::CONTRAST) {
                    iris_contrast_throttled = true;
                }
                let (mut lo, mut hi) = (0.0_f32, iris_lam);
                for _ in 0..CAP_BISECT_STEPS {
                    let mid = 0.5 * (lo + hi);
                    let (cand, _) = eval(sc_l, sc_c, v_sc, mid, det_sc);
                    let c = check_caps(&cand);
                    if c.has(CapChecks::IRIS_DL) && c.has(CapChecks::CONTRAST) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                iris_lam = lo;
            }

            let (cand, gh) = eval(sc_l, sc_c, v_sc, iris_lam, det_sc);
            best_pixels = cand;
            gamut_hits = gh;
            checks = check_caps(&best_pixels);

            // (e) Final §5 safety net: scale entire layer Δ toward identity if any cap still fails.
            if !checks.all_ok() {
                if !checks.has(CapChecks::SCLERA_L95) || !checks.has(CapChecks::SCLERA_DL) {
                    sclera_l_max_hits = sclera_l_max_hits.max(active_sclera_count);
                }
                if !checks.has(CapChecks::SCLERA_C) {
                    sclera_c_floor_hits = sclera_c_floor_hits.max(active_sclera_count);
                }
                if !checks.has(CapChecks::CONTRAST) {
                    iris_contrast_throttled = true;
                }
                let mut accepted_pixels = orig.clone();
                let mut accepted_gh = 0_u32;
                let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
                for _ in 0..CAP_BISECT_STEPS {
                    let mid = 0.5 * (lo + hi);
                    let (cand, gh) = eval(
                        sc_l * mid,
                        sc_c * mid,
                        v_sc * mid,
                        iris_lam * mid,
                        det_sc * mid,
                    );
                    if check_caps(&cand).all_ok() {
                        lo = mid;
                        accepted_pixels = cand;
                        accepted_gh = gh;
                    } else {
                        hi = mid;
                    }
                }
                best_pixels = accepted_pixels;
                gamut_hits = accepted_gh;
            }
        }

        oklab_pixels.copy_from_slice(&best_pixels);

        let mut cap_hits = Vec::new();
        if sclera_l_max_hits > 0 {
            cap_hits.push((CapHit::ScleraLMax, sclera_l_max_hits));
        }
        if sclera_c_floor_hits > 0 {
            cap_hits.push((CapHit::ScleraCFloor, sclera_c_floor_hits));
        }
        if iris_contrast_throttled && active_iris_count > 0 {
            cap_hits.push((CapHit::IrisContrast, active_iris_count));
        }
        if gamut_hits > 0 {
            cap_hits.push((CapHit::Gamut, gamut_hits));
        }
        Ok(EyeApplyReport { cap_hits })
    }

    /// [`Self::apply`] on the output of [`super::stats::prepare`]. `oklab_pixels` and
    /// `input` are the source crop given to `prepare`: the reduced-ROI vesselness plane
    /// is resampled onto it and catchlights use the eye-union p97.
    ///
    /// # Errors
    /// Returns [`FeatureError`] if the crop does not contain the prepared eye ROI or on
    /// mismatched plane dimensions.
    pub fn apply_prepared(
        &self,
        prepared: &PreparedFeatures,
        oklab_pixels: &mut [[f32; 3]],
        input: &EyeInput<'_>,
        params: &EyeEnhanceParams,
        opacity: f32,
    ) -> Result<EyeApplyReport, FeatureError> {
        let mut stats = prepared.stats.clone();
        if let Some(p97) = prepared.eye_p97_l {
            for region in [&mut stats.sclera, &mut stats.iris].into_iter().flatten() {
                region.p97_l = p97;
            }
        }
        if let Some(roi) = prepared.eye_roi {
            let crop = [input.width, input.height];
            if (0..2).any(|i| roi.origin[i] + roi.source_size[i] > crop[i]) {
                return Err(FeatureError::Gpu(
                    "eye ROI lies outside the source crop".into(),
                ));
            }
            stats.vesselness = resample_vesselness(&stats.vesselness, roi, crop);
        }
        self.apply(&stats, oklab_pixels, input, params, opacity)
    }

    fn lab_mt1(&self, ok: [f32; 3]) -> [f64; 3] {
        let rgb = self.oklab.to_work(ok.map(f64::from)).map(|c| c as f32);
        self.measure.mt1(rgb)
    }

    fn measure_baseline(
        &self,
        orig: &[[f32; 3]],
        sclera_idx: &[usize],
        iris_idx: &[usize],
    ) -> LabBaseline {
        let sclera = if sclera_idx.is_empty() {
            None
        } else {
            let mut ls = Vec::with_capacity(sclera_idx.len());
            let mut l_sum = 0.0_f64;
            let mut c_sum = 0.0_f64;
            for &i in sclera_idx {
                let lab = self.lab_mt1(orig[i]);
                ls.push(lab[0]);
                l_sum += lab[0];
                c_sum += lab[1].hypot(lab[2]);
            }
            let n = sclera_idx.len() as f64;
            let l_med = sorted_median(&mut ls);
            let l95 = sorted_percentile(&mut ls, 0.95);
            Some(RegionLabBaseline {
                l_mean: l_sum / n,
                l_med,
                l95,
                c_mean: c_sum / n,
            })
        };

        let iris = if iris_idx.is_empty() {
            None
        } else {
            let mut ls = Vec::with_capacity(iris_idx.len());
            let mut l_sum = 0.0_f64;
            for &i in iris_idx {
                let lab = self.lab_mt1(orig[i]);
                ls.push(lab[0]);
                l_sum += lab[0];
            }
            let n = iris_idx.len() as f64;
            let l_med = sorted_median(&mut ls);
            Some(IrisLabBaseline {
                l_mean: l_sum / n,
                l_med,
            })
        };

        LabBaseline { sclera, iris }
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_caps(
        &self,
        cand: &[[f32; 3]],
        baseline: &LabBaseline,
        sclera_idx: &[usize],
        iris_idx: &[usize],
        vessel_check_idx: &[usize],
        a_med: f32,
        vessel_excess_in: f64,
    ) -> CapChecks {
        let mut sclera_l95_ok = true;
        let mut sclera_dl_ok = true;
        let mut sclera_c_ok = true;
        let mut sclera_l_med_out = 0.0_f64;

        if let Some(sb) = baseline.sclera {
            let mut ls = Vec::with_capacity(sclera_idx.len());
            let mut l_sum = 0.0_f64;
            let mut c_sum = 0.0_f64;
            for &i in sclera_idx {
                let lab = self.lab_mt1(cand[i]);
                ls.push(lab[0]);
                l_sum += lab[0];
                c_sum += lab[1].hypot(lab[2]);
            }
            let n = sclera_idx.len() as f64;
            let l_mean = l_sum / n;
            let c_mean = c_sum / n;
            sclera_l_med_out = sorted_median(&mut ls);
            let l95 = sorted_percentile(&mut ls, 0.95);

            let l95_limit = SCLERA_L95_MAX_LAB.max(sb.l95);
            sclera_l95_ok = l95 <= l95_limit + CAP_EPS;
            sclera_dl_ok = (l_mean - sb.l_mean) <= SCLERA_DL_MAX_LAB + CAP_EPS;
            let c_floor = sb
                .c_mean
                .min(SCLERA_C_FLOOR_ABS_LAB.max(SCLERA_C_FLOOR_REL_LAB * sb.c_mean));
            sclera_c_ok = c_mean >= c_floor - CAP_EPS;
        }

        let vessel_ok = if vessel_excess_in > 1e-9 {
            let excess_out: f64 = vessel_check_idx
                .iter()
                .map(|&i| f64::from((cand[i][1] - a_med).max(0.0)))
                .sum();
            excess_out >= VESSEL_MIN_RESIDUAL * vessel_excess_in - 1e-9
        } else {
            true
        };

        let mut iris_dl_ok = true;
        let mut contrast_ok = true;

        if let Some(ib) = baseline.iris {
            let mut ls = Vec::with_capacity(iris_idx.len());
            let mut l_sum = 0.0_f64;
            for &i in iris_idx {
                let lab = self.lab_mt1(cand[i]);
                ls.push(lab[0]);
                l_sum += lab[0];
            }
            let l_mean = l_sum / iris_idx.len() as f64;
            let iris_l_med_out = sorted_median(&mut ls);
            iris_dl_ok = (l_mean - ib.l_mean) <= IRIS_DL_MAX_LAB + CAP_EPS;

            if let Some(sb) = baseline.sclera {
                let contrast_in = sb.l_med - ib.l_med;
                let contrast_out = sclera_l_med_out - iris_l_med_out;
                let min_contrast = contrast_in
                    - (1.0 - f64::from(caps::IRIS_CONTRAST_KEEP)) * contrast_in.max(0.0);
                contrast_ok = contrast_out >= min_contrast - CAP_EPS;
            }
        }

        let mut bits = 0_u8;
        if sclera_l95_ok {
            bits |= CapChecks::SCLERA_L95;
        }
        if sclera_dl_ok {
            bits |= CapChecks::SCLERA_DL;
        }
        if sclera_c_ok {
            bits |= CapChecks::SCLERA_C;
        }
        if vessel_ok {
            bits |= CapChecks::VESSEL;
        }
        if iris_dl_ok {
            bits |= CapChecks::IRIS_DL;
        }
        if contrast_ok {
            bits |= CapChecks::CONTRAST;
        }
        CapChecks(bits)
    }
}

/// Bilinear upsample of the f16 ROI plane onto the source crop (zero outside the ROI).
/// An absent plane stays empty, which [`EyeEnhancer::apply`] reads as `V = 1`.
fn resample_vesselness(plane: &[u16], roi: FeatureRoi, crop: [u32; 2]) -> Vec<u16> {
    let [rw, rh] = roi.size.map(|v| v as usize);
    if plane.is_empty() || plane.len() != rw * rh {
        return Vec::new();
    }
    let width = crop[0] as usize;
    let mut out = vec![0_u16; width * crop[1] as usize];
    // ROI samples (lower index, upper index, fraction) around one source pixel.
    let sample = |p: u32, axis: usize, n: usize| {
        let step = roi.source_size[axis] as f32 / roi.size[axis] as f32;
        let u = (((p - roi.origin[axis]) as f32 + 0.5) / step - 0.5).clamp(0.0, (n - 1) as f32);
        let lo = u as usize;
        (lo, (lo + 1).min(n - 1), u - lo as f32)
    };
    for y in roi.origin[1]..roi.origin[1] + roi.source_size[1] {
        let (y0, y1, fy) = sample(y, 1, rh);
        for x in roi.origin[0]..roi.origin[0] + roi.source_size[0] {
            let (x0, x1, fx) = sample(x, 0, rw);
            let v = |ix: usize, iy: usize| vesselness_from_bits(plane[iy * rw + ix]);
            let top = v(x0, y0) + fx * (v(x1, y0) - v(x0, y0));
            let bottom = v(x0, y1) + fx * (v(x1, y1) - v(x0, y1));
            out[y as usize * width + x as usize] = vesselness_to_bits(top + fy * (bottom - top));
        }
    }
    out
}

/// Convenience one-shot wrapper around [`EyeEnhancer::apply`].
///
/// # Errors
/// Returns [`FeatureError`] if initialization or validation fails.
pub fn apply_eye_enhance(
    stats: &FeatureStats,
    oklab_pixels: &mut [[f32; 3]],
    input: &EyeInput<'_>,
    params: &EyeEnhanceParams,
    opacity: f32,
) -> Result<EyeApplyReport, FeatureError> {
    EyeEnhancer::new()?.apply(stats, oklab_pixels, input, params, opacity)
}

#[derive(Clone, Copy)]
struct RegionLabBaseline {
    l_mean: f64,
    l_med: f64,
    l95: f64,
    c_mean: f64,
}

#[derive(Clone, Copy)]
struct IrisLabBaseline {
    l_mean: f64,
    l_med: f64,
}

struct LabBaseline {
    sclera: Option<RegionLabBaseline>,
    iris: Option<IrisLabBaseline>,
}

#[derive(Clone, Copy)]
struct CapChecks(u8);

impl CapChecks {
    const SCLERA_L95: u8 = 1 << 0;
    const SCLERA_DL: u8 = 1 << 1;
    const SCLERA_C: u8 = 1 << 2;
    const VESSEL: u8 = 1 << 3;
    const IRIS_DL: u8 = 1 << 4;
    const CONTRAST: u8 = 1 << 5;
    const ALL: u8 = Self::SCLERA_L95
        | Self::SCLERA_DL
        | Self::SCLERA_C
        | Self::VESSEL
        | Self::IRIS_DL
        | Self::CONTRAST;

    const fn has(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    const fn all_ok(self) -> bool {
        self.0 == Self::ALL
    }
}

fn sorted_median(vals: &mut [f64]) -> f64 {
    vals.sort_by(f64::total_cmp);
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        0.5 * (vals[n / 2 - 1] + vals[n / 2])
    }
}

fn sorted_percentile(vals: &mut [f64], p: f64) -> f64 {
    vals.sort_by(f64::total_cmp);
    let n = vals.len();
    let idx = ((p * n as f64).ceil() as usize).clamp(1, n) - 1;
    vals[idx]
}

/// Builds the asymmetrically dilated and feathered detail mask (§3.4):
/// `eye` minus protected pixels, dilated `0.15·IOD` upward (smaller `y`) and `0.05·IOD`
/// in the other three directions, feathered with finite Gaussian `σ = 0.03·IOD`,
/// then zeroed on protected pixels and multiplied by `opacity`.
fn build_detail_mask(
    eye: &[f32],
    protected: &[bool],
    w: usize,
    h: usize,
    iod_px: f32,
    opacity: f32,
) -> Vec<f32> {
    let n = w * h;
    let base: Vec<f32> = eye
        .iter()
        .zip(protected)
        .map(|(&a, &prot)| if prot { 0.0 } else { a.clamp(0.0, 1.0) })
        .collect();

    let r_up = (0.15 * iod_px).round() as usize;
    let r_other = (0.05 * iod_px).round() as usize;

    // Horizontal sliding max [x - r_other, x + r_other].
    let mut horiz = vec![0.0_f32; n];
    let mut dq: VecDeque<usize> = VecDeque::with_capacity(2 * r_other + 2);
    for y in 0..h {
        let row = &base[y * w..(y + 1) * w];
        let out_row = &mut horiz[y * w..(y + 1) * w];
        sliding_max_1d(row, out_row, r_other, r_other, &mut dq);
    }

    // Vertical sliding max [y - r_other, y + r_up]: a source pixel at y + dy (0 <= dy <= r_up)
    // dilates UPWARD to y (smaller y = upper eyelashes).
    let mut dilated = vec![0.0_f32; n];
    let mut col_in = vec![0.0_f32; h];
    let mut col_out = vec![0.0_f32; h];
    for x in 0..w {
        for y in 0..h {
            col_in[y] = horiz[y * w + x];
        }
        sliding_max_1d(&col_in, &mut col_out, r_other, r_up, &mut dq);
        for y in 0..h {
            dilated[y * w + x] = col_out[y];
        }
    }

    let sigma_feather = 0.03 * iod_px;
    let mut feathered = if sigma_feather > 0.0 {
        let ones = vec![1.0_f32; n];
        fine_gaussian(&dilated, &ones, w as u32, h as u32, sigma_feather)
    } else {
        dilated
    };

    for (val, &prot) in feathered.iter_mut().zip(protected) {
        if prot || *val <= 1e-6 {
            *val = 0.0;
        } else {
            *val = val.clamp(0.0, 1.0) * opacity;
        }
    }
    feathered
}

/// 1D monotonic-deque sliding maximum: `out[i] = max_{j in [i-left, i+right] ∩ [0, len)} src[j]`.
fn sliding_max_1d(
    src: &[f32],
    out: &mut [f32],
    left: usize,
    right: usize,
    dq: &mut VecDeque<usize>,
) {
    let len = src.len();
    if len == 0 {
        return;
    }
    dq.clear();
    let mut pushed = 0_usize;
    for (i, dst) in out.iter_mut().enumerate() {
        let hi = (i + right).min(len - 1);
        while pushed <= hi {
            let v = src[pushed];
            while dq.back().is_some_and(|&idx| src[idx] <= v) {
                dq.pop_back();
            }
            dq.push_back(pushed);
            pushed += 1;
        }
        let lo = i.saturating_sub(left);
        while dq.front().is_some_and(|&idx| idx < lo) {
            dq.pop_front();
        }
        *dst = dq.front().map_or(0.0, |&idx| src[idx]);
    }
}

/// Separable 5×5 local min and max (van Herk / 5-tap horizontal then vertical, edge-clamped).
fn min_max_5x5(plane: &[f32], width: usize, height: usize) -> (Vec<f32>, Vec<f32>) {
    let len = width * height;
    let mut h_min = vec![0.0_f32; len];
    let mut h_max = vec![0.0_f32; len];
    let w_last = width.saturating_sub(1);
    for y in 0..height {
        let row = &plane[y * width..(y + 1) * width];
        let out_min = &mut h_min[y * width..(y + 1) * width];
        let out_max = &mut h_max[y * width..(y + 1) * width];
        for x in 0..width {
            let taps = [
                row[x.saturating_sub(2)],
                row[x.saturating_sub(1)],
                row[x],
                row[(x + 1).min(w_last)],
                row[(x + 2).min(w_last)],
            ];
            out_min[x] = taps.into_iter().fold(f32::INFINITY, f32::min);
            out_max[x] = taps.into_iter().fold(f32::NEG_INFINITY, f32::max);
        }
    }

    let mut v_min = vec![0.0_f32; len];
    let mut v_max = vec![0.0_f32; len];
    let h_last = height.saturating_sub(1);
    for y in 0..height {
        let rows = [
            y.saturating_sub(2) * width,
            y.saturating_sub(1) * width,
            y * width,
            (y + 1).min(h_last) * width,
            (y + 2).min(h_last) * width,
        ];
        let y2 = rows[2];
        for x in 0..width {
            v_min[y2 + x] = rows
                .into_iter()
                .fold(f32::INFINITY, |acc, r| acc.min(h_min[r + x]));
            v_max[y2 + x] = rows
                .into_iter()
                .fold(f32::NEG_INFINITY, |acc, r| acc.max(h_max[r + x]));
        }
    }
    (v_min, v_max)
}
