//! SPEC-R04 CPU reference preparation.

use literaw_ai::face::FaceId;
use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_retouch::features::{
    FeatureMasks,
    stats::{FeatureStatsKey, prepare},
    vessel::{frangi_vesselness, vesselness_from_bits},
};

#[path = "../../literaw-testkit/tests/fixtures/syn_features/scene.rs"]
mod syn_features;

const KEY: FeatureStatsKey = FeatureStatsKey {
    mask: [1; 32],
    face_id: FaceId(1),
    input: [2; 32],
    impl_version: 1,
};

const NO_MASKS: FeatureMasks<'_> = FeatureMasks {
    sclera: &[],
    iris: &[],
    eye: &[],
    teeth: &[],
    mouth_inner: &[],
    lips: &[],
};

// TC-UNIT-FEAT-004
#[test]
#[allow(clippy::cast_possible_truncation)]
fn neutral_lightness_and_chromatic_lab_d50() {
    let oklab = OklabWork::new().unwrap();
    let measure = Mt0::new().unwrap();
    let lab = |value| measure.lab(oklab.to_work(value).map(|c| c as f32), 1.0);
    for expected in [8.01_f64, 15.0, 60.0, 75.0, 88.0, 92.0, 98.0] {
        let l = (expected + 16.0) / 116.0;
        assert!(l.powi(3) > 216.0 / 24389.0);
        let [l_star, a_star, b_star] = lab([l, 0.0, 0.0]);
        assert!((l_star - expected).abs() < 1e-5);
        assert!(a_star.hypot(b_star) < 2e-5);
    }

    for (nominal, hue, expected_l, expected_c) in [
        (15.0, 335.0_f64, 14.375_607_96, 14.965_706_94),
        (60.0, 340.0, 59.394_359_59, 14.969_619_68),
    ] {
        let (sin, cos) = hue.to_radians().sin_cos();
        let [l, a, b] = lab([(nominal + 16.0) / 116.0, 0.044 * cos, 0.044 * sin]);
        assert!((l - expected_l).abs() < 1e-5);
        assert!((a.hypot(b) - expected_c).abs() < 1e-5);
    }
}

// TC-UNIT-FEAT-004
#[test]
fn prepare_is_deterministic_on_seeded_regions() {
    let scene = syn_features::Scene::new([960, 640], 400.0, 42, 0, true);
    let same = syn_features::Scene::new([960, 640], 400.0, 42, 0, true);
    assert_eq!(scene.oklab, same.oklab);
    assert_eq!(scene.sclera, same.sclera);
    let run = || {
        prepare(
            KEY,
            &scene.oklab,
            scene.size,
            scene.masks(),
            &scene.lips_outer,
            scene.iod,
        )
        .unwrap()
    };
    let first = run();
    let second = run();
    let parallel = std::thread::scope(|scope| {
        let left = scope.spawn(run);
        let right = scope.spawn(run);
        [left.join().unwrap(), right.join().unwrap()]
    });
    let eye = first.eye_roi.unwrap();
    assert_eq!(eye.size.into_iter().max(), Some(512));
    assert!(first.mouth_roi.unwrap().size.into_iter().all(|n| n <= 512));
    assert_eq!(
        first.stats.vesselness.len(),
        (eye.size[0] * eye.size[1]) as usize
    );
    assert_eq!(first.key, KEY);
    assert!(first.stats.sclera.unwrap().sigma_a > 0.0);
    assert!(first.stats.iris.is_some());
    assert!(first.stats.teeth.is_some());
    assert!(first.stats.lips.unwrap().sigma_d > 0.0);
    for result in [second, parallel[0].clone(), parallel[1].clone()] {
        assert_eq!(first.stats.sclera, result.stats.sclera);
        assert_eq!(first.stats.iris, result.stats.iris);
        assert_eq!(first.stats.teeth, result.stats.teeth);
        assert_eq!(first.stats.lips, result.stats.lips);
        assert_eq!(
            first.stats.iris_lambda_lut.map(f32::to_bits),
            result.stats.iris_lambda_lut.map(f32::to_bits)
        );
        assert_eq!(first.stats.vesselness, result.stats.vesselness);
    }
}

