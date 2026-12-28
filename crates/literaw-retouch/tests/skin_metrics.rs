#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::unwrap_used
)]

#[path = "../../literaw-testkit/tests/fixtures/syn_skin/bands.rs"]
mod syn_skin;

use std::f64::consts::TAU;

use literaw_ai::face::{
    LANDMARK_COUNT,
    regions::{FACE_OVAL, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
};
use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_retouch::skin::{
    bands::decompose,
    gauss::fine_gaussian,
    metrics::{FaceCrop, SkinMetrics, measure_skin, measurement_level, trs},
};

/// SYN-SKIN shading and blotches with its fine content replaced by a known P band.
struct Scene {
    size: u32,
    face_width: f32,
    base: Vec<f32>,
    texture: Vec<f32>,
    skin: Vec<f32>,
    landmarks: [[f32; 2]; LANDMARK_COUNT],
}

impl Scene {
    fn new(face_width: f32) -> Self {
        let size = (1.25 * face_width) as u32;
        let (l, skin) = syn_skin::sample(size, size, face_width, 2026);
        let base = fine_gaussian(&l, &vec![1.0; l.len()], size, size, 0.016 * face_width);
        let position = |i: u32| (f64::from(i) + 0.5) / f64::from(face_width);
        // 100–130 cycles per face width: P only, and below Nyquist at 384 px.
        let texture = (0..size * size)
            .map(|i| {
                let (x, y) = (position(i % size), position(i / size));
                let wave = |fx: f64, fy: f64| (TAU * (fx * x + fy * y)).cos();
                (0.01 * (wave(100.0, 13.0) + wave(-31.0, 110.0) + wave(85.0, 97.0))) as f32
            })
            .collect();
        let at = |x: f32, y: f32| [x, y].map(|v| size as f32 / 2.0 + v * face_width);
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
            size,
            face_width,
            base,
            texture,
            skin,
            landmarks,
        }
    }

    fn luminance(&self, gain: f32) -> Vec<f32> {
        self.base
            .iter()
            .zip(&self.texture)
            .map(|(b, t)| b + gain * t)
            .collect()
    }

    /// Working RGB with a medium-scale chroma variation of the given gain.
    fn rgb(&self, luminance: &[f32], chroma_gain: f64) -> Vec<[f32; 3]> {
        let oklab = OklabWork::new().unwrap();
        (0..)
            .zip(luminance)
            .map(|(i, &l)| {
                let x = f64::from(i % self.size) / f64::from(self.face_width);
                let wave = 0.01 * chroma_gain * (TAU * 5.0 * x).sin();
                let rgb = oklab.to_work([f64::from(l), 0.04 + wave, 0.05 - wave]);
                rgb.map(|v| v as f32)
            })
            .collect()
    }

    fn measure(&self, before: &[[f32; 3]], after: &[[f32; 3]]) -> SkinMetrics {
        let crop = FaceCrop {
            width: self.size,
            height: self.size,
            before,
            after,
            face_skin: &self.skin,
            landmarks: &self.landmarks,
            face_width: self.face_width,
        };
        measure_skin("f1", &crop).unwrap()
    }
}

fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not {expected} ± {tolerance}"
    );
}

// TC-UNIT-SKIN-006
#[test]
fn trs_is_the_weighted_amplitude_ratio() {
    let (l, support) = syn_skin::sample(480, 480, 384.0, 2026);
    let p = decompose(&l, &support, 480, 480, 384.0, 1.0).p;
    let half: Vec<_> = p.iter().map(|v| 0.5 * v).collect();
    assert_near(trs(&p, &half, &support).unwrap(), 0.5, 1e-6);
    assert_near(trs(&p, &p, &support).unwrap(), 1.0, 0.0);
    // Nothing to compare: no weight, or no texture.
    assert!(trs(&p, &half, &vec![0.0; p.len()]).is_none());
    assert!(trs(&[1e-7; 4], &[1.0; 4], &[1.0; 4]).is_none());
}

