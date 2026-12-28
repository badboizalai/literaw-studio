//! Preset caps in MT-1 Lab D50 (AC-R03-06).
#![allow(clippy::cast_possible_truncation, clippy::expect_used)]

use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_retouch::tone::{ToneCaps, ToneMapper, TonePreset, ToneSample, effective_amount};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, GROUPS_L_STAR, syn_tone};

const PRESETS: [TonePreset; 5] = [
    TonePreset::Keep,
    TonePreset::CoolWhite,
    TonePreset::WarmWhite,
    TonePreset::Cream,
    TonePreset::Honey,
];

fn face_samples(group: usize) -> (Vec<ToneSample>, f32) {
    let ok = OklabWork::new().expect("oklab");
    let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
    let mut lightness = Vec::new();
    let samples: Vec<_> = t
        .lab
        .iter()
        .zip(&t.face)
        .filter(|&(_, &alpha)| alpha >= 1.0)
        .map(|(&p, &alpha)| {
            lightness.push(p[0]);
            ToneSample {
                pixel: ok.to_work(p.map(f64::from)).map(|c| c as f32),
                weight: 1.0,
                alpha,
            }
        })
        .collect();
    lightness.sort_unstable_by(f32::total_cmp);
    let q90_l = lightness[(lightness.len() * 9).div_ceil(10) - 1];
    (samples, q90_l)
}

fn check_caps(
    mt: &Mt0,
    mapper: &ToneMapper,
    caps: ToneCaps,
    face: &[ToneSample],
    requested: f32,
) -> [f64; 8] {
    let amount = mapper.effective_amount(face, requested);
    assert!(
        (0.0..=requested).contains(&amount),
        "{amount} > {requested}"
    );
    let (mut dl, mut c_before, mut c_after, mut alpha_sum) = (0.0, 0.0, 0.0, 0.0);
    let (mut max_dh, mut min_ratio, mut max_ratio) = (0.0_f64, f64::INFINITY, f64::NEG_INFINITY);
    let (mut mean_ab_before, mut mean_ab_after) = ([0.0; 2], [0.0; 2]);
    for sample in face {
        let after = mapper.apply(sample.pixel, sample.weight, amount);
        if amount == 0.0 || sample.weight == 0.0 {
            assert_eq!(after.map(f32::to_bits), sample.pixel.map(f32::to_bits));
        }
        let (b, a) = (mt.mt1(sample.pixel), mt.mt1(after));
        let (cb, ca) = (b[1].hypot(b[2]), a[1].hypot(a[2]));
        if cb == 0.0 {
            assert!(
                ca.abs() <= f64::EPSILON,
                "achromatic pixel gained chroma {ca}"
            );
        } else {
            let dh = (a[2].atan2(a[1]) - b[2].atan2(b[1])).to_degrees();
            let dh = ((dh + 540.0).rem_euclid(360.0) - 180.0).abs();
            assert!(dh <= f64::from(caps.max_dh_ab) + 1e-8, "Δh {dh}");
            let ratio = ca / cb;
            assert!(
                ratio >= f64::from(caps.c_ratio.0) - 1e-8
                    && ratio <= f64::from(caps.c_ratio.1) + 1e-8,
                "C ratio {ratio}"
            );
            max_dh = max_dh.max(dh);
            min_ratio = min_ratio.min(ratio);
            max_ratio = max_ratio.max(ratio);
        }
        let alpha = f64::from(sample.alpha);
        dl += alpha * (a[0] - b[0]);
        c_before += alpha * cb;
        c_after += alpha * ca;
        alpha_sum += alpha;
        for axis in 0..2 {
            mean_ab_before[axis] += alpha * b[axis + 1];
            mean_ab_after[axis] += alpha * a[axis + 1];
        }
    }
    let mean_dl = dl / alpha_sum;
    let mean_c_before = c_before / alpha_sum;
    let mean_c_after = c_after / alpha_sum;
    assert!(
        mean_dl <= f64::from(caps.max_mean_dl_star) + 1e-8,
        "ΔL* {mean_dl}"
    );
    let floor = mean_c_before.min(f64::from(caps.c_mean_floor_ab));
    assert!(
        mean_c_after >= floor - 1e-8,
        "mean C* {mean_c_after} < {floor}"
    );
    let hue = |ab: [f64; 2]| ab[1].atan2(ab[0]).to_degrees().rem_euclid(360.0);
    [
        f64::from(amount),
        max_dh,
        min_ratio,
        max_ratio,
        mean_dl,
        mean_c_after,
        hue(mean_ab_before),
        hue(mean_ab_after),
    ]
}

// TC-UNIT-SKIN-075
#[test]
fn effective_amount_respects_the_mean_lightness_cap() {
    let caps = ToneCaps::new(4.0);
    assert!((effective_amount(1.0, 8.0, &caps) - 0.5).abs() <= 1e-6);
    assert!((effective_amount(0.4, 8.0, &caps) - 0.4).abs() <= 1e-6);
    assert!((effective_amount(1.0, -2.0, &caps) - 1.0).abs() <= 1e-6);
    assert!(effective_amount(0.0, 8.0, &caps).abs() <= 0.0);
}

