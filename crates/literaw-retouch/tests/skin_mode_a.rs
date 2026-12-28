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
    bands::{SkinBands, decompose},
    metrics::{FaceCrop, measure_skin},
    smooth::{apply_highpass, highpass_band_deltas},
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

fn pixel_bits(pixels: &[[f32; 3]]) -> Vec<[u32; 3]> {
    pixels.iter().map(|pixel| pixel.map(f32::to_bits)).collect()
}

fn identity_pixels() -> [[f32; 3]; 256] {
    let mut bits: u32 = 2026;
    let mut pixels = std::array::from_fn(|_| {
        std::array::from_fn(|_| {
            bits = bits.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f32::from_bits(bits)
        })
    });
    pixels[0] = [-0.0, f32::from_bits(0x7fc0_0026), 4.0];
    pixels
}

// TC-UNIT-RET-001
#[test]
fn zero_mask_preserves_every_bit_and_nonzero_mask_changes_only_lightness() {
    let oklab = OklabWork::new().unwrap();
    let mut pixels = identity_pixels();
    let before = pixel_bits(&pixels);
    apply_highpass(
        &oklab,
        &mut pixels,
        &[0.0; 256],
        [&[0.03; 256], &[0.01; 256]],
        0.01,
        100,
        0,
    );
    assert_eq!(pixel_bits(&pixels), before);

    let mut pixels = [[0.7, 0.2, 0.1]; 2];
    let [l, a, b] = oklab.from_work(pixels[1].map(f64::from));
    let untouched = pixels[0].map(f32::to_bits);
    apply_highpass(
        &oklab,
        &mut pixels,
        &[0.0, 0.25],
        [&[0.0; 2], &[0.01; 2]],
        0.01,
        100,
        100,
    );
    assert_eq!(pixels[0].map(f32::to_bits), untouched);
    let [out_l, out_a, out_b] = oklab.from_work(pixels[1].map(f64::from));
    assert_near(out_l as f32, l as f32 - 0.25 * 0.85 * 0.01, 1e-6);
    assert_near(out_a as f32, a as f32, 1e-6);
    assert_near(out_b as f32, b as f32, 1e-6);
}

// TC-UNIT-RET-002
#[test]
fn zero_amount_or_zero_delta_is_identity() {
    let oklab = OklabWork::new().unwrap();
    let mut pixels = identity_pixels();
    let before = pixel_bits(&pixels);
    let p = [0.03; 256];
    let t = [0.01; 256];
    apply_highpass(&oklab, &mut pixels, &[1.0; 256], [&p, &t], 0.01, 0, 0);
    assert_eq!(pixel_bits(&pixels), before);
    apply_highpass(
        &oklab,
        &mut pixels,
        &[1.0; 256],
        [&p, &[0.0; 256]],
        0.01,
        100,
        100,
    );
    assert_eq!(pixel_bits(&pixels), before);
}

// TC-UNIT-RET-002
#[test]
fn texture_at_100_has_exactly_zero_pore_delta_before_recombination() {
    for amount in 0..=100 {
        for p in [-0.03, 0.03] {
            let [delta_p, ..] = highpass_band_deltas(p, 0.01, 0.01, amount, 100);
            assert_near(delta_p, 0.0, 0.0);
        }
    }
    let [delta_p, ..] = highpass_band_deltas(0.03, 0.01, 0.01, 50, 70);
    assert_near(delta_p, -0.15 * 0.03, 1e-6);
}

// TC-UNIT-SKIN-004
#[test]
fn fine_blotch_delta_has_its_own_gate_before_recombination() {
    let sigma = 0.01;
    for sign in [-1.0, 1.0] {
        for (sigmas, gate) in [(2.0, 1.0), (3.0, 1.0), (4.5, 0.5), (6.0, 0.0), (8.0, 0.0)] {
            let t = sign * sigmas * sigma;
            let [_, delta_t, delta_m, delta_c] = highpass_band_deltas(0.03, t, sigma, 100, 70);
            assert_near(delta_t, -0.85 * gate * t, 1e-6);
            assert_near(delta_m, 0.0, 1e-6);
            assert_near(delta_c, 0.0, 1e-6);
        }
    }
    let [_, delta_t, ..] = highpass_band_deltas(0.0, 2e-6, 0.0, 50, 100);
    assert_near(delta_t, -0.85e-6, 1e-9);
}

struct Scene {
    oklab: OklabWork,
    before: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    support: Vec<f32>,
    bands: SkinBands,
    sigma: f32,
}

impl Scene {
    fn new() -> Self {
        let (luminance, alpha) = syn_skin::sample(SIZE, SIZE, FACE, 2026);
        Self::from_luminance(luminance, alpha)
    }

