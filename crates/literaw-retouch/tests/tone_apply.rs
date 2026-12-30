//! CPU skin_tone application and mask behaviour (AC-R03-01, AC-R03-03).
#![allow(clippy::cast_possible_truncation, clippy::expect_used)]

use literaw_color::{
    measure::{Mt0, delta_e_2000},
    oklab::OklabWork,
    skin::protect_weight,
};
use literaw_retouch::tone::{
    ApplyTo, SkinToneParams, ToneApplication, ToneCaps, ToneMapper, TonePreset, ToneSample,
    ToneScope,
};
use literaw_testkit::syn_tone::{DEFAULT_FACE_W, DEFAULT_SEED, GROUPS_L_STAR, syn_tone};

#[derive(Clone, Copy)]
struct Pixel {
    n15: [f32; 3],
    layer_input: [f32; 3],
    face: f32,
    body: f32,
    protect: f32,
    neck: f32,
}

fn skin(rgb: [f32; 3]) -> Pixel {
    Pixel {
        n15: rgb,
        layer_input: rgb,
        face: 1.0,
        body: 0.0,
        protect: 0.0,
        neck: 0.0,
    }
}

fn rgb(l: f64, c: f64, hue: f64) -> [f32; 3] {
    OklabWork::new()
        .expect("oklab")
        .work_from_lch([l, c, hue.to_radians()])
        .map(|c| c as f32)
}

fn cool_white(amount: u8) -> SkinToneParams {
    SkinToneParams {
        preset: TonePreset::CoolWhite,
        amount,
        apply_to: ApplyTo::AllSkin,
    }
}

struct Applied {
    pixels: Vec<[f32; 3]>,
    amount: f32,
    face_neck_de: Option<[f64; 2]>,
    body_mask_unavailable: bool,
}

fn render(
    pixels: &[Pixel],
    params: &SkinToneParams,
    enabled: bool,
    opacity: u8,
    face_count: usize,
    reliable_body: bool,
    q90: f32,
) -> Applied {
    let scope = ToneScope::resolve(params.apply_to, face_count, reliable_body);
    let weights: Vec<_> = pixels
        .iter()
        .map(|p| scope.weight(p.n15, p.face, p.body, p.protect))
        .collect();
    let samples = |alpha: fn(&Pixel) -> f32| -> Vec<_> {
        pixels
            .iter()
            .zip(&weights)
            .filter(|(p, _)| alpha(p) > 0.0)
            .map(|(p, &weight)| ToneSample {
                pixel: p.layer_input,
                weight,
                alpha: alpha(p),
            })
            .collect()
    };
    let (face, neck) = (samples(|p| p.face), samples(|p| p.neck));
    let application = ToneApplication::prepare(
        params,
        enabled,
        opacity,
        scope,
        [&face, &neck],
        q90,
        ToneCaps::new(8.0),
    )
    .expect("tone application");
    Applied {
        pixels: pixels
            .iter()
            .zip(weights)
            .map(|(p, weight)| application.apply(p.layer_input, weight))
            .collect(),
        amount: application.amount(),
        face_neck_de: application.face_neck_de(),
        body_mask_unavailable: scope == ToneScope::BodyMaskUnavailable,
    }
}

fn bits(pixels: &[[f32; 3]]) -> Vec<u32> {
    pixels.iter().flatten().map(|v| v.to_bits()).collect()
}

// TC-UNIT-SKIN-070
#[test]
fn zero_correction_is_bit_identical() {
    let pixels = [
        skin(rgb(0.59, 0.10, 48.0)),
        Pixel {
            layer_input: [-0.0, f32::from_bits(0x7fc0_0071), 0.0],
            face: 0.0,
            ..skin(rgb(0.65, 0.10, 48.0))
        },
    ];
    let keep = SkinToneParams {
        preset: TonePreset::Keep,
        ..cool_white(100)
    };
    let cases = [
        (keep, true, 100, 1.0),
        (cool_white(0), true, 100, 1.0),
        (cool_white(100), false, 100, 1.0),
        (cool_white(100), true, 0, 1.0),
        (cool_white(100), true, 100, 0.0),
    ];
    let expected = bits(&pixels.map(|p| p.layer_input));
    for (params, enabled, opacity, alpha) in cases {
        let pixels = [
            Pixel {
                face: alpha,
                ..pixels[0]
            },
            pixels[1],
        ];
        let out = render(&pixels, &params, enabled, opacity, 1, true, 0.8);
        assert_eq!(
            bits(&out.pixels),
            expected,
            "{params:?} {enabled} {opacity} {alpha}"
        );
    }
}

