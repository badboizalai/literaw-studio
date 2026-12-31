//! SPEC-R04 T-R04-05 CPU reference tests for `lip_color` (TC-UNIT-LIP-001).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::expect_used,
    clippy::float_cmp
)]

use literaw_color::oklab::OklabWork;
use literaw_retouch::features::{
    CapHit, FeatureSkip, FeatureStats, LipColorParams, LipColorer, LipInput, RegionStats,
};
use proptest::prelude::*;

const W: u32 = 96;
const H: u32 = 48;
/// 0.01·IOD = 2 px.
const IOD: f32 = 200.0;
/// Red, pink and brown SYN-LIP colors, all well inside Rec.2020 after a ×1.4 chroma gain.
const COLORS: [[f32; 3]; 3] = [[0.55, 0.11, 0.05], [0.70, 0.09, 0.02], [0.42, 0.06, 0.04]];

/// SYN-LIP: skin background, a lip rectangle and a bright horizontal highlight band.
struct Syn {
    pixels: Vec<[f32; 3]>,
    /// Lip alpha; deliberately bleeds 8 px past `outer`.
    lips: Vec<f32>,
    outer: Vec<f32>,
}

fn inside(i: usize, x: [u32; 2], y: [u32; 2]) -> bool {
    let (px, py) = (i as u32 % W, i as u32 / W);
    (x[0]..x[1]).contains(&px) && (y[0]..y[1]).contains(&py)
}

fn syn(color: [f32; 3]) -> Syn {
    let len = (W * H) as usize;
    let outer_at = |i| inside(i, [24, 72], [12, 36]);
    Syn {
        pixels: (0..len)
            .map(|i| {
                if inside(i, [32, 64], [20, 23]) {
                    [color[0] + 0.15, color[1], color[2]]
                } else if outer_at(i) {
                    color
                } else {
                    [0.72, 0.03, 0.04]
                }
            })
            .collect(),
        lips: (0..len)
            .map(|i| f32::from(u8::from(inside(i, [16, 80], [4, 44]))))
            .collect(),
        outer: (0..len).map(|i| f32::from(u8::from(outer_at(i)))).collect(),
    }
}

fn stats() -> FeatureStats {
    FeatureStats {
        face_id: "0011223344556677".into(),
        iod_px: IOD,
        sclera: None,
        iris: None,
        teeth: None,
        lips: Some(RegionStats {
            sigma_d: 0.02,
            area_px: 1152.0,
            ..RegionStats::default()
        }),
        iris_lambda_lut: [1.0; 101],
        vesselness: Vec::new(),
    }
}

fn run(s: &Syn, saturation: i8, hue: i8, gloss: u8, opacity: f32) -> Vec<[f32; 3]> {
    let mut out = s.pixels.clone();
    let report = LipColorer::new()
        .expect("colorer")
        .apply(
            &stats(),
            &mut out,
            &LipInput {
                width: W,
                height: H,
                lips: &s.lips,
                lips_outer: &s.outer,
            },
            LipColorParams {
                saturation,
                hue,
                gloss,
            },
            opacity,
        )
        .expect("apply");
    assert_eq!(report.skipped, None);
    out
}

fn chroma(p: [f32; 3]) -> f32 {
    p[1].hypot(p[2])
}

fn hue_deg(p: [f32; 3]) -> f32 {
    p[2].atan2(p[1]).to_degrees()
}

/// Flat lip pixel (no highlight).
const FLAT: usize = (30 * W + 40) as usize;
/// Highlight pixel.
const SHINE: usize = (21 * W + 48) as usize;

// TC-UNIT-LIP-001
#[test]
fn saturation_and_hue_are_measured_separately() {
    for color in COLORS {
        let s = syn(color);
        for (sat, ratio) in [(100, 1.4), (-100, 0.6), (50, 1.2)] {
            let p = run(&s, sat, 0, 0, 1.0)[FLAT];
            assert!((chroma(p) / chroma(color) - ratio).abs() < 0.01);
            assert!((hue_deg(p) - hue_deg(color)).abs() < 0.5);
            assert_eq!(p[0], color[0]);
        }
        for (hue, dh) in [(100, 20.0), (-100, -20.0)] {
            let p = run(&s, 0, hue, 0, 1.0)[FLAT];
            assert!((hue_deg(p) - hue_deg(color) - dh).abs() < 0.5);
            assert!((chroma(p) / chroma(color) - 1.0).abs() < 0.01);
            assert_eq!(p[0], color[0]);
        }
    }
}

