//! SPEC-R04 T-R04-03 CPU reference tests for `eye_enhance` and `gamut_map_chroma`.
//! Covers TC-UNIT-EYE-001, TC-UNIT-EYE-002, TC-UNIT-EYE-003, TC-UNIT-EYE-005,
//! TC-UNIT-FEAT-002, gamut mapping (REQ-R04-11), and >= 2000-case proptest caps.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

use literaw_ai::face::FaceId;
use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
};
use literaw_retouch::features::stats::{FeatureStatsKey, PreparedFeatures, prepare};
use literaw_retouch::features::{
    CapHit, EyeEnhanceParams, EyeEnhancer, EyeInput, FeatureStats, IrisCircle, RegionStats,
    apply_eye_enhance, gamut_map_chroma, is_in_work_gamut,
};
use proptest::prelude::*;

#[allow(dead_code)]
#[path = "../../literaw-testkit/tests/fixtures/syn_features/scene.rs"]
mod syn_features;

/// Constructs an Oklab pixel from Lab D50 `(L*, C*ab, h_deg)` (`Mt0::lab(rgb, 1.0)`,
/// matching `syn_tone.rs` where neutral `L* = 116·L − 16`), guaranteeing an in-gamut
/// linear Rec.2020 color.
fn oklab_for_lab_lch(
    oklab: &OklabWork,
    mt: &Mt0,
    target_l: f64,
    target_c: f64,
    h_deg: f64,
) -> [f32; 3] {
    let h = h_deg.to_radians();
    let l_ok = (target_l + 16.0) / 116.0;
    if target_c <= 0.0 {
        return [l_ok as f32, 0.0, 0.0];
    }
    let (mut lo_c, mut hi_c) = (0.0_f64, 0.35_f64);
    for _ in 0..40 {
        let mid = 0.5 * (lo_c + hi_c);
        let cand = [l_ok, mid * h.cos(), mid * h.sin()];
        let rgb = oklab.to_work(cand).map(|c| c as f32);
        let in_gamut = rgb.into_iter().all(|c| c >= 0.0);
        let lab = mt.lab(rgb, 1.0);
        let c_star = lab[1].hypot(lab[2]);
        if in_gamut && c_star < target_c {
            lo_c = mid;
        } else {
            hi_c = mid;
        }
    }
    let c_ok = lo_c;
    let (mut lo_l, mut hi_l) = (0.0_f64, 2.5_f64);
    for _ in 0..40 {
        let mid = 0.5 * (lo_l + hi_l);
        let cand = [mid, c_ok * h.cos(), c_ok * h.sin()];
        let rgb = oklab.to_work(cand).map(|c| c as f32);
        if mt.lab(rgb, 1.0)[0] < target_l {
            lo_l = mid;
        } else {
            hi_l = mid;
        }
    }
    let l_final = 0.5 * (lo_l + hi_l);
    [
        l_final as f32,
        (c_ok * h.cos()) as f32,
        (c_ok * h.sin()) as f32,
    ]
}

/// Constructs an HDR Oklab pixel targeting a given MT-1 `L*` (used for over-ceiling tests).
fn oklab_for_mt1_l(oklab: &OklabWork, mt: &Mt0, target_l: f64) -> [f32; 3] {
    let (mut lo_l, mut hi_l) = (0.0_f64, 2.5_f64);
    for _ in 0..40 {
        let mid = 0.5 * (lo_l + hi_l);
        let rgb = oklab.to_work([mid, 0.0, 0.0]).map(|c| c as f32);
        if mt.mt1(rgb)[0] < target_l {
            lo_l = mid;
        } else {
            hi_l = mid;
        }
    }
    [(0.5 * (lo_l + hi_l)) as f32, 0.0, 0.0]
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

fn region_stats_from_plane(pixels: &[[f32; 3]], mask: &[f32]) -> RegionStats {
    let mut ls = Vec::new();
    let mut as_ = Vec::new();
    let mut bs = Vec::new();
    let mut cs = Vec::new();
    for (&p, &m) in pixels.iter().zip(mask) {
        if m >= 0.5 {
            ls.push(f64::from(p[0]));
            as_.push(f64::from(p[1]));
            bs.push(f64::from(p[2]));
            cs.push(f64::from(p[1]).hypot(f64::from(p[2])));
        }
    }
    if ls.is_empty() {
        return RegionStats::default();
    }
    let l_med = sorted_median(&mut ls) as f32;
    let p97_l = sorted_percentile(&mut ls, 0.97) as f32;
    let a_med = sorted_median(&mut as_) as f32;
    let b_med = sorted_median(&mut bs) as f32;
    let c_med = sorted_median(&mut cs) as f32;
    let mut a_dev: Vec<f64> = as_.iter().map(|&v| (v - f64::from(a_med)).abs()).collect();
    let sigma_a = (1.4826 * sorted_median(&mut a_dev)) as f32;
    RegionStats {
        l_med,
        a_med,
        b_med,
        c_med,
        sigma_a,
        sigma_d: 0.0,
        p97_l,
        area_px: ls.len() as f32,
    }
}

struct SynEyeScene {
    width: u32,
    height: u32,
    pixels: Vec<[f32; 3]>,
    sclera: Vec<f32>,
    iris: Vec<f32>,
    eye: Vec<f32>,
    irises: Vec<IrisCircle>,
    catchlight_idx: Vec<usize>,
    pupil_idx: Vec<usize>,
    vessel_idx: Vec<usize>,
    bg_sclera_idx: Vec<usize>,
    pure_iris_idx: Vec<usize>,
    outside_eye_idx: Vec<usize>,
    stats: FeatureStats,
}

/// Deterministic synthetic eye ROI matching SPEC-R04 contract §8:
/// sclera ellipse, iris disk + pupil disk (rho <= 0.30), catchlight disk,
/// red vessel stroke on sclera, and dark eyelash line above upper lid.
fn build_syn_eye(
    oklab: &OklabWork,
    mt: &Mt0,
    sclera_l_star: f64,
    sclera_c_star: f64,
    iris_l_star: f64,
    iris_c_star: f64,
    iris_h_deg: f64,
    add_vessel: bool,
    add_catchlight: bool,
    add_eyelash: bool,
) -> SynEyeScene {
    let (w, h) = (96_u32, 64_u32);
    let iod = 80.0_f32;
    let n = (w * h) as usize;
    let skin_bg = oklab_for_lab_lch(oklab, mt, 58.0, 14.0, 55.0);
    let sclera_px = oklab_for_lab_lch(oklab, mt, sclera_l_star, sclera_c_star, 45.0);
    let iris_px = oklab_for_lab_lch(oklab, mt, iris_l_star, iris_c_star, iris_h_deg);
    let pupil_px = oklab_for_lab_lch(oklab, mt, 8.0, 0.0, 0.0);
    let catchlight_px = oklab_for_lab_lch(oklab, mt, 98.0, 0.0, 0.0);
    let lash_px = oklab_for_lab_lch(oklab, mt, 15.0, 2.0, 45.0);

    let (cx, cy) = (48.0_f32, 34.0_f32);
    let (rx_eye, ry_eye) = (26.0_f32, 13.0_f32);
    let r_iris = 10.5_f32;
    let (cl_x, cl_y, cl_r) = (cx + 14.0, cy - 1.0, 2.1_f32);

    let mut pixels = vec![skin_bg; n];
    let mut sclera = vec![0.0_f32; n];
    let mut iris = vec![0.0_f32; n];
    let mut eye = vec![0.0_f32; n];
    let mut vesselness = vec![0_u16; n];
    let mut catchlight_idx = Vec::new();
    let mut pupil_idx = Vec::new();
    let mut vessel_idx = Vec::new();
    let mut bg_sclera_idx = Vec::new();
    let mut pure_iris_idx = Vec::new();
    let mut outside_eye_idx = Vec::new();

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let ex = (px - cx) / rx_eye;
            let ey = (py - cy) / ry_eye;
            let in_eye = ex * ex + ey * ey <= 1.0;
            let d_iris = (px - cx).hypot(py - cy);
            let rho = d_iris / r_iris;

            if in_eye {
                eye[idx] = 1.0;
                if d_iris <= r_iris {
                    iris[idx] = 1.0;
                    if rho <= 0.30 {
                        pixels[idx] = pupil_px;
                        pupil_idx.push(idx);
                    } else {
                        pixels[idx] = iris_px;
                        pure_iris_idx.push(idx);
                    }
                } else {
                    sclera[idx] = 1.0;
                    let mut p = sclera_px;
                    // Deterministic tiny pink variation on sclera background.
                    let jitter = (((x * 17 + y * 31) % 7) as f32 - 3.0) * 0.0002;
                    p[1] += jitter;
                    // Catchlight disk on right sclera.
                    let on_cl = add_catchlight && (px - cl_x).hypot(py - cl_y) <= cl_r;
                    // Red vessel horizontal curve on left sclera.
                    let on_vessel = add_vessel
                        && px >= cx - 22.0
                        && px <= cx - 12.5
                        && (py - (cy + 1.5 * ((px - cx) * 0.25).sin())).abs() <= 1.0;
                    if on_cl {
                        pixels[idx] = catchlight_px;
                        catchlight_idx.push(idx);
                    } else if on_vessel {
                        // Add strong red excess in Oklab a (≈ Δa* = 8..10) and darken slightly.
                        p[0] = (p[0] - 0.03).max(0.05);
                        p[1] += 0.035;
                        pixels[idx] = p;
                        vesselness[idx] = 0x3c00 /* f16 1.0 */;
                        vessel_idx.push(idx);
                    } else {
                        pixels[idx] = p;
                        bg_sclera_idx.push(idx);
                    }
                }
            } else {
                // Eyelash thin dark curve just above upper eyelid (inside 0.15*IOD upward dilation).
                if add_eyelash
                    && px >= cx - 20.0
                    && px <= cx + 20.0
                    && (py - (cy - ry_eye - 3.0)).abs() <= 1.2
                {
                    let blend = 1.0 - ((py - (cy - ry_eye - 3.0)).abs() / 1.2).clamp(0.0, 1.0);
                    pixels[idx] = [
                        skin_bg[0] + blend * (lash_px[0] - skin_bg[0]),
                        skin_bg[1],
                        skin_bg[2],
                    ];
                }
                // Far outside eye band (beyond dilation + feather).
                if py > cy + ry_eye + 16.0 || py < 3.0 || px < 4.0 || px > w as f32 - 4.0 {
                    outside_eye_idx.push(idx);
                }
            }
        }
    }

    let sclera_stats = region_stats_from_plane(&pixels, &sclera);
    let iris_stats = region_stats_from_plane(&pixels, &iris);
    let stats = FeatureStats {
        face_id: "0123456789abcdef".into(),
        iod_px: iod,
        sclera: Some(sclera_stats),
        iris: Some(iris_stats),
        teeth: None,
        lips: None,
        iris_lambda_lut: [1.0; 101],
        vesselness,
    };

    SynEyeScene {
        width: w,
        height: h,
        pixels,
        sclera,
        iris,
        eye,
        irises: vec![IrisCircle {
            cx,
            cy,
            radius: r_iris,
        }],
        catchlight_idx,
        pupil_idx,
        vessel_idx,
        bg_sclera_idx,
        pure_iris_idx,
        outside_eye_idx,
        stats,
    }
}