// TC-UNIT-SKIN-070
#[test]
fn uses_the_n15_skin_weight_with_alpha_and_opacity_once() {
    let skin_rgb = rgb(0.59, 0.10, 48.0);
    let n15 = rgb(0.57, 0.12, 64.0);
    let pixels = [
        Pixel {
            n15,
            face: 0.5,
            ..skin(skin_rgb)
        },
        Pixel {
            n15: [0.0, 0.1, 0.0],
            ..skin(skin_rgb)
        },
        Pixel {
            face: 0.0,
            ..skin(skin_rgb)
        },
        Pixel {
            protect: 1.0,
            body: 1.0,
            ..skin(skin_rgb)
        },
    ];
    let q90 = 0.8;
    let out = render(&pixels, &cool_white(80), true, 50, 1, true, q90);
    let mapper = ToneMapper::new(TonePreset::CoolWhite, q90, ToneCaps::new(8.0)).expect("mapper");
    let weight = protect_weight(n15, Some(0.5));
    let expected = mapper.apply(skin_rgb, weight, 0.4);
    assert_ne!(bits(&[skin_rgb]), bits(&[expected]));
    assert_ne!(
        bits(&[expected]),
        bits(&[mapper.apply(skin_rgb, protect_weight(skin_rgb, Some(0.5)), 0.4)])
    );
    assert_eq!(
        bits(&out.pixels),
        bits(&[expected, skin_rgb, skin_rgb, skin_rgb])
    );
}

// TC-UNIT-SKIN-070
#[test]
fn uses_the_selected_face_and_falls_back_without_owned_body_skin() {
    let skin_rgb = rgb(0.59, 0.10, 48.0);
    let pixels = [
        Pixel {
            face: 0.5,
            body: 0.8,
            ..skin(skin_rgb)
        },
        Pixel {
            face: 0.0,
            body: 0.8,
            ..skin(skin_rgb)
        },
        Pixel {
            face: 0.0,
            body: 0.0,
            ..skin(skin_rgb)
        },
        Pixel {
            face: 0.0,
            body: 0.8,
            neck: 1.0,
            ..skin(rgb(0.53, 0.10, 56.0))
        },
    ];
    let face_only = SkinToneParams {
        apply_to: ApplyTo::FaceOnly,
        ..cool_white(100)
    };
    let face = render(&pixels, &face_only, true, 100, 1, true, 0.8);
    let all = render(&pixels, &cool_white(100), true, 100, 1, true, 0.8);
    assert!(!face.body_mask_unavailable);
    assert!(!all.body_mask_unavailable);
    assert_ne!(bits(&face.pixels[..1]), bits(&[skin_rgb]));
    assert_eq!(
        bits(&face.pixels[1..]),
        bits(
            &pixels[1..]
                .iter()
                .map(|p| p.layer_input)
                .collect::<Vec<_>>()
        )
    );
    assert_eq!(bits(&all.pixels[..1]), bits(&all.pixels[1..2])); // max(0.5, 0.8)
    assert_ne!(bits(&all.pixels[1..2]), bits(&[skin_rgb]));
    assert_eq!(bits(&all.pixels[2..3]), bits(&[skin_rgb]));
    assert!(face.face_neck_de.is_some());
    assert!(all.face_neck_de.is_some());

    for (count, reliable) in [(1, false), (2, true)] {
        let fallback = render(&pixels, &cool_white(100), true, 100, count, reliable, 0.8);
        assert!(fallback.body_mask_unavailable);
        assert_eq!(bits(&fallback.pixels), bits(&face.pixels));
        assert_eq!(fallback.face_neck_de, face.face_neck_de);
    }
}

fn face_neck_de(pixels: &[Pixel], rgb: &[[f32; 3]]) -> f64 {
    let mt = Mt0::new().expect("MT-1");
    let mean = |alpha: fn(&Pixel) -> f32| {
        let mut sum = [0.0; 3];
        let mut total = 0.0;
        for (p, &rgb) in pixels.iter().zip(rgb) {
            let a = f64::from(alpha(p));
            if a > 0.0 {
                total += a;
                for (s, lab) in sum.iter_mut().zip(mt.mt1(rgb)) {
                    *s += a * lab;
                }
            }
        }
        sum.map(|s| s / total)
    };
    delta_e_2000(mean(|p| p.face), mean(|p| p.neck))
}

