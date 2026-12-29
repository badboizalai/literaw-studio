#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::unwrap_used
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use literaw_ai::{
    face::{
        LANDMARK_COUNT,
        regions::{FACE_OVAL, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
    },
    parsing::smoothstep,
};
use literaw_color::oklab::OklabWork;
use literaw_retouch::skin::{
    DnbScale, SkinMode, SkinSmoothParams, TRS_MIN,
    bands::{SkinBands, decompose},
    dnb::{dnb_delta, neutral_gray_deltas, observe_view, prepare_dnb, raw_correction},
    gauss::normalized_gaussian,
    level_defaults,
    metrics::{FaceCrop, SkinMetrics, measure_skin},
    smooth::{apply_delta, freqsep_band_deltas, highpass_band_deltas},
    stats::robust_sigma,
};

const SIZE: u32 = 480;
const FACE: f32 = 384.0;

fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not {expected} ± {tolerance}"
    );
}

// TC-UNIT-DB-001
#[test]
fn residual_gate_and_dodge_burn_weights_before_centering() {
    let sigma = 0.05;
    for burn in [0, 70, 100] {
        for (ratio, gate) in [
            (0.0, 0.0),
            (0.39, 0.0),
            (0.4, 0.0),
            (0.8, 0.5),
            (1.2, 1.0),
            (2.0, 1.0),
        ] {
            let residual = ratio * sigma;
            assert_near(
                raw_correction(-residual, sigma, burn),
                residual * gate,
                1e-7,
            );
            assert_near(
                raw_correction(residual, sigma, burn),
                -residual * gate * f32::from(burn) / 100.0,
                1e-7,
            );
        }
    }
    assert_near(raw_correction(-2e-6, 0.0, 100), 2e-6, 1e-9);
}

// TC-UNIT-DB-001
#[test]
fn roi_preparation_uses_the_scaled_reference_contour_and_alpha_weighted_mean() {
    let size = [32, 32];
    let face_width = 24.0;
    let (l, alpha) = syn_skin::sample(size[0], size[1], face_width, 17);
    let support: Vec<_> = alpha.iter().map(|&a| smoothstep(0.3, 0.7, a)).collect();
    let blur = |plane: &[f32], sigma| normalized_gaussian(plane, &support, size[0], size[1], sigma);
    let b0 = blur(&l, 0.006 * face_width);
    for (scale, factor) in [
        (DnbScale::Fine, 0.015),
        (DnbScale::Medium, 0.03),
        (DnbScale::Coarse, 0.06),
    ] {
        for contour in [0, 50, 100] {
            let params = SkinSmoothParams {
                dnb_scale: scale,
                dnb_contour: contour,
                dnb_burn: 70,
                ..SkinSmoothParams::default()
            };
            let field = prepare_dnb(&l, &b0, &support, &alpha, size, face_width, &params);
            let r = blur(&l, factor * face_width);
            assert_eq!(field.reference, r);
            let d: Vec<_> = b0.iter().zip(r).map(|(&b, r)| b - r).collect();
            let contour_blur = blur(&d, 2.0 * factor * face_width);
            let effective: Vec<_> = (0..d.len())
                .map(|i| d[i] - f32::from(contour) / 100.0 * contour_blur[i])
                .collect();
            let sigma = robust_sigma(&effective, &support);
            assert_near(field.sigma_d, sigma, 1e-7);
            let h: Vec<_> = effective
                .iter()
                .map(|&d| {
                    let gate = smoothstep(0.4, 1.2, d.abs() / sigma.max(1e-6));
                    let burn = if d > 0.0 { 0.7 } else { 1.0 };
                    -d * gate * burn
                })
                .collect();
            let mean = h
                .iter()
                .zip(&alpha)
                .map(|(&h, &a)| f64::from(h) * f64::from(a))
                .sum::<f64>()
                / alpha.iter().map(|&a| f64::from(a)).sum::<f64>();
            let centered: Vec<_> = h.iter().map(|&h| h - mean as f32).collect();
            let expected = blur(&centered, 0.004 * face_width);
            for (&actual, expected) in field.smoothed.iter().zip(expected) {
                assert_near(actual, expected, 1e-6);
            }
        }
    }
}

