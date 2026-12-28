//! Preset candidate in Oklab LCh (AC-R03-05).
#![allow(clippy::many_single_char_names)]

use literaw_retouch::tone::{
    TonePreset,
    preset::{apply_tone_lch, soften_highlight},
    preset_def,
};

const PRESETS: [TonePreset; 5] = [
    TonePreset::Keep,
    TonePreset::CoolWhite,
    TonePreset::WarmWhite,
    TonePreset::Cream,
    TonePreset::Honey,
];

// TC-UNIT-SKIN-074
#[test]
fn candidate_matches_the_formula() {
    for preset in PRESETS {
        let p = preset_def(preset);
        for l in [0.45_f32, 0.65, 0.85] {
            for h in [40.0_f32, 60.0, 80.0] {
                for c in [0.015_f32, 0.03, 0.07, 0.12] {
                    for (a, w) in [(0.0_f32, 1.0), (0.4, 1.0), (1.0, 1.0), (0.8, 0.5)] {
                        let (l2, c2, h2) = apply_tone_lch(l, c, h, w, a, p);
                        let a = a * w;
                        let want_c = (c * (1.0 + a * (p.kappa - 1.0))).max(c.min(0.030));
                        assert!((l2 - l * (1.0 + a * p.dl_x100 / 70.0)).abs() <= 1e-5);
                        assert!((c2 - want_c).abs() <= 1e-5, "{preset:?} C {c2} != {want_c}");
                        assert!((h2 - (h + a * p.dh_deg)).abs() <= 1e-5);
                        if a == 0.0 {
                            assert_eq!([l2, c2, h2].map(f32::to_bits), [l, c, h].map(f32::to_bits));
                        }
                    }
                }
            }
        }
    }
}

// TC-UNIT-SKIN-074
#[test]
fn diffuse_white_is_never_lifted() {
    for preset in PRESETS {
        for l in [1.0_f32, 1.2] {
            let (l2, ..) = apply_tone_lch(l, 0.05, 60.0, 1.0, 1.0, preset_def(preset));
            assert!(l2 <= l, "{preset:?}: {l} -> {l2}");
        }
    }
}

// TC-UNIT-SKIN-074
#[test]
fn cream_compresses_above_q90_only() {
    let strength = preset_def(TonePreset::Cream).highlight_soft;
    let q90 = 0.75;
    for (a, w) in [(0.4_f32, 1.0), (1.0, 1.0), (1.0, 0.4), (1.0, 0.0)] {
        let got = soften_highlight(0.85, q90, strength, a, w);
        assert!(
            (got - (q90 + 0.10 * (1.0 - 0.3 * a * w))).abs() <= 1e-5,
            "{got}"
        );
        assert_eq!(
            soften_highlight(0.70, q90, strength, a, 1.0).to_bits(),
            0.70_f32.to_bits()
        );
    }
    assert_eq!(
        soften_highlight(0.85, q90, strength, 0.0, 1.0).to_bits(),
        0.85_f32.to_bits()
    );
}

// TC-UNIT-SKIN-074
#[test]
fn lightness_lift_tapers_into_diffuse_white() {
    let preset = preset_def(TonePreset::CoolWhite);
    let l = 0.975_f32;
    let (after, ..) = apply_tone_lch(l, 0.08, 60.0, 1.0, 1.0, preset);
    assert!((after - l * (1.0 + 0.5 * 4.0 / 70.0)).abs() <= 1e-5);
}

// TC-UNIT-SKIN-074
#[test]
fn zero_weight_and_keep_preserve_input_bits() {
    let expected = [0.7_f32, 0.03, -0.0].map(f32::to_bits);
    for (preset, weight) in [(TonePreset::Keep, 1.0), (TonePreset::Cream, 0.0)] {
        let (l, c, h) = apply_tone_lch(0.7, 0.03, -0.0, weight, 1.0, preset_def(preset));
        assert_eq!([l, c, h].map(f32::to_bits), expected);
    }
}