// TC-UNIT-SKIN-006
#[test]
fn halved_texture_gives_half_trs_at_every_zoom() {
    let values = [384.0, 560.0, 1000.0].map(|face_width| {
        let scene = Scene::new(face_width);
        let before = scene.rgb(&scene.luminance(1.0), 1.0);
        let after = scene.rgb(&scene.luminance(0.5), 1.0);
        let metrics = scene.measure(&before, &after);
        assert!(metrics.trs_reliable);
        metrics.trs
    });
    eprintln!("TRS at W_f 384/560/1000 = {values:?}");
    for value in values {
        assert_near(value, 0.5, 0.01);
        assert_near(value, values[0], 0.01);
    }
}

// TC-UNIT-SKIN-006
#[test]
fn measurement_uses_the_smallest_sufficient_level() {
    for (native, level) in [
        (100.0, 0),
        (384.0, 0),
        (767.9, 0),
        (768.0, 1),
        (1535.0, 1),
        (2500.0, 2),
    ] {
        assert_eq!(measurement_level(native), level, "W_f {native}");
    }
}

// TC-UNIT-SKIN-006
#[test]
fn unreliable_samples_stay_finite() {
    // Below 384 px the ratio is measured at native scale but excluded from the gate.
    let small = Scene::new(380.0);
    let before = small.rgb(&small.luminance(1.0), 1.0);
    let after = small.rgb(&small.luminance(0.5), 1.0);
    let metrics = small.measure(&before, &after);
    assert!(!metrics.trs_reliable);
    assert_near(metrics.trs, 0.5, 0.01);

    let assert_neutral = |m: &SkinMetrics| {
        assert!(!m.trs_reliable);
        for value in [m.trs, m.entropy_ratio, m.chroma_var_ratio] {
            assert_near(value, 1.0, 0.0);
        }
        assert_near(m.uneven_reduction, 0.0, 0.0);
    };
    let mut scene = Scene::new(384.0);
    let flat = vec![[0.0; 3]; scene.skin.len()];
    assert_neutral(&scene.measure(&flat, &flat));
    // Cheek polygons outside the image, then no skin at all.
    let before = scene.rgb(&scene.luminance(1.0), 1.0);
    let after = scene.rgb(&scene.luminance(0.5), 1.0);
    scene.landmarks = [[-50.0; 2]; LANDMARK_COUNT];
    let no_cheek = scene.measure(&before, &after);
    assert!(!no_cheek.trs_reliable);
    assert_near(no_cheek.trs, 1.0, 0.0);
    scene.skin.fill(0.0);
    assert_neutral(&scene.measure(&before, &after));
}

// TC-UNIT-SKIN-006
#[test]
fn trs_only_reads_the_cheeks() {
    let scene = Scene::new(384.0);
    let before = scene.rgb(&scene.luminance(1.0), 1.0);
    let smoothed = scene.rgb(&scene.luminance(0.0), 1.0);
    let (size, half) = (scene.size as usize, scene.size as usize / 2);
    // Forehead smoothed, cheeks untouched: the edit ends over 3σ_P above the patches.
    let mut after = before.clone();
    let edited = (half - 80) * size;
    after[..edited].copy_from_slice(&smoothed[..edited]);
    // A bad pixel away from the skin must not reach any metric.
    after[0] = [f32::NAN; 3];
    let metrics = scene.measure(&before, &after);
    assert_near(metrics.trs, 1.0, 1e-6);
    assert!(metrics.entropy_ratio > 0.0 && metrics.entropy_ratio < 1.0);

    // A bad pixel on the skin is left out of the sample.
    after[half * size + half] = [f32::INFINITY; 3];
    let metrics = scene.measure(&before, &after);
    assert_near(metrics.trs, 1.0, 1e-3);
    assert!(metrics.mean_dl.is_finite() && metrics.mean_dlab.iter().all(|v| v.is_finite()));
}