// TC-UNIT-DB-001
#[test]
fn target_gain_uses_strength_caps_and_tone_weight() {
    for sign in [-1.0, 1.0] {
        assert_near(dnb_delta(sign * 0.1, 0.6, 50), sign * 0.045, 1e-7);
        assert_near(dnb_delta(sign, 0.6, 100), sign * 0.12, 1e-7);
        assert_near(dnb_delta(sign, 0.2, 100), sign * 0.05, 1e-7);
        assert_near(dnb_delta(sign, 0.06, 100), sign * 0.0075, 1e-7);
        assert_near(dnb_delta(sign, 0.96, 100), sign * 0.06, 1e-7);
        for b1 in [-0.2, 0.02, 1.0, 1.2] {
            assert_near(dnb_delta(sign, b1, 100), 0.0, 0.0);
        }
    }
    assert_near(dnb_delta(f32::NAN, 0.6, 0), 0.0, 0.0);
}

// TC-UNIT-DB-001
#[test]
fn pore_term_is_separate_and_zero_at_full_texture() {
    for (amount, texture, coefficient) in [
        (100, 100, 0.0),
        (0, 0, 0.0),
        (50, 70, -0.15),
        (100, 0, -1.0),
    ] {
        let params = SkinSmoothParams {
            mode: SkinMode::NeutralGray,
            amount,
            texture,
            dnb: 50,
            ..SkinSmoothParams::default()
        };
        let [pore, db] = neutral_gray_deltas(0.04, 0.08, 0.6, &params);
        assert_near(
            pore,
            coefficient * 0.04,
            if coefficient == 0.0 { 0.0 } else { 1e-6 },
        );
        assert_near(db, 0.036, 1e-6);
    }
}

// TC-UNIT-DB-001
#[test]
fn observation_uses_raw_b0_minus_reference_and_is_neutral_off_skin() {
    for (b0, r, sigma, alpha, expected) in [
        (0.95, 0.50, 0.05, 1.0, 1.0),
        (0.60, 0.50, 0.05, 1.0, 0.8),
        (0.60, 0.50, 0.05, 0.4, 0.8),
        (0.50, 0.50, 0.0, 1.0, 0.5),
        (0.40, 0.50, 0.05, 1.0, 0.2),
        (0.05, 0.50, 0.05, 1.0, 0.0),
        (f32::NAN, f32::NAN, f32::NAN, 0.0, 0.5),
    ] {
        assert_near(observe_view(b0, r, sigma, alpha), expected, 1.0 / 255.0);
    }
}

struct Scene {
    oklab: OklabWork,
    before: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    bands: SkinBands,
    smoothed: Vec<f32>,
    sigmas: [f32; 2],
    landmarks: [[f32; 2]; LANDMARK_COUNT],
}

impl Scene {
    fn new() -> Self {
        let (l, alpha) = syn_skin::sample(SIZE, SIZE, FACE, 2026);
        let support: Vec<_> = alpha.iter().map(|&a| smoothstep(0.3, 0.7, a)).collect();
        let bands = decompose(&l, &support, SIZE, SIZE, FACE, 1.0);
        let b0: Vec<_> = l.iter().zip(&bands.p).map(|(&l, &p)| l - p).collect();
        let smoothed = prepare_dnb(
            &l,
            &b0,
            &support,
            &alpha,
            [SIZE; 2],
            FACE,
            &SkinSmoothParams::default(),
        )
        .smoothed;
        let sigmas = [&bands.t, &bands.m].map(|band| robust_sigma(band, &support));
        let oklab = OklabWork::new().unwrap();
        let before = l
            .into_iter()
            .map(|l| oklab.to_work([f64::from(l), 0.04, 0.05]).map(|x| x as f32))
            .collect();
        let at = |x: f32, y: f32| [x, y].map(|v| SIZE as f32 / 2.0 + v * FACE);
        let mut landmarks = [at(0.0, 0.0); LANDMARK_COUNT];
        for (i, &index) in FACE_OVAL.iter().enumerate() {
            let (dx, dy) = (i as f32 / FACE_OVAL.len() as f32 * std::f32::consts::TAU).sin_cos();
            landmarks[usize::from(index)] = at(0.5 * dx, -0.54 * dy);
        }
        for (patch, side) in [(SKIN_PATCH_LEFT, 1.0), (SKIN_PATCH_RIGHT, -1.0)] {
            for (&index, [x, y]) in patch.iter().zip([[0.17, 0.0], [0.3, 0.03], [0.2, 0.15]]) {
                landmarks[usize::from(index)] = at(side * x, y);
            }
        }
        Self {
            oklab,
            before,
            alpha,
            bands,
            smoothed,
            sigmas,
            landmarks,
        }
    }

