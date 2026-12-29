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
    SkinSmoothParams, TRS_MIN,
    bands::{SkinBands, decompose},
    level_defaults,
    metrics::{FaceCrop, measure_skin},
    smooth::{apply_delta, freqsep_band_deltas, highpass_band_deltas},
    stats::robust_sigma,
};

const SIZE: u32 = 480;
const FACE: f32 = 384.0;

fn params(amount: u8, texture: u8, fs_low: u8, fs_high: u8) -> SkinSmoothParams {
    SkinSmoothParams {
        amount,
        texture,
        fs_low,
        fs_high,
        ..level_defaults(3, None).unwrap()
    }
}

fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not {expected} ± {tolerance}"
    );
}

// TC-UNIT-SKIN-005
#[test]
fn band_deltas_match_the_weights_before_recombination() {
    let (p, t, m) = (0.03, -0.01, 0.02);
    for (low, high) in [(100, 0), (0, 100), (80, 60), (0, 0)] {
        for amount in [0, 50, 100] {
            for texture in [55, 100] {
                let s = f32::from(amount) / 100.0;
                let [dp, dt, dm, dc] = freqsep_band_deltas(
                    [p, t, m],
                    [0.01, 0.02],
                    &params(amount, texture, low, high),
                );
                assert_near(dp, -s * (1.0 - f32::from(texture) / 100.0) * p, 1e-6);
                assert_near(dt, -s * f32::from(high) / 100.0 * 0.85 * t, 1e-6);
                assert_near(dm, -s * f32::from(low) / 100.0 * 0.75 * m, 1e-6);
                assert_near(dc, 0.0, 0.0);
                if texture == 100 {
                    assert_near(dp, 0.0, 0.0);
                }
            }
        }
    }
}

// TC-UNIT-SKIN-005
#[test]
fn medium_and_fine_bands_have_separate_outlier_gates() {
    let (sigma_t, sigma_m) = (0.01, 0.02);
    let params = params(100, 100, 100, 100);
    for sign in [-1.0, 1.0] {
        for (sigmas, gate) in [(2.5, 1.0), (3.75, 0.5), (5.0, 0.0), (8.0, 0.0)] {
            let m = sign * sigmas * sigma_m;
            let [_, dt, dm, _] = freqsep_band_deltas([0.0, 0.01, m], [sigma_t, sigma_m], &params);
            assert_near(dm, -0.75 * gate * m, 1e-6);
            assert_near(dt, -0.85 * 0.01, 1e-6);
        }
        for (sigmas, gate) in [(3.0, 1.0), (4.5, 0.5), (6.0, 0.0)] {
            let t = sign * sigmas * sigma_t;
            let [_, dt, dm, _] = freqsep_band_deltas([0.0, t, 0.02], [sigma_t, sigma_m], &params);
            assert_near(dt, -0.85 * gate * t, 1e-6);
            assert_near(dm, -0.75 * 0.02, 1e-6);
        }
    }
}

// TC-UNIT-SKIN-005
#[test]
fn dodge_and_burn_adds_to_either_mode_with_one_pore_term() {
    let oklab = OklabWork::new().unwrap();
    let input = [0.7_f32, 0.2, 0.1];
    let [in_l, in_a, in_b] = oklab.from_work(input.map(f64::from));
    let ([p, t, m], [sigma_t, sigma_m]) = ([0.03, 0.01, 0.02], [0.01, 0.02]);
    let params = params(50, 60, 80, 60);
    let pore = -0.5 * 0.4 * p;
    let dodge = 0.015;
    for (deltas, blotches) in [
        (highpass_band_deltas(p, t, sigma_t, 50, 60), 0.85 * t),
        (
            freqsep_band_deltas([p, t, m], [sigma_t, sigma_m], &params),
            0.8 * 0.75 * m + 0.6 * 0.85 * t,
        ),
    ] {
        let mut pixels = [input];
        apply_delta(&oklab, &mut pixels, &[0.5], |_| {
            deltas.iter().sum::<f32>() + dodge
        });
        let [out_l, out_a, out_b] = oklab.from_work(pixels[0].map(f64::from));
        let expected = 0.5 * (pore - 0.5 * blotches + dodge);
        assert_near((out_l - in_l) as f32, expected, 1e-6);
        assert_near(out_a as f32, in_a as f32, 1e-6);
        assert_near(out_b as f32, in_b as f32, 1e-6);
    }
}

fn pixel_bits(pixels: &[[f32; 3]]) -> Vec<[u32; 3]> {
    pixels.iter().map(|pixel| pixel.map(f32::to_bits)).collect()
}

// TC-UNIT-SKIN-005
#[test]
fn zero_amount_or_zero_mask_preserves_every_bit() {
    let oklab = OklabWork::new().unwrap();
    let before = [
        [0.7, 0.2, 0.1],
        [-0.0, f32::from_bits(0x7fc0_0026), 4.0],
        [f32::INFINITY, -2.0, 0.0],
    ];
    let bands = [[0.03, 0.01, 0.02], [f32::NAN; 3], [f32::INFINITY; 3]];
    for (amount, alpha) in [(0, 1.0), (100, 0.0)] {
        let params = params(amount, 0, 100, 100);
        let mut pixels = before;
        apply_delta(&oklab, &mut pixels, &[alpha; 3], |i| {
            freqsep_band_deltas(bands[i], [0.01, 0.02], &params)
                .iter()
                .sum()
        });
        assert_eq!(pixel_bits(&pixels), pixel_bits(&before));
    }
}

struct Scene {
    oklab: OklabWork,
    before: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    support: Vec<f32>,
    bands: SkinBands,
    sigmas: [f32; 2],
}