fn measure_mt1_region(
    oklab: &OklabWork,
    mt: &Mt0,
    pixels: &[[f32; 3]],
    mask: &[f32],
) -> Vec<[f64; 3]> {
    pixels
        .iter()
        .zip(mask)
        .filter(|&(_, &m)| m >= 0.5)
        .map(|(&p, _)| {
            let rgb = oklab.to_work(p.map(f64::from)).map(|c| c as f32);
            mt.mt1(rgb)
        })
        .collect()
}

fn mean_hue_delta_deg(before: &[[f64; 3]], after: &[[f64; 3]]) -> f64 {
    let mut sum = 0.0;
    let mut count = 0_usize;
    for (&b, &a) in before.iter().zip(after) {
        let cb = b[1].hypot(b[2]);
        let ca = a[1].hypot(a[2]);
        if cb > 1e-3 && ca > 1e-3 {
            let dh = (a[2].atan2(a[1]) - b[2].atan2(b[1])).to_degrees();
            let wrapped = (dh + 180.0).rem_euclid(360.0) - 180.0;
            sum += wrapped.abs();
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

// TC-UNIT-EYE-001: ΔL* monotonic non-decreasing, <= +12, L*95 <= 92 across 11-step grid x SYN,
// intermediate opacity, and already-over-ceiling input not brightened further.
#[test]
fn sclera_brighten_monotonic_capped_and_opacity_scaled() {
    let oklab = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt0");
    let enhancer = EyeEnhancer::new().expect("enhancer");

    for &l_star in &[60.0, 75.0, 88.0] {
        for &c_star in &[4.0, 8.0, 12.0] {
            let scene = build_syn_eye(
                &oklab, &mt, l_star, c_star, 30.0, 8.0, 50.0, false, true, false,
            );
            let before_lab = measure_mt1_region(&oklab, &mt, &scene.pixels, &scene.sclera);
            let before_l_mean: f64 =
                before_lab.iter().map(|p| p[0]).sum::<f64>() / before_lab.len() as f64;

            let mut prev_dl = -1e-9_f64;
            let mut dl_at_100 = 0.0_f64;
            for step in 0..=10_u8 {
                let brighten = step * 10;
                let mut out = scene.pixels.clone();
                let input = EyeInput {
                    width: scene.width,
                    height: scene.height,
                    sclera: &scene.sclera,
                    iris: &scene.iris,
                    eye: &scene.eye,
                    irises: &scene.irises,
                };
                let params = EyeEnhanceParams {
                    brighten,
                    vessel: 0,
                    detail: 0,
                };
                enhancer
                    .apply(&scene.stats, &mut out, &input, &params, 1.0)
                    .expect("apply");

                let after_lab = measure_mt1_region(&oklab, &mt, &out, &scene.sclera);
                let after_l_mean: f64 =
                    after_lab.iter().map(|p| p[0]).sum::<f64>() / after_lab.len() as f64;
                let dl = after_l_mean - before_l_mean;
                let mut l_vals: Vec<f64> = after_lab.iter().map(|p| p[0]).collect();
                let l95 = sorted_percentile(&mut l_vals, 0.95);
                let dh = mean_hue_delta_deg(&before_lab, &after_lab);

                assert!(
                    dl >= prev_dl - 1e-4,
                    "L*={l_star} C*={c_star} b={brighten}: non-monotonic dl={dl} < prev={prev_dl}"
                );
                assert!(
                    dl <= 12.0 + 1e-4,
                    "L*={l_star} C*={c_star} b={brighten}: dl={dl} > 12"
                );
                assert!(
                    l95 <= 92.0 + 1e-4,
                    "L*={l_star} C*={c_star} b={brighten}: l95={l95} > 92"
                );
                assert!(
                    dh <= 1.0,
                    "L*={l_star} C*={c_star} b={brighten}: mean |Δh_ab|={dh}° > 1°"
                );
                prev_dl = dl;
                if brighten == 100 {
                    dl_at_100 = dl;
                }
            }
            // Must actually brighten sclera on normal L*=60/75 inputs.
            if l_star <= 75.0 {
                assert!(
                    dl_at_100 > 2.0,
                    "L*={l_star} C*={c_star}: expected visible brightening, got dl={dl_at_100}"
                );
            }

            // Intermediate opacity (0.5) produces intermediate ΔL* strictly between 0 and full.
            if l_star == 75.0 && c_star == 8.0 {
                let mut out_half = scene.pixels.clone();
                let input = EyeInput {
                    width: scene.width,
                    height: scene.height,
                    sclera: &scene.sclera,
                    iris: &scene.iris,
                    eye: &scene.eye,
                    irises: &scene.irises,
                };
                enhancer
                    .apply(
                        &scene.stats,
                        &mut out_half,
                        &input,
                        &EyeEnhanceParams {
                            brighten: 100,
                            vessel: 0,
                            detail: 0,
                        },
                        0.5,
                    )
                    .expect("apply half");
                let after_half = measure_mt1_region(&oklab, &mt, &out_half, &scene.sclera);
                let dl_half = after_half.iter().map(|p| p[0]).sum::<f64>()
                    / after_half.len() as f64
                    - before_l_mean;
                assert!(
                    dl_half > 0.5 && dl_half < dl_at_100 - 0.5,
                    "half opacity dl={dl_half} not strictly between 0 and full={dl_at_100}"
                );
            }
        }
    }

    // Input already exceeding MT-1 L*95 = 92 (e.g. L*_mt1 ≈ 94.5) must NOT be brightened further.
    let mut over = build_syn_eye(&oklab, &mt, 88.0, 4.0, 30.0, 8.0, 50.0, false, false, false);
    let over_sclera_px = oklab_for_mt1_l(&oklab, &mt, 94.5);
    for &idx in &over.bg_sclera_idx {
        over.pixels[idx] = over_sclera_px;
    }
    over.stats.sclera = Some(region_stats_from_plane(&over.pixels, &over.sclera));
    let before_over = measure_mt1_region(&oklab, &mt, &over.pixels, &over.sclera);
    let mut before_ls: Vec<f64> = before_over.iter().map(|p| p[0]).collect();
    let l95_before = sorted_percentile(&mut before_ls, 0.95);
    assert!(
        l95_before > 93.0,
        "fixture must start above 92, got {l95_before}"
    );

    let mut out_over = over.pixels.clone();
    let input = EyeInput {
        width: over.width,
        height: over.height,
        sclera: &over.sclera,
        iris: &over.iris,
        eye: &over.eye,
        irises: &over.irises,
    };
    let report = enhancer
        .apply(
            &over.stats,
            &mut out_over,
            &input,
            &EyeEnhanceParams {
                brighten: 100,
                vessel: 0,
                detail: 0,
            },
            1.0,
        )
        .expect("apply over");
    let after_over = measure_mt1_region(&oklab, &mt, &out_over, &over.sclera);
    let mut after_ls: Vec<f64> = after_over.iter().map(|p| p[0]).collect();
    let l95_after = sorted_percentile(&mut after_ls, 0.95);
    assert!(
        l95_after <= l95_before + 1e-6,
        "over-ceiling sclera brightened: before={l95_before}, after={l95_after}"
    );
    assert!(
        report
            .cap_hits
            .iter()
            .any(|(hit, cnt)| *hit == CapHit::ScleraLMax && *cnt > 0),
        "expected ScleraLMax cap hit on over-ceiling sclera, got {:?}",
        report.cap_hits
    );
}

// TC-UNIT-EYE-002: Sclera chroma floor C*ab >= max(2, 0.35 * C*ab_before), catchlight bit-identical,
// and flat background p97 == median still brightens flat sclera while protecting strictly brighter catchlight.
#[test]
fn sclera_chroma_floor_and_catchlight_invariance() {
    let oklab = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt0");
    let enhancer = EyeEnhancer::new().expect("enhancer");

    for &c_star in &[2.2, 4.0, 8.0, 12.0] {
        let scene = build_syn_eye(&oklab, &mt, 75.0, c_star, 30.0, 8.0, 50.0, true, true, true);
        let before_lab = measure_mt1_region(&oklab, &mt, &scene.pixels, &scene.sclera);
        let c_before: f64 =
            before_lab.iter().map(|p| p[1].hypot(p[2])).sum::<f64>() / before_lab.len() as f64;

        let mut out = scene.pixels.clone();
        let input = EyeInput {
            width: scene.width,
            height: scene.height,
            sclera: &scene.sclera,
            iris: &scene.iris,
            eye: &scene.eye,
            irises: &scene.irises,
        };
        let report = enhancer
            .apply(
                &scene.stats,
                &mut out,
                &input,
                &EyeEnhanceParams {
                    brighten: 100,
                    vessel: 100,
                    detail: 100,
                },
                1.0,
            )
            .expect("apply");

        let after_lab = measure_mt1_region(&oklab, &mt, &out, &scene.sclera);
        let c_after: f64 =
            after_lab.iter().map(|p| p[1].hypot(p[2])).sum::<f64>() / after_lab.len() as f64;
        let floor = c_before.min(2.0_f64.max(0.35 * c_before));
        assert!(
            c_after >= floor - 1e-4,
            "C*={c_star}: c_after={c_after} < floor={floor} (c_before={c_before})"
        );
        if c_star <= 2.5 {
            assert!(
                report
                    .cap_hits
                    .iter()
                    .any(|(hit, cnt)| *hit == CapHit::ScleraCFloor && *cnt > 0),
                "expected ScleraCFloor hit at low chroma C*={c_star}, got {:?}",
                report.cap_hits
            );
        }

        // Catchlight pixels must be bit-identical across brighten + vessel + detail.
        assert!(!scene.catchlight_idx.is_empty());
        for &idx in &scene.catchlight_idx {
            assert_eq!(
                out[idx].map(f32::to_bits),
                scene.pixels[idx].map(f32::to_bits),
                "catchlight pixel {idx} modified: before={:?} after={:?}",
                scene.pixels[idx],
                out[idx]
            );
        }
    }

    // Flat sclera where p97 == l_med + a small catchlight strictly above p97:
    // flat sclera MUST brighten, catchlight MUST remain bit-identical.
    let mut flat = build_syn_eye(&oklab, &mt, 75.0, 6.0, 30.0, 8.0, 50.0, false, true, false);
    let uniform_sclera = oklab_for_lab_lch(&oklab, &mt, 75.0, 6.0, 45.0);
    for &idx in &flat.bg_sclera_idx {
        flat.pixels[idx] = uniform_sclera;
    }
    flat.stats.sclera = Some(region_stats_from_plane(&flat.pixels, &flat.sclera));
    let mut out_flat = flat.pixels.clone();
    let input = EyeInput {
        width: flat.width,
        height: flat.height,
        sclera: &flat.sclera,
        iris: &flat.iris,
        eye: &flat.eye,
        irises: &flat.irises,
    };
    enhancer
        .apply(
            &flat.stats,
            &mut out_flat,
            &input,
            &EyeEnhanceParams {
                brighten: 100,
                vessel: 0,
                detail: 0,
            },
            1.0,
        )
        .expect("apply flat");
    let first_bg = flat.bg_sclera_idx[0];
    assert!(
        out_flat[first_bg][0] > flat.pixels[first_bg][0] + 0.02,
        "flat sclera with p97 == l_med failed to brighten: before={} after={}",
        flat.pixels[first_bg][0],
        out_flat[first_bg][0]
    );
    for &idx in &flat.catchlight_idx {
        assert_eq!(
            out_flat[idx].map(f32::to_bits),
            flat.pixels[idx].map(f32::to_bits),
            "catchlight on flat sclera modified"
        );
    }
}

// TC-UNIT-EYE-003: Iris brighten keeps Oklab (a, b) invariant, pupil disk bit-identical,
// ΔL* iris <= +8, and sclera-iris contrast >= 0.85 * before (throttling green iris).
#[test]
fn iris_preserves_ab_pupil_and_sclera_contrast() {
    let oklab = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt0");
    let enhancer = EyeEnhancer::new().expect("enhancer");

    // Brown (L* 30), green (L* 55), very dark (L* 15), tight contrast, and negative contrast (iris brighter than sclera).
    let cases = [
        ("brown", 75.0, 30.0, 12.0, 45.0),
        ("green", 75.0, 55.0, 16.0, 140.0),
        ("very_dark", 75.0, 15.0, 4.0, 45.0),
        ("tight_contrast", 66.0, 58.0, 14.0, 135.0),
        ("non_positive_contrast", 60.0, 65.0, 10.0, 140.0),
    ];

    for (name, sclera_l, iris_l, iris_c, iris_h) in cases {
        let scene = build_syn_eye(
            &oklab, &mt, sclera_l, 6.0, iris_l, iris_c, iris_h, false, true, false,
        );
        let before_sclera = measure_mt1_region(&oklab, &mt, &scene.pixels, &scene.sclera);
        let before_iris = measure_mt1_region(&oklab, &mt, &scene.pixels, &scene.iris);
        let mut s_before_ls: Vec<f64> = before_sclera.iter().map(|p| p[0]).collect();
        let mut i_before_ls: Vec<f64> = before_iris.iter().map(|p| p[0]).collect();
        let contrast_before = sorted_median(&mut s_before_ls) - sorted_median(&mut i_before_ls);
        let iris_l_before =
            before_iris.iter().map(|p| p[0]).sum::<f64>() / before_iris.len() as f64;

        let mut out = scene.pixels.clone();
        let input = EyeInput {
            width: scene.width,
            height: scene.height,
            sclera: &scene.sclera,
            iris: &scene.iris,
            eye: &scene.eye,
            irises: &scene.irises,
        };
        let report = enhancer
            .apply(
                &scene.stats,
                &mut out,
                &input,
                &EyeEnhanceParams {
                    brighten: 100,
                    vessel: 0,
                    detail: 0,
                },
                1.0,
            )
            .expect("apply");

        let after_sclera = measure_mt1_region(&oklab, &mt, &out, &scene.sclera);
        let after_iris = measure_mt1_region(&oklab, &mt, &out, &scene.iris);
        let mut s_after_ls: Vec<f64> = after_sclera.iter().map(|p| p[0]).collect();
        let mut i_after_ls: Vec<f64> = after_iris.iter().map(|p| p[0]).collect();
        let contrast_after = sorted_median(&mut s_after_ls) - sorted_median(&mut i_after_ls);
        let iris_l_after = after_iris.iter().map(|p| p[0]).sum::<f64>() / after_iris.len() as f64;
        let iris_dl = iris_l_after - iris_l_before;

        assert!(iris_dl <= 8.0 + 1e-4, "{name}: iris ΔL*={iris_dl} > 8");
        let min_contrast = contrast_before - 0.15 * contrast_before.max(0.0);
        assert!(
            contrast_after >= min_contrast - 1e-4,
            "{name}: contrast_after={contrast_after} < min={min_contrast} (before={contrast_before})"
        );

        // Pure iris pixels keep Oklab (a, b) unchanged <= 1e-6.
        assert!(!scene.pure_iris_idx.is_empty());
        let mut any_iris_lifted = false;
        for &idx in &scene.pure_iris_idx {
            let da = (out[idx][1] - scene.pixels[idx][1]).abs();
            let db = (out[idx][2] - scene.pixels[idx][2]).abs();
            assert!(
                da <= 1e-6 && db <= 1e-6,
                "{name}: iris ab changed ({da}, {db})"
            );
            if out[idx][0] > scene.pixels[idx][0] + 1e-3 {
                any_iris_lifted = true;
            }
        }
        if name == "brown" {
            assert!(any_iris_lifted, "brown iris should brighten visibly");
        }

        // Pupil disk (rho <= 0.30) bit-identical.
        assert!(!scene.pupil_idx.is_empty());
        for &idx in &scene.pupil_idx {
            assert_eq!(
                out[idx].map(f32::to_bits),
                scene.pixels[idx].map(f32::to_bits),
                "{name}: pupil pixel {idx} changed"
            );
        }

        // Also test a sclera-capped high-L* scene with green iris where contrast throttling MUST engage.
        if name == "green" {
            let high_sclera = build_syn_eye(
                &oklab, &mt, 91.5, 5.0, 58.0, 14.0, 140.0, false, false, false,
            );
            let mut out_hi = high_sclera.pixels.clone();
            let input_hi = EyeInput {
                width: high_sclera.width,
                height: high_sclera.height,
                sclera: &high_sclera.sclera,
                iris: &high_sclera.iris,
                eye: &high_sclera.eye,
                irises: &high_sclera.irises,
            };
            let rep_hi = enhancer
                .apply(
                    &high_sclera.stats,
                    &mut out_hi,
                    &input_hi,
                    &EyeEnhanceParams {
                        brighten: 100,
                        vessel: 0,
                        detail: 0,
                    },
                    1.0,
                )
                .expect("apply hi");
            let b_s = measure_mt1_region(&oklab, &mt, &high_sclera.pixels, &high_sclera.sclera);
            let b_i = measure_mt1_region(&oklab, &mt, &high_sclera.pixels, &high_sclera.iris);
            let a_s = measure_mt1_region(&oklab, &mt, &out_hi, &high_sclera.sclera);
            let a_i = measure_mt1_region(&oklab, &mt, &out_hi, &high_sclera.iris);
            let c_b = sorted_median(&mut b_s.iter().map(|p| p[0]).collect::<Vec<_>>())
                - sorted_median(&mut b_i.iter().map(|p| p[0]).collect::<Vec<_>>());
            let c_a = sorted_median(&mut a_s.iter().map(|p| p[0]).collect::<Vec<_>>())
                - sorted_median(&mut a_i.iter().map(|p| p[0]).collect::<Vec<_>>());
            assert!(c_a >= c_b - 0.15 * c_b.max(0.0) - 1e-4);
            assert!(
                rep_hi
                    .cap_hits
                    .iter()
                    .any(|(hit, cnt)| *hit == CapHit::IrisContrast && *cnt > 0),
                "expected IrisContrast cap hit on tight bright-sclera/green-iris case, got {:?}",
                rep_hi.cap_hits
            );
            let _ = report;
        }
    }
}

// TC-UNIT-EYE-005: Eye detail sharpening overshoot vs 5x5 local min/max <= 0.005 L,
// increases high-frequency energy in eye band, keeps (a, b) and outside-band pixels bit-identical.
#[test]
fn eye_detail_respects_5x5_clamp_and_band_isolation() {
    let oklab = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt0");
    let enhancer = EyeEnhancer::new().expect("enhancer");
    let scene = build_syn_eye(&oklab, &mt, 75.0, 6.0, 30.0, 8.0, 50.0, false, true, true);

    let mut out = scene.pixels.clone();
    let input = EyeInput {
        width: scene.width,
        height: scene.height,
        sclera: &scene.sclera,
        iris: &scene.iris,
        eye: &scene.eye,
        irises: &scene.irises,
    };
    enhancer
        .apply(
            &scene.stats,
            &mut out,
            &input,
            &EyeEnhanceParams {
                brighten: 0,
                vessel: 0,
                detail: 100,
            },
            1.0,
        )
        .expect("apply detail");

    let (w, h) = (scene.width as usize, scene.height as usize);
    let mut max_overshoot = 0.0_f32;
    let mut hf_before = 0.0_f64;
    let mut hf_after = 0.0_f64;

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            // a, b must remain bit-identical for detail-only.
            assert_eq!(out[idx][1].to_bits(), scene.pixels[idx][1].to_bits());
            assert_eq!(out[idx][2].to_bits(), scene.pixels[idx][2].to_bits());

            // Compute exact 5x5 local min/max on input L.
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for dy in -2_isize..=2 {
                let ny = (y.cast_signed() + dy).clamp(0, h.cast_signed() - 1) as usize;
                for dx in -2_isize..=2 {
                    let nx = (x.cast_signed() + dx).clamp(0, w.cast_signed() - 1) as usize;
                    let lv = scene.pixels[ny * w + nx][0];
                    lo = lo.min(lv);
                    hi = hi.max(lv);
                }
            }
            let l_out = out[idx][0];
            let over = (lo - l_out).max(l_out - hi).max(0.0);
            max_overshoot = max_overshoot.max(over);

            // Track vertical Laplacian energy on eyelash/upper-lid region.
            if y >= 1 && y + 1 < h && (24..=72).contains(&x) && (12..=24).contains(&y) {
                let lap_in = 2.0 * f64::from(scene.pixels[idx][0])
                    - f64::from(scene.pixels[(y - 1) * w + x][0])
                    - f64::from(scene.pixels[(y + 1) * w + x][0]);
                let lap_out = 2.0 * f64::from(out[idx][0])
                    - f64::from(out[(y - 1) * w + x][0])
                    - f64::from(out[(y + 1) * w + x][0]);
                hf_before += lap_in * lap_in;
                hf_after += lap_out * lap_out;
            }
        }
    }

    assert!(
        max_overshoot <= 0.005 + 1e-6,
        "detail overshoot {max_overshoot} > 0.005"
    );
    println!(
        "detail=100 high-frequency energy ratio: {}",
        hf_after / hf_before
    );
    assert!(
        hf_after > hf_before * 1.15,
        "eyelash high-frequency energy did not increase: before={hf_before} after={hf_after}"
    );

    // Pixels outside eye band, catchlight, and pupil stay bit-identical.
    assert!(!scene.outside_eye_idx.is_empty());
    for &idx in &scene.outside_eye_idx {
        assert_eq!(
            out[idx].map(f32::to_bits),
            scene.pixels[idx].map(f32::to_bits),
            "outside eye band pixel {idx} changed"
        );
    }
    for &idx in scene.catchlight_idx.iter().chain(&scene.pupil_idx) {
        assert_eq!(
            out[idx].map(f32::to_bits),
            scene.pixels[idx].map(f32::to_bits),
            "protected pixel {idx} changed by detail"
        );
    }
}

// TC-UNIT-EYE-005: detail never changes (a, b), even when another slider is on and the
// lightness step of a saturated pixel would leave the gamut.
#[test]
fn detail_only_pixels_keep_ab_when_other_sliders_are_on() {
    let oklab = OklabWork::new().expect("oklab");
    let (w, h) = (16_u32, 16_u32);
    let n = (w * h) as usize;
    let (_, a, b) = gamut_map_chroma(0.50, 0.45, 0.10);
    let pixels: Vec<[f32; 3]> = (0..n)
        .map(|i| [if (i / 16) % 4 < 2 { 0.50 } else { 0.60 }, a, b])
        .collect();
    let zeros = vec![0.0_f32; n];
    let eye = vec![1.0_f32; n];
    let stats = FeatureStats {
        face_id: "0123456789abcdef".into(),
        iod_px: 100.0,
        sclera: None,
        iris: None,
        teeth: None,
        lips: None,
        iris_lambda_lut: [1.0; 101],
        vesselness: Vec::new(),
    };
    let input = EyeInput {
        width: w,
        height: h,
        sclera: &zeros,
        iris: &zeros,
        eye: &eye,
        irises: &[],
    };
    let params = EyeEnhanceParams {
        brighten: 50,
        vessel: 50,
        detail: 100,
    };
    let mut out = pixels.clone();
    let report = apply_eye_enhance(&stats, &mut out, &input, &params, 1.0).expect("apply");
    assert!(
        report.cap_hits.iter().any(|(hit, _)| *hit == CapHit::Gamut),
        "fixture must reach the gamut boundary"
    );
    assert!(out.iter().zip(&pixels).any(|(o, p)| o[0] > p[0]));
    for (o, p) in out.iter().zip(&pixels) {
        assert_eq!([o[1], o[2]], [p[1], p[2]]);
        assert!(is_in_work_gamut(&oklab, *o));
    }
}

// TC-UNIT-FEAT-002: Identity for zero sliders, opacity 0, empty masks, and per-parameter isolation
// (including vessel-only red excess removal leaving >= 20% and background ΔE00 <= 0.5).
#[test]
fn identity_and_per_parameter_isolation() {
    let oklab = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt0");
    let enhancer = EyeEnhancer::new().expect("enhancer");
    let scene = build_syn_eye(&oklab, &mt, 75.0, 6.0, 30.0, 8.0, 50.0, true, true, true);
    let input = EyeInput {
        width: scene.width,
        height: scene.height,
        sclera: &scene.sclera,
        iris: &scene.iris,
        eye: &scene.eye,
        irises: &scene.irises,
    };

    // 1. All zeros -> bit-identical.
    let mut out_zero = scene.pixels.clone();
    let rep = enhancer
        .apply(
            &scene.stats,
            &mut out_zero,
            &input,
            &EyeEnhanceParams::default(),
            1.0,
        )
        .expect("zero");
    assert!(rep.cap_hits.is_empty());
    assert_eq!(
        out_zero
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>(),
        scene
            .pixels
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    );

    // 2. Opacity 0 with max sliders -> bit-identical.
    let mut out_op0 = scene.pixels.clone();
    let rep = enhancer
        .apply(
            &scene.stats,
            &mut out_op0,
            &input,
            &EyeEnhanceParams {
                brighten: 100,
                vessel: 100,
                detail: 100,
            },
            0.0,
        )
        .expect("op0");
    assert!(rep.cap_hits.is_empty());
    assert_eq!(
        out_op0
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>(),
        scene
            .pixels
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    );

    // 3. Zero masks -> bit-identical.
    let zeros = vec![0.0_f32; scene.pixels.len()];
    let empty_input = EyeInput {
        width: scene.width,
        height: scene.height,
        sclera: &zeros,
        iris: &zeros,
        eye: &zeros,
        irises: &scene.irises,
    };
    let mut out_nomask = scene.pixels.clone();
    enhancer
        .apply(
            &scene.stats,
            &mut out_nomask,
            &empty_input,
            &EyeEnhanceParams {
                brighten: 100,
                vessel: 100,
                detail: 100,
            },
            1.0,
        )
        .expect("nomask");
    assert_eq!(
        out_nomask
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>(),
        scene
            .pixels
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    );

    // 4. Vessel-only: reduces synthetic red vessel excess by 70-80% (>= 20% left),
    // keeps non-vessel sclera ΔE00 <= 0.5, and keeps iris + skin bit-identical.
    let mut out_vessel = scene.pixels.clone();
    apply_eye_enhance(
        &scene.stats,
        &mut out_vessel,
        &input,
        &EyeEnhanceParams {
            brighten: 0,
            vessel: 100,
            detail: 0,
        },
        1.0,
    )
    .expect("vessel");

    let a_med = f64::from(scene.stats.sclera.expect("sclera stats").a_med);
    let mut excess_before = 0.0_f64;
    let mut excess_after = 0.0_f64;
    for &idx in &scene.vessel_idx {
        excess_before += (f64::from(scene.pixels[idx][1]) - a_med).max(0.0);
        excess_after += (f64::from(out_vessel[idx][1]) - a_med).max(0.0);
    }
    let reduction = 1.0 - excess_after / excess_before;
    assert!(
        (0.70..=0.801).contains(&reduction),
        "vessel reduction {reduction} outside [0.70, 0.80]"
    );

    let mut max_bg_de = 0.0_f64;
    for &idx in &scene.bg_sclera_idx {
        let rgb_b = oklab
            .to_work(scene.pixels[idx].map(f64::from))
            .map(|c| c as f32);
        let rgb_a = oklab
            .to_work(out_vessel[idx].map(f64::from))
            .map(|c| c as f32);
        let de = delta_e_2000(mt.mt1(rgb_b), mt.mt1(rgb_a));
        max_bg_de = max_bg_de.max(de);
    }
    assert!(
        max_bg_de <= 0.5,
        "non-vessel sclera shifted too much: max ΔE00={max_bg_de}"
    );
    for &idx in scene.pure_iris_idx.iter().chain(&scene.outside_eye_idx) {
        assert_eq!(
            out_vessel[idx].map(f32::to_bits),
            scene.pixels[idx].map(f32::to_bits),
            "vessel-only touched non-sclera pixel {idx}"
        );
    }
}

// REQ-R04-11: Gamut mapping preserves in-gamut bits, preserves L and h, keeps HDR > 1,
// and eliminates negative linear Rec.2020 channels.
#[test]
fn gamut_map_chroma_preserves_in_gamut_and_hue() {
    let oklab = OklabWork::new().expect("oklab");

    // In-gamut pixel (including HDR > 1.0) stays bit-identical.
    for rgb in [[0.18, 0.18, 0.18], [0.8, 0.6, 0.5], [2.5, 1.8, 1.2]] {
        let lab = oklab.from_work(rgb).map(|v| v as f32);
        assert!(is_in_work_gamut(&oklab, lab));
        let (ml, ma, mb) = gamut_map_chroma(lab[0], lab[1], lab[2]);
        assert_eq!(
            [ml.to_bits(), ma.to_bits(), mb.to_bits()],
            lab.map(f32::to_bits)
        );
    }

    // Out-of-gamut high-chroma Oklab colors map to non-negative Rec.2020 with fixed L and h.
    for (l, a, b) in [
        (0.50_f32, 0.45_f32, 0.10_f32),
        (0.50, -0.45, 0.25),
        (0.50, 0.15, -0.55),
    ] {
        assert!(
            !is_in_work_gamut(&oklab, [l, a, b]),
            "test input ({l}, {a}, {b}) should be out of Rec.2020 gamut"
        );
        let (ml, ma, mb) = gamut_map_chroma(l, a, b);
        assert_eq!(ml.to_bits(), l.to_bits(), "L must stay exact");
        assert!(
            is_in_work_gamut(&oklab, [ml, ma, mb]),
            "mapped ({ml}, {ma}, {mb}) still out of gamut"
        );
        let h_in = b.atan2(a);
        let h_out = mb.atan2(ma);
        let dh = ((h_out - h_in).to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
        assert!(dh.abs() < 1e-2, "hue drifted by {dh}°");
    }

    // Out-of-gamut candidate produced inside eye_enhance triggers CapHit::Gamut and yields valid RGB.
    let mut oog_pixels = vec![[0.50_f32, 0.45_f32, 0.10_f32]; 16];
    let sclera = vec![1.0_f32; 16];
    let zeros = vec![0.0_f32; 16];
    let stats = FeatureStats {
        face_id: "0123456789abcdef".into(),
        iod_px: 20.0,
        sclera: Some(region_stats_from_plane(&oog_pixels, &sclera)),
        iris: None,
        teeth: None,
        lips: None,
        iris_lambda_lut: [1.0; 101],
        vesselness: Vec::new(),
    };
    let input = EyeInput {
        width: 4,
        height: 4,
        sclera: &sclera,
        iris: &zeros,
        eye: &sclera,
        irises: &[],
    };
    let rep = apply_eye_enhance(
        &stats,
        &mut oog_pixels,
        &input,
        &EyeEnhanceParams {
            brighten: 100,
            vessel: 0,
            detail: 0,
        },
        1.0,
    )
    .expect("apply oog");
    assert!(
        rep.cap_hits
            .iter()
            .any(|(hit, cnt)| *hit == CapHit::Gamut && *cnt > 0),
        "expected CapHit::Gamut on out-of-gamut candidate, got {:?}",
        rep.cap_hits
    );
    for px in &oog_pixels {
        assert!(is_in_work_gamut(&oklab, *px));
    }
}

// TC-UNIT-EYE-001, TC-UNIT-EYE-002, TC-UNIT-EYE-003, TC-UNIT-EYE-005 (DoD: proptest >= 2000 cases):
// Hard caps in Lab D50 MT-1 hold across randomized valid & over-ceiling eye colors and sliders.
proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2048,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn proptest_eye_enhance_hard_caps_hold(
        // Integer ranges mapped to floats to avoid proptest 1.12 float_samplers bug.
        sclera_l_i in 450_u32..=1180,
        sclera_a_i in -40_i32..=80,
        sclera_b_i in -40_i32..=80,
        iris_l_i in 200_u32..=900,
        iris_a_i in -80_i32..=80,
        iris_b_i in -80_i32..=80,
        brighten in 0_u8..=100,
        vessel in 0_u8..=100,
        detail in 0_u8..=100,
        opacity_i in 0_u8..=100,
    ) {
        let oklab = OklabWork::new().expect("oklab");
        let mt = Mt0::new().expect("mt0");
        let enhancer = EyeEnhancer::new().expect("enhancer");

        let clamp_gamut = |l: f32, a: f32, b: f32| -> [f32; 3] {
            let (ml, ma, mb) = gamut_map_chroma(l, a, b);
            [ml, ma, mb]
        };
        let s_px = clamp_gamut(
            sclera_l_i as f32 / 1000.0,
            sclera_a_i as f32 / 1000.0,
            sclera_b_i as f32 / 1000.0,
        );
        let i_px = clamp_gamut(
            iris_l_i as f32 / 1000.0,
            iris_a_i as f32 / 1000.0,
            iris_b_i as f32 / 1000.0,
        );
        let pupil_px = [0.15_f32, 0.0, 0.0];
        let cl_px = [1.05_f32.max(s_px[0] + 0.08), 0.0, 0.0];

        // Compact 12x10 synthetic ROI for fast 2048-case execution.
        let (w, h) = (12_u32, 10_u32);
        let n = (w * h) as usize;
        let mut pixels = vec![[0.55_f32, 0.03, 0.04]; n];
        let mut sclera = vec![0.0_f32; n];
        let mut iris = vec![0.0_f32; n];
        let mut eye = vec![0.0_f32; n];
        let mut vesselness = vec![0_u16; n];
        let circle = IrisCircle { cx: 6.0, cy: 5.0, radius: 3.0 };

        let mut cl_idx = 0_usize;
        let mut pupil_indices = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let in_eye = (1..=10).contains(&x) && (2..=7).contains(&y);
                if in_eye {
                    eye[idx] = 1.0;
                    let d = (px - circle.cx).hypot(py - circle.cy);
                    if d <= circle.radius {
                        iris[idx] = 1.0;
                        if d / circle.radius <= 0.30 {
                            pixels[idx] = pupil_px;
                            pupil_indices.push(idx);
                        } else {
                            pixels[idx] = i_px;
                        }
                    } else {
                        sclera[idx] = 1.0;
                        if x == 9 && y == 4 {
                            pixels[idx] = cl_px;
                            cl_idx = idx;
                        } else if x == 2 && y == 5 {
                            pixels[idx] = clamp_gamut(s_px[0], s_px[1] + 0.03, s_px[2]);
                            vesselness[idx] = 0x3c00 /* f16 1.0 */;
                        } else {
                            pixels[idx] = s_px;
                        }
                    }
                }
            }
        }

        let stats = FeatureStats {
            face_id: "0123456789abcdef".into(),
            iod_px: 20.0,
            sclera: Some(region_stats_from_plane(&pixels, &sclera)),
            iris: Some(region_stats_from_plane(&pixels, &iris)),
            teeth: None,
            lips: None,
            iris_lambda_lut: [1.0; 101],
            vesselness,
        };
        let input = EyeInput {
            width: w,
            height: h,
            sclera: &sclera,
            iris: &iris,
            eye: &eye,
            irises: std::slice::from_ref(&circle),
        };
        let params = EyeEnhanceParams { brighten, vessel, detail };
        let opacity = f32::from(opacity_i) / 100.0;

        let mut out = pixels.clone();
        enhancer
            .apply(&stats, &mut out, &input, &params, opacity)
            .expect("apply");

        // 1. Catchlight and pupil bit-identical.
        prop_assert_eq!(out[cl_idx].map(f32::to_bits), pixels[cl_idx].map(f32::to_bits));
        for &idx in &pupil_indices {
            prop_assert_eq!(out[idx].map(f32::to_bits), pixels[idx].map(f32::to_bits));
        }

        // 2. Every modified pixel is in linear Rec.2020 gamut (no channel < 0).
        for (before, after) in pixels.iter().zip(&out) {
            if after.map(f32::to_bits) != before.map(f32::to_bits) {
                prop_assert!(is_in_work_gamut(&oklab, *after));
            }
        }

        // 3. Sclera §5 Lab D50 hard caps.
        let b_s = measure_mt1_region(&oklab, &mt, &pixels, &sclera);
        let a_s = measure_mt1_region(&oklab, &mt, &out, &sclera);
        let l95_b = sorted_percentile(&mut b_s.iter().map(|p| p[0]).collect::<Vec<_>>(), 0.95);
        let l95_a = sorted_percentile(&mut a_s.iter().map(|p| p[0]).collect::<Vec<_>>(), 0.95);
        prop_assert!(l95_a <= 92.0_f64.max(l95_b) + 1e-4, "l95_a={l95_a} l95_b={l95_b}");

        let dl_s = (a_s.iter().map(|p| p[0]).sum::<f64>() - b_s.iter().map(|p| p[0]).sum::<f64>())
            / b_s.len() as f64;
        prop_assert!(dl_s <= 12.0 + 1e-4, "sclera dl={dl_s}");

        let c_b = b_s.iter().map(|p| p[1].hypot(p[2])).sum::<f64>() / b_s.len() as f64;
        let c_a = a_s.iter().map(|p| p[1].hypot(p[2])).sum::<f64>() / a_s.len() as f64;
        let c_floor = c_b.min(2.0_f64.max(0.35 * c_b));
        prop_assert!(c_a >= c_floor - 1e-4, "c_a={c_a} < floor={c_floor} (c_b={c_b})");

        // 4. Iris §5 Lab D50 hard caps & contrast retention.
        let b_i = measure_mt1_region(&oklab, &mt, &pixels, &iris);
        let a_i = measure_mt1_region(&oklab, &mt, &out, &iris);
        let dl_i = (a_i.iter().map(|p| p[0]).sum::<f64>() - b_i.iter().map(|p| p[0]).sum::<f64>())
            / b_i.len() as f64;
        prop_assert!(dl_i <= 8.0 + 1e-4, "iris dl={dl_i}");

        let med_sb = sorted_median(&mut b_s.iter().map(|p| p[0]).collect::<Vec<_>>());
        let med_ib = sorted_median(&mut b_i.iter().map(|p| p[0]).collect::<Vec<_>>());
        let med_sa = sorted_median(&mut a_s.iter().map(|p| p[0]).collect::<Vec<_>>());
        let med_ia = sorted_median(&mut a_i.iter().map(|p| p[0]).collect::<Vec<_>>());
        let contrast_b = med_sb - med_ib;
        let contrast_a = med_sa - med_ia;
        let min_contrast = contrast_b - 0.15 * contrast_b.max(0.0);
        prop_assert!(
            contrast_a >= min_contrast - 1e-4,
            "contrast_a={contrast_a} < min={min_contrast}"
        );
    }
}