// TC-UNIT-LIP-001
#[test]
fn gloss_lifts_highlights_only_and_desaturates_them() {
    for color in COLORS {
        let s = syn(color);
        let out = run(&s, 0, 0, 100, 1.0);
        let dl = out[SHINE][0] - s.pixels[SHINE][0];
        assert!(dl > 0.005 && dl <= 0.08, "ΔL {dl}");
        assert!(chroma(out[SHINE]) < chroma(s.pixels[SHINE]));
        assert!(
            out.iter()
                .zip(&s.pixels)
                .all(|(o, i)| (0.0..=0.08).contains(&(o[0] - i[0])))
        );
        assert_eq!(out[FLAT], s.pixels[FLAT]);
    }
}

// TC-UNIT-LIP-001
#[test]
fn nothing_leaks_past_dilated_lips_outer() {
    let s = syn(COLORS[0]);
    let out = run(&s, 100, 100, 100, 1.0);
    let changed: Vec<usize> = (0..out.len()).filter(|&i| out[i] != s.pixels[i]).collect();
    // 2 px ring around the 24..72 × 12..36 rectangle is allowed, nothing further.
    assert!(changed.iter().all(|&i| inside(i, [22, 74], [10, 38])));
    assert!(changed.contains(&((24 * W + 22) as usize)));
    assert!(
        !changed.contains(&((10 * W + 22) as usize)),
        "disk, not square"
    );
}

// TC-UNIT-LIP-001
#[test]
fn zero_sliders_zero_opacity_and_zero_alpha_keep_bits() {
    let mut s = syn(COLORS[0]);
    assert_eq!(run(&s, 0, 0, 0, 1.0), s.pixels);
    assert_eq!(run(&s, 100, 100, 100, 0.0), s.pixels);
    let half = run(&s, 100, 0, 0, 0.5)[FLAT];
    assert!((chroma(half) / chroma(s.pixels[FLAT]) - 1.2).abs() < 0.01);
    s.lips.fill(0.0);
    assert_eq!(run(&s, 100, 100, 100, 1.0), s.pixels);
}

// TC-UNIT-LIP-001
#[test]
fn missing_masks_or_stats_skip_and_bad_lengths_fail() {
    let s = syn(COLORS[0]);
    let colorer = LipColorer::new().expect("colorer");
    let params = LipColorParams {
        saturation: 100,
        hue: 0,
        gloss: 0,
    };
    let no_lips_stats = FeatureStats {
        lips: None,
        ..stats()
    };
    for (stats, lips, outer) in [
        (stats(), &[][..], &s.outer[..]),
        (stats(), &s.lips[..], &[][..]),
        (no_lips_stats, &s.lips[..], &s.outer[..]),
    ] {
        let mut out = s.pixels.clone();
        let input = LipInput {
            width: W,
            height: H,
            lips,
            lips_outer: outer,
        };
        let report = colorer
            .apply(&stats, &mut out, &input, params, 1.0)
            .expect("apply");
        assert_eq!(report.skipped, Some(FeatureSkip::AiLowConfidence));
        assert_eq!(out, s.pixels);
    }
    let input = LipInput {
        width: W,
        height: H + 1,
        lips: &s.lips,
        lips_outer: &s.outer,
    };
    let mut out = s.pixels.clone();
    assert!(
        colorer
            .apply(&stats(), &mut out, &input, params, 1.0)
            .is_err()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // TC-UNIT-LIP-001
    #[test]
    fn changed_pixels_never_have_negative_rgb(
        l in 0.2_f32..0.9,
        a in -0.3_f32..0.4,
        b in -0.3_f32..0.3,
        saturation in -100_i8..=100,
        hue in -100_i8..=100,
        gloss in 0_u8..=100,
    ) {
        let oklab = OklabWork::new().expect("oklab");
        let s = syn([l, a, b]);
        let out = run(&s, saturation, hue, gloss, 1.0);
        for (o, i) in out.iter().zip(&s.pixels) {
            if o != i {
                let rgb = oklab.to_work(o.map(f64::from));
                prop_assert!(rgb.iter().all(|&c| c as f32 >= 0.0), "{rgb:?}");
            }
        }
    }
}

// TC-UNIT-LIP-001
#[test]
fn gamut_clamp_is_reported() {
    let s = syn([0.6, 0.3, 0.12]);
    let mut out = s.pixels.clone();
    let report = LipColorer::new()
        .expect("colorer")
        .apply(
            &stats(),
            &mut out,
            &LipInput {
                width: W,
                height: H,
                lips: &s.lips,
                lips_outer: &s.outer,
            },
            LipColorParams {
                saturation: 100,
                hue: 0,
                gloss: 0,
            },
            1.0,
        )
        .expect("apply");
    assert!(
        report
            .cap_hits
            .iter()
            .any(|&(c, n)| c == CapHit::Gamut && n > 0)
    );
}
