//! Preset caps in Lab D50 (AC-R03-06). Red until T-R03-03: replace the stand-ins below
//! with the real functions and drop `#[ignore]`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::unimplemented,
    unused_variables
)]

use literaw_color::{measure::Mt0, oklab::OklabWork};
use literaw_retouch::tone::{ToneCaps, TonePreset};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, syn_tone};

/// Stand-in for `effective_amount` (contracts/skin_tone_types.rs).
fn effective_amount(requested: f32, predicted_mean_dl_star_at_1: f32, caps: &ToneCaps) -> f32 {
    unimplemented!("T-R03-03: effective_amount")
}

/// Stand-in for preset + caps over face pixels (linear Rec.2020, `w = 1`).
fn apply_capped(
    face: &[[f32; 3]],
    preset: TonePreset,
    amount: f32,
    max_delta_l: f32,
) -> Vec<[f32; 3]> {
    unimplemented!("T-R03-03: preset with caps")
}

fn face_pixels(group: usize) -> Vec<[f32; 3]> {
    let ok = OklabWork::new().expect("oklab");
    let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
    t.lab
        .iter()
        .zip(&t.face)
        .filter(|&(_, &a)| a >= 1.0)
        .map(|(p, _)| ok.to_work(p.map(f64::from)).map(|c| c as f32))
        .collect()
}

// TC-UNIT-SKIN-075
#[test]
#[ignore = "T-R03-03: effective_amount chưa hiện thực"]
fn effective_amount_respects_the_mean_lightness_cap() {
    let caps = ToneCaps::new(4.0);
    assert!((effective_amount(1.0, 8.0, &caps) - 0.5).abs() <= 1e-6);
    assert!((effective_amount(0.4, 8.0, &caps) - 0.4).abs() <= 1e-6);
    assert!((effective_amount(1.0, -2.0, &caps) - 1.0).abs() <= 1e-6);
    assert!(effective_amount(0.0, 8.0, &caps).abs() <= 0.0);
}

// TC-UNIT-SKIN-075
#[test]
#[ignore = "T-R03-03: trần Lab D50 chưa hiện thực"]
fn every_preset_stays_within_the_caps() {
    let mt = Mt0::new().expect("mt0");
    let presets = [
        TonePreset::CoolWhite,
        TonePreset::WarmWhite,
        TonePreset::Cream,
        TonePreset::Honey,
    ];
    for group in 0..4 {
        let face = face_pixels(group);
        for preset in presets {
            for (amount, max_delta_l) in [(0.4, 8.0), (1.0, 8.0), (1.0, 4.0)] {
                let caps = ToneCaps::new(max_delta_l);
                let out = apply_capped(&face, preset, amount, max_delta_l);
                assert_eq!(out.len(), face.len());
                let (mut dl, mut c_before, mut c_after) = (0.0, 0.0, 0.0);
                for (&before, &after) in face.iter().zip(&out) {
                    let (b, a) = (mt.lab(before, 1.0), mt.lab(after, 1.0));
                    let (cb, ca) = (b[1].hypot(b[2]), a[1].hypot(a[2]));
                    let dh = (a[2].atan2(a[1]) - b[2].atan2(b[1])).to_degrees();
                    let dh = (dh + 540.0).rem_euclid(360.0) - 180.0;
                    assert!(dh.abs() <= f64::from(caps.max_dh_ab) + 1e-3, "Δh {dh}");
                    let ratio = ca / cb;
                    assert!(
                        ratio >= f64::from(caps.c_ratio.0) - 1e-3
                            && ratio <= f64::from(caps.c_ratio.1) + 1e-3,
                        "C ratio {ratio}"
                    );
                    dl += a[0] - b[0];
                    c_before += cb;
                    c_after += ca;
                }
                #[allow(clippy::cast_precision_loss)]
                let n = face.len() as f64;
                let tag = (group, preset, amount, max_delta_l);
                assert!(dl / n <= f64::from(caps.max_mean_dl_star) + 1e-3, "{tag:?}");
                let floor = (c_before / n).min(f64::from(caps.c_mean_floor_ab));
                assert!(c_after / n >= floor - 1e-3, "{tag:?}");
            }
        }
    }
}