impl Scene {
    fn new() -> Self {
        let (luminance, alpha) = syn_skin::sample(SIZE, SIZE, FACE, 2026);
        let support: Vec<_> = alpha.iter().map(|&a| smoothstep(0.3, 0.7, a)).collect();
        let bands = decompose(&luminance, &support, SIZE, SIZE, FACE, 1.0);
        let sigmas = [&bands.t, &bands.m].map(|band| robust_sigma(band, &support));
        let oklab = OklabWork::new().unwrap();
        let before = luminance
            .into_iter()
            .map(|l| oklab.to_work([f64::from(l), 0.04, 0.05]).map(|x| x as f32))
            .collect();
        Self {
            oklab,
            before,
            alpha,
            support,
            bands,
            sigmas,
        }
    }

    fn render(&self, params: &SkinSmoothParams) -> Vec<[f32; 3]> {
        let mut pixels = self.before.clone();
        apply_delta(&self.oklab, &mut pixels, &self.alpha, |i| {
            let bands = [self.bands.p[i], self.bands.t[i], self.bands.m[i]];
            freqsep_band_deltas(bands, self.sigmas, params).iter().sum()
        });
        pixels
    }

    fn split(&self, pixels: &[[f32; 3]], radius: f32) -> SkinBands {
        let luminance: Vec<_> = pixels
            .iter()
            .map(|rgb| self.oklab.from_work(rgb.map(f64::from))[0] as f32)
            .collect();
        decompose(&luminance, &self.support, SIZE, SIZE, FACE, radius)
    }

    fn energy(&self, plane: &[f32]) -> f64 {
        plane
            .iter()
            .zip(&self.alpha)
            .map(|(&x, &alpha)| f64::from(alpha) * f64::from(x).powi(2))
            .sum()
    }

    fn trs(&self, params: &SkinSmoothParams) -> f32 {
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
        let crop = FaceCrop {
            width: SIZE,
            height: SIZE,
            before: &self.before,
            after: &self.render(params),
            face_skin: &self.alpha,
            landmarks: &landmarks,
            face_width: FACE,
        };
        let metrics = measure_skin("syn", &crop).unwrap();
        assert!(metrics.trs_reliable);
        metrics.trs
    }
}

// TC-UNIT-SKIN-005
#[test]
fn rendered_low_band_energies_stay_near_the_recorded_values() {
    let scene = Scene::new();
    let after = scene.split(&scene.render(&params(100, 100, 100, 0)), 1.0);
    let ratio = |after: &[f32], before: &[f32]| scene.energy(after) / scene.energy(before);
    let m_reduction = 1.0 - ratio(&after.m, &scene.bands.m);
    let t_change = ratio(&after.t, &scene.bands.t) - 1.0;
    let c_change = (ratio(&after.c, &scene.bands.c) - 1.0).abs();
    println!("Recombined M cut / T change / C change: {m_reduction} / {t_change} / {c_change}");
    // CHG-0082: bounds within 5 points of the values in verification.md.
    assert!(m_reduction >= 0.62);
    assert!((-0.43..=0.0).contains(&t_change));
    assert!(c_change <= 0.01);
}

// TC-UNIT-SKIN-005
#[test]
fn rendered_texture_retention_is_monotone_and_level_three_keeps_its_margin() {
    let scene = Scene::new();
    let steps = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
    let scores =
        steps.map(|amount| steps.map(|texture| scene.trs(&params(amount, texture, 100, 100))));
    for (i, row) in scores.iter().enumerate() {
        for (j, &score) in row.iter().enumerate() {
            if let Some(&next) = row.get(j + 1) {
                assert!(score <= next + 1e-6, "TRS fell with texture at ({i}, {j})");
            }
            if let Some(next) = scores.get(i + 1) {
                assert!(
                    score >= next[j] - 1e-6,
                    "TRS rose with amount at ({i}, {j})"
                );
            }
        }
    }
    // Dodge and burn (T-R01-06) is not part of this render.
    let level_three = scene.trs(&level_defaults(3, None).unwrap());
    let minimum = |column: usize| {
        scores
            .iter()
            .map(|row| row[column])
            .fold(f32::INFINITY, f32::min)
    };
    let (full, seventy) = (minimum(10), minimum(7));
    println!("TRS level 3 / texture 100 / texture 70: {level_three} / {full} / {seventy}");
    assert!(level_three >= TRS_MIN[3] + 0.10);
    // CHG-0082: bounds within 5 points of the values in verification.md.
    assert!(level_three >= 0.72 && full >= 0.84 && seventy >= 0.58);
}

// TC-UNIT-SKIN-005
#[test]
fn split_radius_moves_energy_between_fine_and_medium_bands() {
    let scene = Scene::new();
    let [narrow, unit, wide] = [0.5, 1.0, 2.0].map(|radius| {
        let bands = scene.split(&scene.before, radius);
        [&bands.t, &bands.m, &bands.p, &bands.c].map(|band| scene.energy(band).to_bits())
    });
    let energy = |bits: u64| f64::from_bits(bits);
    println!(
        "T/M energy at 0.5, 1, 2: {:?}",
        [narrow, unit, wide].map(|bits| [energy(bits[0]), energy(bits[1])])
    );
    assert!(energy(narrow[0]) < energy(unit[0]) && energy(unit[0]) < energy(wide[0]));
    assert!(energy(narrow[1]) > energy(unit[1]) && energy(unit[1]) > energy(wide[1]));
    // P and C do not depend on the split.
    assert_eq!(narrow[2..], unit[2..]);
    assert_eq!(wide[2..], unit[2..]);
}