// TC-UNIT-SKIN-075
#[test]
fn every_preset_stays_within_the_caps() {
    let mt = Mt0::new().expect("mt1");
    for (group, label) in GROUPS_L_STAR.into_iter().enumerate() {
        let (face, q90_l) = face_samples(group);
        for preset in PRESETS {
            for (amount, max_delta_l) in [(0.4, 8.0), (1.0, 8.0), (1.0, 4.0)] {
                let caps = ToneCaps::new(max_delta_l);
                let mapper = ToneMapper::new(preset, q90_l, caps).expect("tone mapper");
                let stats = check_caps(&mt, &mapper, caps, &face, amount);
                eprintln!(
                    "L* {label:.0}, {preset:?}, A {amount}, context {max_delta_l}, n={}: {stats:.5?}",
                    face.len()
                );
            }
        }
    }
}

// TC-UNIT-SKIN-075
#[test]
fn generated_rois_respect_caps_at_every_slider_step() {
    let (ok, mt) = (OklabWork::new().expect("oklab"), Mt0::new().expect("mt1"));
    let face: Vec<_> = (0..64_u8)
        .map(|i| ToneSample {
            pixel: ok
                .work_from_lch([
                    0.30 + 0.95 * f64::from(i) / 63.0,
                    0.002 + 0.15 * f64::from(i.wrapping_mul(23) % 64) / 63.0,
                    (20.0 + f64::from(i.wrapping_mul(37) % 64)).to_radians(),
                ])
                .map(|c| c as f32),
            weight: f32::from(i.wrapping_mul(41) % 64) / 63.0,
            alpha: f32::from(i.wrapping_mul(19) % 64) / 63.0,
        })
        .chain([ToneSample {
            pixel: [0.0; 3],
            weight: 1.0,
            alpha: 0.5,
        }])
        .collect();
    for preset in PRESETS {
        for context in [4.0, 8.0] {
            let caps = ToneCaps::new(context);
            let mapper = ToneMapper::new(preset, 0.8, caps).expect("tone mapper");
            for slider in 0..=100_u8 {
                check_caps(&mt, &mapper, caps, &face, f32::from(slider) / 100.0);
            }
        }
    }
}

// TC-UNIT-SKIN-075
#[test]
fn measured_lightness_limits_amount_without_disabling_the_preset() {
    let ok = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt1");
    let pixel = ok.work_from_lch([0.72, 0.09, 1.0]).map(|c| c as f32);
    let face = [ToneSample {
        pixel,
        weight: 1.0,
        alpha: 1.0,
    }];
    let caps = ToneCaps::new(0.5);
    let mapper = ToneMapper::new(TonePreset::WarmWhite, 0.75, caps).expect("tone mapper");
    let stats = check_caps(&mt, &mapper, caps, &face, 1.0);
    assert!(
        (0.0..1.0).contains(&stats[0]) && stats[0] > 0.0,
        "{stats:?}"
    );
    assert!(stats[4] > 0.0, "{stats:?}");
}

// TC-UNIT-SKIN-075
#[test]
fn diffuse_white_survives_working_space_round_trip_without_a_lift() {
    let ok = OklabWork::new().expect("oklab");
    let caps = ToneCaps::new(8.0);
    for preset in PRESETS {
        let mapper = ToneMapper::new(preset, 0.75, caps).expect("tone mapper");
        for sample in 0..=64 {
            let lch = [1.000_01 + f64::from(sample) / 500.0, 0.08, 1.0];
            let before = ok.work_from_lch(lch).map(|c| c as f32);
            let after = mapper.apply(before, 1.0, 1.0);
            let before_l = ok.from_work(before.map(f64::from))[0];
            let after_l = ok.from_work(after.map(f64::from))[0];
            assert!(after_l <= before_l, "{preset:?}: {before_l} -> {after_l}");
        }
    }
}

// TC-UNIT-SKIN-075
#[test]
fn the_mean_chroma_floor_preserves_low_chroma_faces() {
    let ok = OklabWork::new().expect("oklab");
    let mt = Mt0::new().expect("mt1");
    let caps = ToneCaps::new(8.0);
    let mapper = ToneMapper::new(TonePreset::WarmWhite, 0.75, caps).expect("tone mapper");
    let pixel = ok.work_from_lch([0.6, 0.025, 1.0]).map(|c| c as f32);
    let chroma = |rgb| {
        let [_, a, b] = mt.mt1(rgb);
        a.hypot(b)
    };
    assert!(chroma(pixel) < 12.0);
    assert!(chroma(mapper.apply(pixel, 1.0, 1.0)) < chroma(pixel));
    let face = [ToneSample {
        pixel,
        weight: 1.0,
        alpha: 1.0,
    }];
    let stats = check_caps(&mt, &mapper, caps, &face, 1.0);
    assert!(stats[0] < 1.0, "{stats:?}");
}