// TC-UNIT-FEAT-004
#[test]
fn absent_and_empty_regions_have_no_statistics() {
    let image = [[0.75, 0.01, 0.02]; 32];
    for masks in [
        NO_MASKS,
        FeatureMasks {
            eye: &[0.0; 32],
            ..NO_MASKS
        },
    ] {
        let result = prepare(KEY, &image, [8, 4], masks, &[], 5.0).unwrap();
        assert!(result.eye_roi.is_none());
        assert!(result.mouth_roi.is_none());
        assert!(result.stats.sclera.is_none());
        assert!(result.stats.iris.is_none());
        assert!(result.stats.teeth.is_none());
        assert!(result.stats.lips.is_none());
        assert!(result.stats.vesselness.is_empty());
        assert!(result.stats.iris_lambda_lut.iter().all(|&x| x == 0.0));
    }
    let result = prepare(KEY, &[], [0; 2], NO_MASKS, &[], 5.0).unwrap();
    assert!(result.eye_roi.is_none());
    assert!(prepare(KEY, &image, [7, 4], NO_MASKS, &[], 5.0).is_err());
}

// TC-UNIT-FEAT-004
#[test]
fn histogram_cutoffs_and_iris_candidates() {
    let eye = [1.0; 8];
    let sclera = [0.5, 1.0, 1.0, 0.49, 0.0, 0.0, 0.0, 0.0];
    let iris = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let image = [
        [0.936, -0.01, 0.0],
        [0.94, 0.01, 0.0],
        [0.945, 0.03, 0.0],
        [0.4, 0.3, 0.0],
        [0.875, 0.0, 0.0],
        [0.875, 0.0, 0.0],
        [0.879, 0.0, 0.0],
        [0.881, 0.0, 0.0],
    ];
    let masks = FeatureMasks {
        sclera: &sclera,
        iris: &iris,
        eye: &eye,
        ..NO_MASKS
    };
    let result = prepare(KEY, &image, [8, 1], masks, &[], 4.0).unwrap();
    let sclera = result.stats.sclera.unwrap();
    assert!((sclera.l_med - 0.94).abs() < 1e-5);
    assert!((sclera.a_med - 0.01).abs() < 1e-5);
    assert!((sclera.c_med - 0.01).abs() < 1e-5);
    assert!((sclera.sigma_a - 1.4826 * 0.02).abs() < 1e-5);
    assert!((sclera.p97_l - 0.945).abs() < 1e-5);
    let iris = result.stats.iris.unwrap();
    assert!((iris.l_med - 0.877).abs() < 1e-5);
    assert_eq!(iris.sigma_a.to_bits(), 0.0_f32.to_bits());
    let lut = result.stats.iris_lambda_lut;
    assert_eq!(lut[0].to_bits(), 1.0_f32.to_bits());
    assert!(lut.iter().all(|x| (0.0..=1.0).contains(x)));
    assert!(lut[100] > 0.0 && lut[100] < 1.0, "lambda={}", lut[100]);
}

// TC-UNIT-EYE-004
#[test]
#[allow(clippy::cast_precision_loss)]
fn frangi_selects_bright_ridges_and_leaves_background() {
    let w = 160;
    let h = 96;
    for transpose in [false, true] {
        let image: Vec<f32> = (0..w * h)
            .map(|i| {
                let cross = if transpose { i / w } else { i % w };
                let ridge = |x: f32| (-0.5 * ((cross as f32 - x) / 1.2).powi(2)).exp();
                0.012 + 0.04 * (ridge(24.0) - ridge(54.0))
            })
            .collect();
        let v = frangi_vesselness(&image, w, h, &[1.8, 3.75]);
        let pixel = |across| {
            if transpose {
                across * w + 72
            } else {
                72 * w + across
            }
        };
        assert!(v[pixel(24) as usize] > 0.5);
        assert!(v[pixel(40) as usize] < 0.2);
        assert!(v[pixel(54) as usize] < 0.2);
        assert!(v.iter().all(|x| (0.0..=1.0).contains(x)));
        let flat = frangi_vesselness(&vec![0.012; image.len()], w, h, &[1.8, 3.75]);
        assert!(flat.iter().all(|&x| x == 0.0));
    }
}

// TC-UNIT-EYE-004
#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn prepared_plane_tracks_seeded_eye_vessels() {
    let scene = syn_features::Scene::new([480, 320], 190.0, 42, 0, false);
    let result = prepare(
        KEY,
        &scene.oklab,
        scene.size,
        scene.masks(),
        &scene.lips_outer,
        scene.iod,
    )
    .unwrap();
    let roi = result.eye_roi.unwrap();
    assert!(!scene.background.is_empty());
    assert_eq!(roi.size, roi.source_size);
    let mut hits = 0;
    for &[x, y] in &scene.vessel {
        let index = (y - roi.origin[1]) * roi.size[0] + x - roi.origin[0];
        hits += usize::from(vesselness_from_bits(result.stats.vesselness[index as usize]) > 0.5);
    }
    assert!(
        hits * 4 > scene.vessel.len() * 3,
        "detected {hits}/{}",
        scene.vessel.len()
    );
}