// TC-GOLD-SKIN-071
#[test]
fn syn_tone_presets_respect_the_face_neck_limit() {
    let ok = OklabWork::new().expect("oklab");
    let mut max_increase = f64::NEG_INFINITY;
    for group in 0..GROUPS_L_STAR.len() {
        let t = syn_tone(group, DEFAULT_FACE_W, DEFAULT_SEED);
        let mut lightness = Vec::new();
        let mut pixels = Vec::new();
        for (i, &face) in t.face.iter().enumerate() {
            let (body, neck) = (t.body[i], t.neck[i]);
            if face > 0.0 {
                lightness.push(t.lab[i][0]);
            }
            if face > 0.0 || neck > 0.0 {
                let rgb = ok.to_work(t.lab[i].map(f64::from)).map(|c| c as f32);
                pixels.push(Pixel {
                    face,
                    body,
                    neck,
                    ..skin(rgb)
                });
            }
        }
        lightness.sort_unstable_by(f32::total_cmp);
        let q90 = lightness[(lightness.len() * 9).div_ceil(10) - 1];
        let input: Vec<_> = pixels.iter().map(|p| p.layer_input).collect();
        let before = face_neck_de(&pixels, &input);
        // tone_fixture pins the scene MT-0 baseline. The preset cap uses MT-1.
        eprintln!("SYN-TONE group {group} MT-1 face–neck ΔE00 before: {before:.6}");
        for preset in [
            TonePreset::Keep,
            TonePreset::CoolWhite,
            TonePreset::WarmWhite,
            TonePreset::Cream,
            TonePreset::Honey,
        ] {
            for amount in [0, 40, 100] {
                let params = SkinToneParams {
                    preset,
                    ..cool_white(amount)
                };
                let out = render(&pixels, &params, true, 100, 1, true, q90);
                let after = face_neck_de(&pixels, &out.pixels);
                assert!(
                    after - before <= 0.5,
                    "group {group}, {preset:?} {amount}: {before} → {after}"
                );
                assert_eq!(out.face_neck_de, Some([before, after]));
                max_increase = max_increase.max(after - before);
            }
        }
    }
    eprintln!("SYN-TONE max face–neck ΔE00 increase: {max_increase:+.6}");
}

// TC-GOLD-SKIN-071
#[test]
fn reduces_the_same_amount_for_face_and_body_when_the_neck_cap_binds() {
    let face = rgb(0.68, 0.09, 48.0);
    let neck = rgb(0.60, 0.09, 48.0);
    let pixels = [
        skin(face),
        Pixel {
            face: 0.0,
            body: 0.2,
            neck: 1.0,
            ..skin(neck)
        },
        Pixel {
            face: 0.0,
            body: 1.0,
            ..skin(neck)
        },
    ];
    let mapper = ToneMapper::new(TonePreset::CoolWhite, 0.8, ToneCaps::new(8.0)).expect("mapper");
    let weight = [
        protect_weight(face, Some(1.0)),
        protect_weight(neck, Some(0.2)),
        protect_weight(neck, Some(1.0)),
    ];
    let before = face_neck_de(&pixels, &[face, neck, neck]);
    let full = [face, neck, neck]
        .into_iter()
        .zip(weight)
        .map(|(pixel, w)| mapper.apply(pixel, w, 1.0))
        .collect::<Vec<_>>();
    let at_full = face_neck_de(&pixels, &full);
    assert!(
        at_full - before > 0.5,
        "fixture must trigger the cap: {before} → {at_full}"
    );

    let out = render(&pixels, &cool_white(100), true, 100, 1, true, 0.8);
    assert!(
        (0.0..1.0).contains(&out.amount) && out.amount > 0.0,
        "{}",
        out.amount
    );
    let after = face_neck_de(&pixels, &out.pixels);
    assert!(after - before <= 0.5, "{before} → {after}");
    assert!(
        after > before,
        "the preset must retain a positive correction"
    );
    assert_eq!(out.face_neck_de, Some([before, after]));
    for (i, p) in pixels.iter().enumerate() {
        assert_eq!(
            bits(&out.pixels[i..=i]),
            bits(&[mapper.apply(p.layer_input, weight[i], out.amount)])
        );
    }

    let without_neck = pixels.map(|p| Pixel { neck: 0.0, ..p });
    let uncapped = render(&without_neck, &cool_white(100), true, 100, 1, true, 0.8);
    assert!(uncapped.face_neck_de.is_none());
    assert_eq!(bits(&uncapped.pixels), bits(&full));
    eprintln!(
        "Binding cap: ΔE00 {before:.6} → {at_full:.6} at full Amount, {after:.6} at Amount {:.6}",
        out.amount
    );
}