    fn measure(&self, params: &SkinSmoothParams) -> SkinMetrics {
        let mut pixels = self.before.clone();
        apply_delta(&self.oklab, &mut pixels, &self.alpha, |i| {
            let [p, t, m, c] =
                [&self.bands.p, &self.bands.t, &self.bands.m, &self.bands.c].map(|b| b[i]);
            let h_s = self.smoothed[i];
            let b1 = m + c;
            match params.mode {
                SkinMode::NeutralGray => neutral_gray_deltas(p, h_s, b1, params).into_iter().sum(),
                SkinMode::Highpass => {
                    highpass_band_deltas(p, t, self.sigmas[0], params.amount, params.texture)
                        .into_iter()
                        .sum::<f32>()
                        + dnb_delta(h_s, b1, params.dnb)
                }
                SkinMode::Freqsep | SkinMode::Ai => {
                    freqsep_band_deltas([p, t, m], self.sigmas, params)
                        .into_iter()
                        .sum::<f32>()
                        + dnb_delta(h_s, b1, params.dnb)
                }
            }
        });
        let metrics = measure_skin(
            "syn",
            &FaceCrop {
                width: SIZE,
                height: SIZE,
                before: &self.before,
                after: &pixels,
                face_skin: &self.alpha,
                landmarks: &self.landmarks,
                face_width: FACE,
            },
        )
        .unwrap();
        assert!(metrics.trs_reliable);
        metrics
    }
}

// TC-UNIT-DB-001
#[test]
fn mode_c_reduces_unevenness_as_strength_increases_without_shifting_mean() {
    let scene = Scene::new();
    let scores = [30, 50, 80].map(|dnb| {
        scene.measure(&SkinSmoothParams {
            mode: SkinMode::NeutralGray,
            dnb,
            texture: 90,
            ..SkinSmoothParams::default()
        })
    });
    let reduction = scores.each_ref().map(|m| m.uneven_reduction);
    let trs = scores.each_ref().map(|m| m.trs);
    let mean_dl = scores.each_ref().map(|m| m.mean_dl);
    println!("SYN-SKIN dnb 30/50/80: reduction {reduction:?}, TRS {trs:?}, mean ΔL {mean_dl:?}");
    assert!(0.0 < reduction[0] && reduction[0] < reduction[1] && reduction[1] < reduction[2]);
    assert!(mean_dl.iter().all(|dl| dl.abs() <= 0.005));
    // CHG-0082: the synthetic recombination bounds stay within five points of verification.md.
    for (value, bounds) in reduction
        .into_iter()
        .zip([0.02..=0.10, 0.05..=0.14, 0.10..=0.19])
    {
        assert!(bounds.contains(&value), "{value} outside {bounds:?}");
    }
    for (value, lower) in trs.into_iter().zip([0.90, 0.89, 0.87]) {
        assert!(value >= lower, "TRS {value} < {lower}");
    }
}

// TC-UNIT-SKIN-003
#[test]
fn mode_c_trs_is_monotone_and_combined_defaults_keep_their_margin() {
    let scene = Scene::new();
    let steps = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
    let scores = steps.map(|amount| {
        steps.map(|texture| {
            scene
                .measure(&SkinSmoothParams {
                    mode: SkinMode::NeutralGray,
                    amount,
                    texture,
                    dnb: 50,
                    ..SkinSmoothParams::default()
                })
                .trs
        })
    });
    let minimum = |column: usize| {
        scores
            .iter()
            .map(|row| row[column])
            .fold(f32::INFINITY, f32::min)
    };
    let defaults = [2, 3].map(|level| scene.measure(&level_defaults(level, None).unwrap()));
    let default_trs = defaults.each_ref().map(|m| m.trs);
    let default_mean = defaults.each_ref().map(|m| m.mean_dl);
    let (full, seventy) = (minimum(10), minimum(7));
    println!(
        "SYN-SKIN mode C TRS texture 100/70: {full} / {seventy}; defaults A+C/B+C TRS {default_trs:?}, mean ΔL {default_mean:?}"
    );
    for (i, row) in scores.iter().enumerate() {
        for (j, &score) in row.iter().enumerate() {
            if let Some(&next) = row.get(j + 1) {
                assert!(
                    score <= next + 1e-6,
                    "TRS fell with texture at ({i}, {j}): {score} > {next}"
                );
            }
            if let Some(next) = scores.get(i + 1) {
                assert!(
                    score >= next[j] - 1e-6,
                    "TRS rose with amount at ({i}, {j}): {score} < {}",
                    next[j]
                );
            }
        }
    }
    assert!(default_trs[0] >= TRS_MIN[2] + 0.10 && default_trs[1] >= TRS_MIN[3] + 0.10);
    assert!(default_mean.iter().all(|dl| dl.abs() <= 0.005));
    // CHG-0082: the synthetic TRS floors stay within five points of verification.md.
    assert!(full >= 0.92 && seventy >= 0.67);
    assert!(default_trs[0] >= 0.80 && default_trs[1] >= 0.69);
}