// TC-UNIT-FEAT-002: the layer runs on the output of T-R04-02 `prepare` (reduced eye ROI).
#[test]
fn apply_prepared_maps_the_roi_vesselness_onto_the_source_crop() {
    let scene = syn_features::Scene::new([960, 640], 400.0, 42, 1, true);
    let key = FeatureStatsKey {
        mask: [1; 32],
        face_id: FaceId(1),
        input: [2; 32],
        impl_version: 1,
    };
    let prepared = prepare(
        key,
        &scene.oklab,
        scene.size,
        scene.masks(),
        &scene.lips_outer,
        scene.iod,
    )
    .expect("prepare");
    let roi = prepared.eye_roi.expect("eye ROI");
    assert_ne!(roi.size, roi.source_size, "the ROI must be downsampled");

    let irises = [-0.5_f32, 0.5].map(|side| IrisCircle {
        cx: 480.0 + side * scene.iod,
        cy: 640.0 * 0.27,
        radius: 0.103 * scene.iod,
    });
    let masks = scene.masks();
    let input = EyeInput::from_feature_masks(&masks, 960, 640, &irises);
    let params = EyeEnhanceParams {
        brighten: 0,
        vessel: 100,
        detail: 0,
    };
    let enhancer = EyeEnhancer::new().expect("enhancer");
    let a_med = prepared.stats.sclera.expect("sclera").a_med;
    // Remaining redness on the vessel pixels of the left and right eye.
    let excess = |out: &[[f32; 3]]| {
        let mut sum = [0.0_f32; 2];
        for &[x, y] in &scene.vessel {
            sum[usize::from(x >= 480)] += out[(y * 960 + x) as usize][1] - a_med;
        }
        sum
    };
    let run = |prepared: &PreparedFeatures| {
        let mut out = scene.oklab.clone();
        enhancer
            .apply_prepared(prepared, &mut out, &input, &params, 1.0)
            .expect("apply");
        out
    };

    let before = excess(&scene.oklab);
    let real = excess(&run(&prepared));
    for side in 0..2 {
        assert!(real[side] < before[side] && real[side] > 0.2 * before[side]);
    }

    // Ridge plane set on the left half of the ROI only: the left eye must lose more.
    let mut split = prepared.clone();
    for (i, v) in split.stats.vesselness.iter_mut().enumerate() {
        *v = if i % (roi.size[0] as usize) < roi.size[0] as usize / 2 {
            0x3c00 // f16 1.0
        } else {
            0
        };
    }
    let split = excess(&run(&split));
    assert!(
        before[0] - split[0] > 1.5 * (before[1] - split[1]),
        "{split:?}"
    );

    // Catchlights (above the eye-union p97) keep their input bits.
    let mut out = scene.oklab.clone();
    let all = EyeEnhanceParams {
        brighten: 100,
        vessel: 100,
        detail: 100,
    };
    enhancer
        .apply_prepared(&prepared, &mut out, &input, &all, 1.0)
        .expect("apply");
    let p97 = prepared.eye_p97_l.expect("p97");
    let mut catchlights = 0;
    for (i, px) in scene.oklab.iter().enumerate() {
        if scene.masks().eye[i] > 0.0 && px[0] > p97 + 0.02 {
            catchlights += 1;
            assert_eq!(out[i].map(f32::to_bits), px.map(f32::to_bits));
        }
    }
    assert!(catchlights > 0);

    // A crop that does not contain the prepared ROI is rejected.
    let small = vec![0.0; 16];
    let wrong = EyeInput {
        width: 4,
        height: 4,
        sclera: &small,
        iris: &small,
        eye: &small,
        irises: &[],
    };
    let mut px = vec![[0.5, 0.0, 0.0]; 16];
    assert!(
        enhancer
            .apply_prepared(&prepared, &mut px, &wrong, &all, 1.0)
            .is_err()
    );
}

