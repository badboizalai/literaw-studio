//! Preset candidate in Oklab `LCh` (AC-R03-05). Red until T-R03-03: replace the two
//! stand-ins below with the real functions and drop `#[ignore]`.
#![allow(
    clippy::unimplemented,
    unused_variables,
    clippy::many_single_char_names
)]

use literaw_retouch::tone::{PresetDef, TonePreset, preset_def};

/// Stand-in for `apply_tone_lch` (contracts/skin_tone_types.rs): `(L', C', h')`.
fn apply_tone_lch(l: f32, c: f32, h_deg: f32, w: f32, a: f32, p: PresetDef) -> (f32, f32, f32) {
    unimplemented!("T-R03-03: apply_tone_lch")
}

/// Stand-in for the highlight softening of REQ-R03-07; `l` is the preset result.
fn soften_highlight(l: f32, q90: f32, strength: f32, a: f32, w: f32) -> f32 {
    unimplemented!("T-R03-03: soften_highlight")
}

const PRESETS: [TonePreset; 5] = [
    TonePreset::Keep,
    TonePreset::CoolWhite,
    TonePreset::WarmWhite,
    TonePreset::Cream,
    TonePreset::Honey,
];

// TC-UNIT-SKIN-074
#[test]
#[ignore = "T-R03-03: apply_tone_lch chưa hiện thực"]
fn candidate_matches_the_formula() {
    for preset in PRESETS {
        let p = preset_def(preset);
        for l in [0.45_f32, 0.65, 0.85] {
            for h in [40.0_f32, 60.0, 80.0] {
                for c in [0.03_f32, 0.07, 0.12] {
                    for a in [0.0_f32, 0.4, 1.0] {
                        let (l2, c2, h2) = apply_tone_lch(l, c, h, 1.0, a, p);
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
#[ignore = "T-R03-03: apply_tone_lch chưa hiện thực"]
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
#[ignore = "T-R03-03: soften_highlight chưa hiện thực"]
fn cream_compresses_above_q90_only() {
    let strength = preset_def(TonePreset::Cream).highlight_soft;
    let q90 = 0.75;
    for a in [0.4_f32, 1.0] {
        let got = soften_highlight(0.85, q90, strength, a, 1.0);
        assert!(
            (got - (q90 + 0.10 * (1.0 - 0.3 * a))).abs() <= 1e-5,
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