    fn from_luminance(luminance: Vec<f32>, alpha: Vec<f32>) -> Self {
        let support: Vec<_> = alpha.iter().map(|&a| smoothstep(0.3, 0.7, a)).collect();
        let bands = decompose(&luminance, &support, SIZE, SIZE, FACE, 1.0);
        let sigma = robust_sigma(&bands.t, &support);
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
            sigma,
        }
    }

    fn render(&self, amount: u8, texture: u8) -> Vec<[f32; 3]> {
        let mut pixels = self.before.clone();
        apply_highpass(
            &self.oklab,
            &mut pixels,
            &self.alpha,
            [&self.bands.p, &self.bands.t],
            self.sigma,
            amount,
            texture,
        );
        pixels
    }

    fn rendered_bands(&self, amount: u8, texture: u8) -> SkinBands {
        let luminance: Vec<_> = self
            .render(amount, texture)
            .into_iter()
            .map(|rgb| self.oklab.from_work(rgb.map(f64::from))[0] as f32)
            .collect();
        decompose(&luminance, &self.support, SIZE, SIZE, FACE, 1.0)
    }
}

// TC-UNIT-SKIN-003
#[test]
fn rendered_texture_retention_is_monotone_and_meets_approved_thresholds() {
    let scene = Scene::new();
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
    let steps = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
    let scores = steps.map(|amount| {
        steps.map(|texture| {
            let after = scene.render(amount, texture);
            let metrics = measure_skin(
                "syn",
                &FaceCrop {
                    width: SIZE,
                    height: SIZE,
                    before: &scene.before,
                    after: &after,
                    face_skin: &scene.alpha,
                    landmarks: &landmarks,
                    face_width: FACE,
                },
            )
            .unwrap();
            assert!(metrics.trs_reliable, "amount={amount}, texture={texture}");
            metrics.trs
        })
    });
    for (i, row) in scores.iter().enumerate() {
        assert!(
            row[10] >= 0.88,
            "texture 100, amount {}: {}",
            steps[i],
            row[10]
        );
        assert!(
            row[7] >= 0.62,
            "texture 70, amount {}: {}",
            steps[i],
            row[7]
        );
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
    println!(
        "Minimum TRS at texture 100 / 70: {:.6} / {:.6}",
        scores
            .iter()
            .map(|row| row[10])
            .fold(f32::INFINITY, f32::min),
        scores
            .iter()
            .map(|row| row[7])
            .fold(f32::INFINITY, f32::min),
    );
}

// TC-UNIT-SKIN-004
#[test]
fn rendered_band_energies_meet_approved_thresholds() {
    let scene = Scene::new();
    let after = scene.rendered_bands(100, 100);
    let energy = |plane: &[f32]| {
        plane
            .iter()
            .zip(&scene.alpha)
            .map(|(&x, &alpha)| f64::from(alpha) * f64::from(x).powi(2))
            .sum::<f64>()
    };
    let t_reduction = 1.0 - energy(&after.t) / energy(&scene.bands.t);
    let m_change = (energy(&after.m) / energy(&scene.bands.m) - 1.0).abs();
    let c_change = (energy(&after.c) / energy(&scene.bands.c) - 1.0).abs();
    println!(
        "Recombined T reduction / M change / C change: {t_reduction:.6} / {m_change:.6} / {c_change:.6}"
    );
    assert!(t_reduction >= 0.55);
    assert!(m_change <= 0.15);
    assert!(c_change <= 0.02);
}

// TC-UNIT-SKIN-004
#[test]
fn eight_sigma_spot_keeps_its_amplitude_after_recombination() {
    let (luminance, alpha) = syn_skin::sample(SIZE, SIZE, FACE, 2026);
    let clean = Scene::from_luminance(luminance.clone(), alpha.clone());
    // Away from the blemishes already in the fixture.
    let (cx, cy) = (SIZE / 2 + 20, SIZE / 2 - 60);
    let centre = (cy * SIZE + cx) as usize;
    let radius = 0.01 * FACE;
    let spot: Vec<_> = (0..SIZE * SIZE)
        .map(|i| {
            let dx = (i % SIZE) as f32 - cx as f32;
            let dy = (i / SIZE) as f32 - cy as f32;
            (-0.5 * (dx * dx + dy * dy) / (radius * radius)).exp()
        })
        .collect();
    let unit_t = decompose(&spot, &clean.support, SIZE, SIZE, FACE, 1.0).t[centre];
    for sign in [-1.0, 1.0] {
        let gain = (sign * 8.0 * clean.sigma - clean.bands.t[centre]) / unit_t;
        let spotted = luminance.iter().zip(&spot).map(|(l, s)| l + gain * s);
        let scene = Scene::from_luminance(spotted.collect(), alpha.clone());
        let before = scene.bands.t[centre];
        assert_near(before / scene.sigma, sign * 8.0, 0.1);
        let retention = scene.rendered_bands(100, 100).t[centre] / before;
        println!("Recombined 8σ spot T retention ({sign:+}): {retention:.6}");
        assert!(retention >= 0.60, "{retention}");
    }
}