// TC-UNIT-EYE-005: CHG-0094 minimum lash energy gain across the full measured table.
#[test]
fn eye_detail_meets_chg_0094_lash_energy_limits() {
    let enhancer = EyeEnhancer::new().expect("enhancer");
    let params = EyeEnhanceParams {
        brighten: 0,
        vessel: 0,
        detail: 100,
    };
    for iod in [80.0_f32, 200.0, 400.0, 800.0] {
        for blur in [0.5_f32, 1.0] {
            for width_px in [1.0_f32, 2.0, 4.0, 8.0] {
                let (w, h) = (iod as usize, (0.5 * iod) as usize);
                let (cx, cy) = (0.5 * iod, 0.325 * iod);
                let lid = (cy - 0.126 * iod) as usize;
                let rows = (cy - 0.206 * iod) as usize..lid;
                let cols = (0.35 * iod) as usize..(0.65 * iod) as usize;
                // Vertical lashes every 4 widths: box coverage, then lens blur.
                let coverage: Vec<f32> = (0..w)
                    .map(|x| {
                        let inside = (0..16_u8).filter(|&k| {
                            let p = x as f32 + (f32::from(k) + 0.5) / 16.0;
                            (p % (4.0 * width_px)) < width_px
                        });
                        inside.count() as f32 / 16.0
                    })
                    .collect();
                let profile: Vec<f32> = (0..w)
                    .map(|x| {
                        let (mut sum, mut norm) = (0.0, 0.0);
                        for dx in -4_isize..=4 {
                            let g = (-0.5 * (dx as f32 / blur).powi(2)).exp();
                            let i = (x.cast_signed() + dx).clamp(0, w.cast_signed() - 1);
                            sum += g * coverage[i.cast_unsigned()];
                            norm += g;
                        }
                        0.62 - 0.37 * sum / norm
                    })
                    .collect();
                let mut pixels = vec![[0.62_f32, 0.02, 0.02]; w * h];
                let mut eye = vec![0.0_f32; w * h];
                for y in 0..h {
                    for x in 0..w {
                        if rows.contains(&y) && cols.contains(&x) {
                            pixels[y * w + x][0] = profile[x];
                        }
                        let ex = (x as f32 + 0.5 - cx) / (0.31 * iod);
                        let ey = (y as f32 + 0.5 - cy) / (0.126 * iod);
                        if ex * ex + ey * ey <= 1.0 {
                            eye[y * w + x] = 1.0;
                        }
                    }
                }
                let stats = FeatureStats {
                    face_id: String::new(),
                    iod_px: iod,
                    sclera: None,
                    iris: None,
                    teeth: None,
                    lips: None,
                    iris_lambda_lut: [0.0; 101],
                    vesselness: Vec::new(),
                };
                let none = vec![0.0; w * h];
                let input = EyeInput {
                    width: w as u32,
                    height: h as u32,
                    sclera: &none,
                    iris: &none,
                    eye: &eye,
                    irises: &[],
                };
                let mut out = pixels.clone();
                enhancer
                    .apply(&stats, &mut out, &input, &params, 1.0)
                    .expect("detail");
                let energy = |image: &[[f32; 3]]| {
                    let mut sum = 0.0_f64;
                    for y in rows.start + 2..rows.end - 2 {
                        for x in cols.start + 2..cols.end - 2 {
                            let i = y * w + x;
                            let lap = 4.0 * image[i][0]
                                - image[i - 1][0]
                                - image[i + 1][0]
                                - image[i - w][0]
                                - image[i + w][0];
                            sum += f64::from(lap).powi(2);
                        }
                    }
                    sum
                };
                let gain_percent = 100.0 * (energy(&out) / energy(&pixels) - 1.0);
                let min_gain_percent = if width_px >= 2.0 && blur <= 0.5 {
                    40.0
                } else {
                    10.0
                };
                println!(
                    "IOD {iod} px, blur {blur} px, lash {width_px} px: gain {gain_percent:+.6} %"
                );
                assert!(
                    gain_percent >= min_gain_percent,
                    "IOD {iod} px, blur {blur} px, lash {width_px} px: gain {gain_percent:+.6} % < {min_gain_percent:+} %"
                );
            }
        }
    }
}
