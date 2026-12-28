//! Identity and mask behaviour of an R03 layer (AC-R03-01). Red until T-R03-04: replace
//! the stand-in below with the real function and drop `#[ignore]`.
#![allow(
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::unimplemented,
    unused_variables
)]

use literaw_color::oklab::OklabWork;
use literaw_retouch::tone::{
    ApplyTo, SkinEvenParams, SkinRednessParams, SkinToneParams, ToneLayer, TonePreset,
};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, SynTone, syn_tone};

/// Stand-in for one R03 layer over linear Rec.2020 pixels; `alpha` is `α_skin` of A04.
fn apply_layer(
    t: &SynTone,
    input: &[[f32; 3]],
    layer: &ToneLayer,
    enabled: bool,
    opacity: u8,
    alpha: &[f32],
) -> Vec<[f32; 3]> {
    unimplemented!("T-R03-04: apply_layer")
}

fn layers(amount: u8) -> [ToneLayer; 3] {
    [
        ToneLayer::Even(SkinEvenParams {
            amount,
            keep_flush: 40,
            body_match: 0,
        }),
        ToneLayer::Redness(SkinRednessParams {
            amount,
            keep_flush: 40,
        }),
        ToneLayer::Tone(SkinToneParams {
            preset: TonePreset::CoolWhite,
            amount,
            apply_to: ApplyTo::AllSkin,
        }),
    ]
}

fn scene() -> (SynTone, Vec<[f32; 3]>, Vec<f32>) {
    let ok = OklabWork::new().expect("oklab");
    let t = syn_tone(1, DEFAULT_FACE_W, DEFAULT_SEED);
    let input = t
        .lab
        .iter()
        .map(|p| ok.to_work(p.map(f64::from)).map(|c| c as f32))
        .collect();
    let alpha = t.face.iter().zip(&t.body).map(|(f, b)| f.max(*b)).collect();
    (t, input, alpha)
}

fn bits(x: &[[f32; 3]]) -> Vec<u32> {
    x.iter().flatten().map(|v| v.to_bits()).collect()
}

// TC-UNIT-SKIN-070
#[test]
#[ignore = "T-R03-04: apply_layer chưa hiện thực"]
fn zero_correction_is_bit_identical() {
    let (t, input, alpha) = scene();
    let none = vec![0.0; alpha.len()];
    let keep = ToneLayer::Tone(SkinToneParams {
        preset: TonePreset::Keep,
        amount: 100,
        apply_to: ApplyTo::AllSkin,
    });
    let mut cases = vec![(keep, true, 100, &alpha)];
    cases.extend(layers(0).map(|l| (l, true, 100, &alpha)));
    cases.extend(layers(100).map(|l| (l, false, 100, &alpha)));
    cases.extend(layers(100).map(|l| (l, true, 0, &alpha)));
    cases.extend(layers(100).map(|l| (l, true, 100, &none)));
    for (layer, enabled, opacity, alpha) in cases {
        let out = apply_layer(&t, &input, &layer, enabled, opacity, alpha);
        assert_eq!(
            bits(&out),
            bits(&input),
            "{layer:?} enabled {enabled} opacity {opacity}"
        );
    }
}

// TC-UNIT-SKIN-070
#[test]
#[ignore = "T-R03-04: apply_layer chưa hiện thực"]
fn only_masked_skin_changes_and_alpha_scales_it() {
    let (t, input, alpha) = scene();
    let half: Vec<f32> = alpha.iter().map(|a| a * 0.5).collect();
    let tone = &layers(100)[2];
    let full = apply_layer(&t, &input, tone, true, 100, &alpha);
    let soft = apply_layer(&t, &input, tone, true, 100, &half);
    let change = |out: &[[f32; 3]]| -> f32 {
        out.iter()
            .flatten()
            .zip(input.iter().flatten())
            .map(|(o, i)| (o - i).abs())
            .sum()
    };
    assert!(change(&full) > 0.0);
    assert!(change(&soft) > 0.0 && change(&soft) < change(&full));
    for ((out, before), &a) in full.iter().zip(&input).zip(&alpha) {
        if a <= 0.0 {
            assert_eq!(out.map(f32::to_bits), before.map(f32::to_bits));
        }
    }
}