// TC-UNIT-SKIN-006
#[test]
fn identity_is_exact_and_known_edits_are_measured() {
    let scene = Scene::new(400.0);
    let luminance = scene.luminance(1.0);
    let before = scene.rgb(&luminance, 1.0);
    let same = scene.measure(&before, &before);
    assert!(same.trs_reliable);
    assert_eq!(same.face_id, "f1");
    for value in [same.trs, same.entropy_ratio, same.chroma_var_ratio] {
        assert_near(value, 1.0, 0.0);
    }
    let [dl, dh, dc] = same.mean_dlab;
    for value in [same.uneven_reduction, same.mean_dl, dl, dh, dc] {
        assert_near(value, 0.0, 0.0);
    }

    // Half contrast around L = 0.6 halves every band; half chroma waves keep 1/4 variance.
    let halved: Vec<_> = luminance.iter().map(|l| 0.5 * l + 0.3).collect();
    let metrics = scene.measure(&before, &scene.rgb(&halved, 0.5));
    assert_near(metrics.trs, 0.5, 0.01);
    assert_near(metrics.uneven_reduction, 0.5, 0.01);
    assert_near(metrics.chroma_var_ratio, 0.25, 0.01);
    assert!(metrics.entropy_ratio < 0.95);

    let lifted: Vec<_> = luminance.iter().map(|l| l + 0.02).collect();
    let metrics = scene.measure(&before, &scene.rgb(&lifted, 1.0));
    assert_near(metrics.mean_dl, 0.02, 1e-4);
}

// TC-UNIT-SKIN-006
#[test]
fn mean_dlab_reports_lab_d50_lightness_hue_and_chroma() {
    let scene = Scene::new(384.0);
    let mt = Mt0::new().unwrap();
    let hue = |lab: [f64; 3]| lab[2].atan2(lab[1]).to_degrees();
    let n = scene.skin.len();
    // Flat colours, so the expected difference comes straight from MT-0.
    let (a, b) = ([0.5, 0.36, 0.27], [0.52, 0.35, 0.28]);
    let [la, lb] = [a, b].map(|c| mt.lab(c, 1.0));
    let expected = [
        lb[0] - la[0],
        hue(lb) - hue(la),
        lb[1].hypot(lb[2]) - la[1].hypot(la[2]),
    ];
    let metrics = scene.measure(&vec![a; n], &vec![b; n]);
    for (actual, expected) in metrics.mean_dlab.into_iter().zip(expected) {
        assert_near(actual, expected as f32, 1e-3);
    }

    // Hue differences wrap across ±180°.
    let (above, below) = ([0.3, 0.45, 0.39], [0.3, 0.45, 0.49]);
    let [ha, hb] = [above, below].map(|c| hue(mt.lab(c, 1.0)));
    assert!(ha > 90.0 && hb < -90.0, "hues {ha} and {hb}");
    let wrapped = scene.measure(&vec![above; n], &vec![below; n]).mean_dlab[1];
    assert_near(wrapped, (hb - ha + 360.0) as f32, 1e-3);
}

/// Run with `cargo test --release -p literaw-retouch --test skin_metrics -- --ignored --nocapture`.
#[test]
#[ignore = "timing measurement needs a release build and reference hardware"]
fn measurement_time_per_face() {
    for face_width in [384.0, 767.0] {
        let scene = Scene::new(face_width);
        let before = scene.rgb(&scene.luminance(1.0), 1.0);
        let after = scene.rgb(&scene.luminance(0.5), 1.0);
        let mut ms: Vec<_> = (0..30)
            .map(|_| {
                let start = std::time::Instant::now();
                std::hint::black_box(scene.measure(&before, &after));
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!(
            "W_f {face_width}: median {:.2} ms, p95 {:.2} ms (30 samples; budget 20 ms)",
            ms[15], ms[28]
        );
    }
}
