//! GuardrailEngine: pure evaluate, sorting, hysteresis, dismiss, plastic & panel meters
//! (SPEC-R06 REQ-R06-01, -15, -18, -19, -23, -24; AC-R06-01, -10, -11, -14).

#![allow(clippy::float_cmp, clippy::unwrap_used)] // exact contract values; test code

use std::sync::Arc;

use literaw_retouch::{
    features::FeatureMetrics,
    guard::{
        BatchEvent, DefaultGuardrailEngine, FaceInputs, GuardInputs, GuardState, GuardrailEngine,
        MeterZone, ResolvedContext, Rule, Severity, Warning, dismiss_active, effective_level,
        plastic_score, record_dismiss, resolve,
    },
    liquify::{Limited, LiquifyMetrics},
    skin::metrics::SkinMetrics,
};
use proptest::prelude::*;
use serde_json::Value;

const CATALOG: &str = include_str!("../../../resources/context/profiles.v1.json");

fn ctx(id: &str) -> ResolvedContext {
    let catalog: Value = serde_json::from_str(CATALOG).unwrap();
    let profiles = catalog["profiles"].as_array().unwrap();
    let retouch = profiles
        .iter()
        .find(|p| p["id"] == id)
        .map(|p| &p["retouch"]);
    resolve(id, retouch, None).context
}

fn face(id: &str) -> FaceInputs {
    FaceInputs {
        face_id: id.to_owned(),
        skin: None,
        features: None,
        liquify: None,
        skin_line_dev_deg: None,
    }
}

fn empty_inputs() -> GuardInputs {
    GuardInputs {
        faces: Vec::new(),
        grain_amount: None,
        image_line_bend_count: None,
        batch: None,
    }
}

fn skin_face(id: &str, edit: impl FnOnce(&mut SkinMetrics)) -> FaceInputs {
    let mut m = SkinMetrics {
        trs: 0.8,
        trs_reliable: true,
        entropy_ratio: 0.9,
        chroma_var_ratio: 0.9,
        ..SkinMetrics::default()
    };
    edit(&mut m);
    FaceInputs {
        skin: Some(m),
        ..face(id)
    }
}

fn liquify_face(id: &str, edit: impl FnOnce(&mut LiquifyMetrics)) -> FaceInputs {
    let mut m = LiquifyMetrics::default();
    edit(&mut m);
    FaceInputs {
        liquify: Some(m),
        ..face(id)
    }
}

fn feature_face(id: &str, edit: impl FnOnce(&mut FeatureMetrics)) -> FaceInputs {
    let mut m = FeatureMetrics::default();
    edit(&mut m);
    FaceInputs {
        features: Some(m),
        ..face(id)
    }
}

fn summary(warnings: &[Warning]) -> Vec<(Severity, Rule, Option<&str>)> {
    warnings
        .iter()
        .map(|w| (w.severity, w.rule, w.face_id.as_deref()))
        .collect()
}

// TC-UNIT-GRD-001
#[test]
fn evaluate_is_deterministic_across_1000_multithreaded_runs() {
    let engine = Arc::new(DefaultGuardrailEngine);
    let corporate = Arc::new(ctx("corporate"));
    let inputs = Arc::new(GuardInputs {
        faces: vec![
            FaceInputs {
                face_id: "00000000000000b2".to_owned(),
                skin: Some(SkinMetrics {
                    trs: 0.12,
                    trs_reliable: true,
                    smoothing_pct: 55,
                    level_effective: 2,
                    mean_dlab: [5.0, 0.0, 0.0],
                    ..SkinMetrics::default()
                }),
                features: Some(FeatureMetrics {
                    teeth_l_star: Some([84.0, 91.0]),
                    ..FeatureMetrics::default()
                }),
                liquify: Some(LiquifyMetrics {
                    active: true,
                    eye_pct: [13.0, 0.0, 13.0],
                    jaw_pct: -8.5,
                    line_bend_count: 1,
                    id_drift: 0.02,
                    ..LiquifyMetrics::default()
                }),
                skin_line_dev_deg: Some(15.0),
            },
            FaceInputs {
                face_id: "00000000000000a1".to_owned(),
                skin: Some(SkinMetrics {
                    trs: 0.50,
                    trs_reliable: true,
                    level_effective: 1,
                    ..SkinMetrics::default()
                }),
                features: None,
                liquify: Some(LiquifyMetrics {
                    active: true,
                    eye_pct: [2.0, 0.0, 2.0],
                    ..LiquifyMetrics::default()
                }),
                skin_line_dev_deg: Some(14.0),
            },
        ],
        grain_amount: Some(14),
        image_line_bend_count: Some(2),
        batch: Some(BatchEvent {
            qualifying_images: 12,
        }),
    });
    let state = Arc::new(GuardState::default());

    let (expected_warnings, expected_state) = engine.evaluate(&inputs, &corporate, &state);
    assert!(!expected_warnings.is_empty());

    // Exact canonical order: red > yellow > info, then rule G01..G13, then None before face_id asc.
    assert_eq!(
        summary(&expected_warnings),
        vec![
            (Severity::Red, Rule::G02, Some("00000000000000b2")),
            (Severity::Red, Rule::G03, Some("00000000000000b2")),
            (Severity::Red, Rule::G04, Some("00000000000000b2")),
            (Severity::Yellow, Rule::G01, Some("00000000000000a1")),
            (Severity::Yellow, Rule::G03, Some("00000000000000a1")),
            (Severity::Yellow, Rule::G05, Some("00000000000000b2")),
            (Severity::Yellow, Rule::G06, Some("00000000000000a1")),
            (Severity::Yellow, Rule::G06, Some("00000000000000b2")),
            (Severity::Yellow, Rule::G07, None),
            (Severity::Yellow, Rule::G08, None),
            (Severity::Yellow, Rule::G12, Some("00000000000000b2")),
            (Severity::Yellow, Rule::G13, Some("00000000000000b2")),
            (Severity::Info, Rule::G10, None),
            (Severity::Info, Rule::G11, None),
        ]
    );

    // 1000 runs across 8 threads must produce bit-identical results.
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let engine = Arc::clone(&engine);
            let inputs = Arc::clone(&inputs);
            let corporate = Arc::clone(&corporate);
            let state = Arc::clone(&state);
            let expected_warnings = expected_warnings.clone();
            let expected_active = expected_state.active.clone();
            std::thread::spawn(move || {
                for _ in 0..125 {
                    let (w, s) = engine.evaluate(&inputs, &corporate, &state);
                    assert_eq!(w, expected_warnings);
                    assert_eq!(s.active, expected_active);
                    assert_eq!(s.seen_g09, expected_state.seen_g09);
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
}

// TC-UNIT-GRD-001
#[test]
fn missing_liquify_skips_g03_g04_and_keeps_image_level_g08() {
    let engine = DefaultGuardrailEngine;
    let wedding = ctx("wedding");
    let inp = GuardInputs {
        faces: vec![face("00000000000000a1")],
        image_line_bend_count: Some(2),
        ..empty_inputs()
    };
    let (warnings, _) = engine.evaluate(&inp, &wedding, &GuardState::default());
    assert_eq!(
        summary(&warnings),
        vec![(Severity::Yellow, Rule::G08, None)]
    );

    let without_image_bend = GuardInputs {
        image_line_bend_count: None,
        ..inp
    };
    let (warnings, _) = engine.evaluate(&without_image_bend, &wedding, &GuardState::default());
    assert!(warnings.is_empty());
}

fn arb_face(id: &'static str) -> impl Strategy<Value = FaceInputs> {
    (
        prop::option::of((
            0.05f32..1.0f32,
            any::<bool>(),
            0u8..=80u8,
            0u8..=3u8,
            -2.0f32..12.0f32,
        )),
        prop::option::of((
            prop::option::of(80.0f32..95.0f32),
            prop::option::of(80.0f32..95.0f32),
            prop::option::of(0.75f32..1.1f32),
        )),
        prop::option::of((
            any::<bool>(),
            -14.0f32..14.0f32,
            -12.0f32..12.0f32,
            0.0f32..8.0f32,
            0.0f32..0.05f32,
            0.0f32..3.0f32,
            0u32..=2u32,
        )),
        prop::option::of(0.0f32..25.0f32),
    )
        .prop_map(move |(skin_opt, feat_opt, liq_opt, dev)| FaceInputs {
            face_id: id.to_owned(),
            skin: skin_opt.map(|(trs, reliable, smoothing, level, dl)| SkinMetrics {
                face_id: id.to_owned(),
                trs,
                trs_reliable: reliable,
                smoothing_pct: smoothing,
                level_effective: level,
                mean_dlab: [dl, 0.0, 0.0],
                ..SkinMetrics::default()
            }),
            features: feat_opt.map(|(teeth, sclera, iris)| FeatureMetrics {
                face_id: id.to_owned(),
                teeth_l_star: teeth.map(|a| [82.0, a]),
                sclera_l_star: sclera.map(|a| [82.0, a]),
                iris_contrast_ratio: iris,
                ..FeatureMetrics::default()
            }),
            liquify: liq_opt.map(
                |(active, eye, jaw, disp, drift, asym, bends)| LiquifyMetrics {
                    face_id: id.to_owned(),
                    active,
                    eye_pct: [eye, 0.0, eye.abs()],
                    jaw_pct: jaw,
                    disp_max_pct: disp,
                    id_drift: drift,
                    asym_pct: asym,
                    line_bend_count: bends,
                    ..LiquifyMetrics::default()
                },
            ),
            skin_line_dev_deg: dev,
        })
}

// TC-UNIT-GRD-001
proptest! {
    #[test]
    fn evaluate_is_invariant_under_face_and_state_permutations(
        f0 in arb_face("00000000000000a1"),
        f1 in arb_face("00000000000000b2"),
        f2 in arb_face("00000000000000c3"),
        f3 in arb_face("00000000000000d4"),
        perm in prop::sample::subsequence(vec![0usize, 1, 2, 3], 4),
        reverse_faces in any::<bool>(),
        reverse_state in any::<bool>(),
        grain in prop::option::of(0u8..=25u8),
        img_bends in prop::option::of(0u32..=3u32),
        ctx_idx in 0usize..4usize,
    ) {
        let engine = DefaultGuardrailEngine;
        let ctx_id = ["wedding", "corporate", "beauty_ad", "none"][ctx_idx];
        let context = ctx(ctx_id);
        let ordered = [f0, f1, f2, f3];
        let mut permuted: Vec<FaceInputs> = perm.iter().map(|&i| ordered[i].clone()).collect();
        if reverse_faces {
            permuted.reverse();
        }
        let base_inputs = GuardInputs {
            faces: ordered.to_vec(),
            grain_amount: grain,
            image_line_bend_count: img_bends,
            batch: None,
        };
        let perm_inputs = GuardInputs {
            faces: permuted,
            grain_amount: grain,
            image_line_bend_count: img_bends,
            batch: None,
        };

        let (w1, s1) = engine.evaluate(&base_inputs, &context, &GuardState::default());
        let (w2, s2) = engine.evaluate(&perm_inputs, &context, &GuardState::default());
        prop_assert_eq!(&w1, &w2);
        prop_assert_eq!(&s1.active, &s2.active);
        prop_assert_eq!(s1.seen_g09, s2.seen_g09);

        // Permuting active/dismissed in GuardState also yields identical output.
        let mut shuffled_state = s1.clone();
        if reverse_state {
            shuffled_state.active.reverse();
            shuffled_state.dismissed.reverse();
        }
        let (w3, s3) = engine.evaluate(&base_inputs, &context, &s1);
        let (w4, s4) = engine.evaluate(&perm_inputs, &context, &shuffled_state);
        prop_assert_eq!(w3, w4);
        prop_assert_eq!(s3.active, s4.active);
        prop_assert_eq!(s3.dismissed, s4.dismissed);
        prop_assert_eq!(s3.seen_g09, s4.seen_g09);
    }
}

// TC-UNIT-GRD-001 (hysteresis for face rules G-01..G-06)
#[test]
fn hysteresis_face_rules_g01_to_g06() {
    let engine = DefaultGuardrailEngine;
    let wedding = ctx("wedding");
    let corporate = ctx("corporate");
    let id = "00000000000000a1";

    // G-01 TRS: wedding threshold 0.495, hysteresis +0.02 -> off at >= 0.515.
    // Oscillating +/- 0.01 around 0.495 must not flicker (AC-R06-10).
    let inp = |trs: f32| GuardInputs {
        faces: vec![skin_face(id, |m| m.trs = trs)],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&inp(0.485), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    let (w, s) = engine.evaluate(&inp(0.505), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    assert!((w[0].threshold - 0.495).abs() < 1e-6);
    let (w, s) = engine.evaluate(&inp(0.515), &wedding, &s);
    assert!(w.is_empty());
    assert!(s.active.is_empty());

    // G-01 smoothing hysteresis: corporate T_s = 13.0 -> turns on at 14, holds at 13, off at 12.
    let smooth = |pct: u8| GuardInputs {
        faces: vec![skin_face(id, |m| {
            m.trs = 0.9;
            m.smoothing_pct = pct;
        })],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&smooth(14), &corporate, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    let (w, s) = engine.evaluate(&smooth(13), &corporate, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    let (w, _) = engine.evaluate(&smooth(12), &corporate, &s);
    assert!(w.is_empty());

    // G-02 (red < 0.15, off >= 0.17) replaces G-01 while held, then falls back to G-01 at 0.17.
    let (w, s) = engine.evaluate(&inp(0.14), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G02, Some(id))]);
    let (w, s) = engine.evaluate(&inp(0.16), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G02, Some(id))]);
    let (w, s) = engine.evaluate(&inp(0.17), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    // Missing skin metrics clears hysteresis state.
    let (w, s) = engine.evaluate(
        &GuardInputs {
            faces: vec![face(id)],
            ..empty_inputs()
        },
        &wedding,
        &s,
    );
    assert!(w.is_empty());
    assert!(s.active.is_empty());

    // G-03 (eye): wedding yellow 5.0 (off <= 4.7), red 12.0 (off <= 11.7).
    let eye = |v: f32| GuardInputs {
        faces: vec![liquify_face(id, |m| m.eye_pct = [v, 0.0, v.abs()])],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&eye(12.2), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G03, Some(id))]);
    let (w, s) = engine.evaluate(&eye(11.8), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G03, Some(id))]);
    assert_eq!(w[0].threshold, 12.0);
    let (w, s) = engine.evaluate(&eye(11.7), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G03, Some(id))]);
    assert_eq!(w[0].threshold, 5.0);
    let (w, s) = engine.evaluate(&eye(4.8), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G03, Some(id))]);
    let (w, _) = engine.evaluate(&eye(4.7), &wedding, &s);
    assert!(w.is_empty());

    // G-04 (shape): jaw red 8.0 (off <= 7.7), yellow 4.0 (off <= 3.7).
    let jaw = |v: f32| GuardInputs {
        faces: vec![liquify_face(id, |m| m.jaw_pct = -v)],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&jaw(8.2), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G04, Some(id))]);
    let (w, s) = engine.evaluate(&jaw(7.8), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G04, Some(id))]);
    let (w, s) = engine.evaluate(&jaw(7.7), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G04, Some(id))]);
    let (w, s) = engine.evaluate(&jaw(3.8), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G04, Some(id))]);
    let (w, _) = engine.evaluate(&jaw(3.7), &wedding, &s);
    assert!(w.is_empty());
}

// TC-UNIT-GRD-001 (hysteresis for color, image, feature & identity rules G-05, G-06, G-11..G-13)
#[test]
fn hysteresis_color_image_feature_and_identity_rules() {
    let engine = DefaultGuardrailEngine;
    let wedding = ctx("wedding");
    let corporate = ctx("corporate");
    let id = "00000000000000a1";

    // G-05 (dL > 8, off <= 7.5; face-neck after > 4 & inc > 0.5, off after <= 3.5 or inc <= 0.3).
    let dl = |v: f32| GuardInputs {
        faces: vec![skin_face(id, |m| m.mean_dlab[0] = v)],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&dl(8.2), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G05, Some(id))]);
    let (w, s) = engine.evaluate(&dl(7.6), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G05, Some(id))]);
    let (w, _) = engine.evaluate(&dl(7.5), &wedding, &s);
    assert!(w.is_empty());

    let neck = |before: f32, after: f32| GuardInputs {
        faces: vec![skin_face(id, |m| m.face_neck_de = Some([before, after]))],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&neck(3.4, 4.1), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G05, Some(id))]);
    let (w, s) = engine.evaluate(&neck(3.2, 3.6), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G05, Some(id))]);
    let (w, _) = engine.evaluate(&neck(3.2, 3.5), &wedding, &s);
    assert!(w.is_empty());

    // G-06: dev > 12, off <= 11; clears immediately if dev missing or tone preset != keep.
    let dev = |d: Option<f32>| GuardInputs {
        faces: vec![FaceInputs {
            skin_line_dev_deg: d,
            ..face(id)
        }],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&dev(Some(12.5)), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G06, Some(id))]);
    let (w, s) = engine.evaluate(&dev(Some(11.2)), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G06, Some(id))]);
    let (w, _) = engine.evaluate(&dev(Some(11.0)), &wedding, &s);
    assert!(w.is_empty());
    let (w, _) = engine.evaluate(&dev(None), &wedding, &s);
    assert!(w.is_empty());

    // G-11: corporate grain > 10, off <= 9; clears when switching away from corporate.
    let grain = |g: u8| GuardInputs {
        grain_amount: Some(g),
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&grain(11), &corporate, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Info, Rule::G11, None)]);
    let (w, s) = engine.evaluate(&grain(10), &corporate, &s);
    assert_eq!(summary(&w), vec![(Severity::Info, Rule::G11, None)]);
    let (w, _) = engine.evaluate(&grain(10), &wedding, &s);
    assert!(w.is_empty());
    let (w, _) = engine.evaluate(&grain(9), &corporate, &s);
    assert!(w.is_empty());

    // G-12: teeth/sclera > 90 (off <= 89.5), iris < 0.9 (off >= 0.91).
    let teeth = |l: f32| GuardInputs {
        faces: vec![feature_face(id, |m| m.teeth_l_star = Some([84.0, l]))],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&teeth(90.5), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G12, Some(id))]);
    let (w, s) = engine.evaluate(&teeth(89.6), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G12, Some(id))]);
    let (w, _) = engine.evaluate(&teeth(89.5), &wedding, &s);
    assert!(w.is_empty());

    let iris = |r: f32| GuardInputs {
        faces: vec![feature_face(id, |m| m.iris_contrast_ratio = Some(r))],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&iris(0.89), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G12, Some(id))]);
    let (w, s) = engine.evaluate(&iris(0.905), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G12, Some(id))]);
    let (w, _) = engine.evaluate(&iris(0.91), &wedding, &s);
    assert!(w.is_empty());

    // G-13: wedding L2 id_drift > 0.025 (off <= 0.023), asym > 2.0 (off <= 1.7), Limited::Identity.
    let drift = |d: f32| GuardInputs {
        faces: vec![liquify_face(id, |m| m.id_drift = d)],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&drift(0.026), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G13, Some(id))]);
    let (w, s) = engine.evaluate(&drift(0.024), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G13, Some(id))]);
    let (w, _) = engine.evaluate(&drift(0.023), &wedding, &s);
    assert!(w.is_empty());

    let asym = |a: f32| GuardInputs {
        faces: vec![liquify_face(id, |m| m.asym_pct = a)],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&asym(2.1), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G13, Some(id))]);
    let (w, s) = engine.evaluate(&asym(1.8), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G13, Some(id))]);
    let (w, _) = engine.evaluate(&asym(1.7), &wedding, &s);
    assert!(w.is_empty());

    let limited = GuardInputs {
        faces: vec![liquify_face(id, |m| m.limited = vec![Limited::Identity])],
        ..empty_inputs()
    };
    let (w, s) = engine.evaluate(&limited, &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G13, Some(id))]);
    let (w, _) = engine.evaluate(&drift(0.0), &wedding, &s);
    assert!(w.is_empty());
}

// TC-UNIT-GRD-001 (G-09 once-per-session & dismiss semantics)
#[test]
fn g09_fires_once_per_session_and_dismiss_reappears_only_on_escalation_or_new_rule() {
    let engine = DefaultGuardrailEngine;
    let beauty_ad = ctx("beauty_ad");
    let id = "00000000000000a1";

    let over = GuardInputs {
        faces: vec![liquify_face(id, |m| m.eye_pct = [6.0, 0.0, 6.0])],
        ..empty_inputs()
    };
    let under = GuardInputs {
        faces: vec![liquify_face(id, |m| m.eye_pct = [2.0, 0.0, 2.0])],
        ..empty_inputs()
    };

    // First crossing: G-09 fires and stays visible while continuously active (e.g. during drag).
    let (w, s) = engine.evaluate(&over, &beauty_ad, &GuardState::default());
    assert!(w.iter().any(|x| x.rule == Rule::G09));
    assert!(s.seen_g09);
    let (w, s) = engine.evaluate(&over, &beauty_ad, &s);
    assert!(w.iter().any(|x| x.rule == Rule::G09));
    // Once condition clears, G-09 does not fire a second time in the same session.
    let (w, s) = engine.evaluate(&under, &beauty_ad, &s);
    assert!(w.iter().all(|x| x.rule != Rule::G09));
    assert!(s.seen_g09);
    let (w, _) = engine.evaluate(&over, &beauty_ad, &s);
    assert!(w.iter().all(|x| x.rule != Rule::G09));

    // Dismiss G-01 yellow: stays hidden while still yellow, G-02 red still shows (AC-R06-11).
    let wedding = ctx("wedding");
    let skin_trs = |trs: f32| GuardInputs {
        faces: vec![skin_face(id, |m| m.trs = trs)],
        ..empty_inputs()
    };
    let (w, mut s) = engine.evaluate(&skin_trs(0.45), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G01, Some(id))]);
    assert_eq!(
        dismiss_active(&mut s, Rule::G01, Some(id)),
        Some(Severity::Yellow)
    );

    let (w, s) = engine.evaluate(&skin_trs(0.30), &wedding, &s);
    assert!(w.is_empty());
    let (w, _) = engine.evaluate(&skin_trs(0.14), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G02, Some(id))]);

    // Dismiss G-03 yellow: hidden at yellow, reappears when escalating to red (AC-R06-11).
    let eye = |v: f32| GuardInputs {
        faces: vec![liquify_face(id, |m| m.eye_pct = [v, 0.0, v])],
        ..empty_inputs()
    };
    let (_, mut s) = engine.evaluate(&eye(6.0), &wedding, &GuardState::default());
    record_dismiss(&mut s, Rule::G03, Some(id.to_owned()), Severity::Yellow);
    let (w, s) = engine.evaluate(&eye(9.0), &wedding, &s);
    assert!(w.is_empty());
    let (w, _) = engine.evaluate(&eye(12.5), &wedding, &s);
    assert_eq!(summary(&w), vec![(Severity::Red, Rule::G03, Some(id))]);

    // Fresh session (GuardState::default()) shows G-03 yellow again.
    let (w, _) = engine.evaluate(&eye(6.0), &wedding, &GuardState::default());
    assert_eq!(summary(&w), vec![(Severity::Yellow, Rule::G03, Some(id))]);
}

// TC-UNIT-GRD-010
#[test]
fn plastic_score_and_four_meter_bars_match_contract() {
    let engine = DefaultGuardrailEngine;
    let wedding = ctx("wedding");
    let corporate = ctx("corporate");
    let id = "00000000000000a1";

    // AC-R06-14: TRS reliable 0.4, entropy_ratio 0.6, chroma_var_ratio 0.5 -> plastic = 0.525.
    let f = FaceInputs {
        face_id: id.to_owned(),
        skin: Some(SkinMetrics {
            trs: 0.4,
            trs_reliable: true,
            entropy_ratio: 0.6,
            chroma_var_ratio: 0.5,
            smoothing_pct: 35,
            level_effective: 2,
            mean_dlab: [4.0, 0.0, 0.0],
            face_neck_de: Some([1.0, 3.6]),
            ..SkinMetrics::default()
        }),
        features: Some(FeatureMetrics {
            teeth_l_star: Some([80.0, 81.0]),
            sclera_l_star: None,
            ..FeatureMetrics::default()
        }),
        liquify: Some(LiquifyMetrics {
            eye_pct: [4.5, 0.0, 4.5], // 4.5 / 5.0 = 0.9
            disp_max_pct: 2.0,        // 2.0 / 4.0 = 0.5
            jaw_pct: -2.0,            // 2.0 / 4.0 = 0.5
            ..LiquifyMetrics::default()
        }),
        skin_line_dev_deg: Some(6.0), // 6.0 / 12.0 = 0.5
    };

    let (bars, plastic) = engine.meter(&f, &wedding);
    let plastic = plastic.unwrap();
    assert!((plastic - 0.525).abs() < 1e-6, "got {plastic}");

    // Skin: max(0.495 / 0.4 = 1.2375, 35 / 45.5 = 0.769) = 1.2375 -> Overdone.
    let skin_bar = bars.skin.unwrap();
    assert!((skin_bar - (0.495 / 0.4)).abs() < 1e-5, "got {skin_bar}");
    assert_eq!(MeterZone::from_ratio(bars.skin), MeterZone::Overdone);
    assert_eq!(
        MeterZone::from_ratio(bars.skin).i18n_key(),
        "common.guard.meter.overdone"
    );

    // Shape: max(4.5/5, 2/4, 2/4) = 0.9 -> Borderline.
    let shape_bar = bars.shape.unwrap();
    assert!((shape_bar - 0.9).abs() < 1e-6, "got {shape_bar}");
    assert_eq!(MeterZone::from_ratio(bars.shape), MeterZone::Borderline);
    assert_eq!(
        MeterZone::from_ratio(bars.shape).i18n_key(),
        "common.guard.meter.borderline"
    );

    // Color: max(4/8 = 0.5, 3.6/4 = 0.9, 6/12 = 0.5) = 0.9 -> Borderline.
    // In corporate (T_L = 4): max(4/4 = 1.0, 0.9, 0.5) = 1.0 -> Borderline.
    let color_bar = bars.color.unwrap();
    assert!((color_bar - 0.9).abs() < 1e-6, "got {color_bar}");
    let (corp_bars, _) = engine.meter(&f, &corporate);
    assert!((corp_bars.color.unwrap() - 1.0).abs() < 1e-6);
    assert_eq!(
        MeterZone::from_ratio(corp_bars.color),
        MeterZone::Borderline
    );

    // Features: teeth 81 / 90 = 0.9 (sclera missing -> skipped).
    let feat_bar = bars.features.unwrap();
    assert!((feat_bar - 0.9).abs() < 1e-6, "got {feat_bar}");
    assert_eq!(MeterZone::from_ratio(bars.features), MeterZone::Borderline);

    // Natural zone (< 0.8) and Unavailable (None).
    assert_eq!(MeterZone::from_ratio(Some(0.79)), MeterZone::Natural);
    assert_eq!(
        MeterZone::from_ratio(Some(0.79)).i18n_key(),
        "common.guard.meter.natural"
    );
    assert_eq!(MeterZone::from_ratio(None), MeterZone::Unavailable);
    assert_eq!(
        MeterZone::from_ratio(None).i18n_key(),
        "common.guard.meter.unavailable"
    );
}

// TC-UNIT-GRD-010
#[test]
fn meter_handles_unreliable_trs_zero_trs_missing_metrics_and_effective_level() {
    let engine = DefaultGuardrailEngine;
    let wedding = ctx("wedding");
    let id = "00000000000000a1";

    // Unreliable TRS: renormalize entropy & chroma_var weights (0.5 each), drop TRS from skin bar.
    let unreliable = FaceInputs {
        skin: Some(SkinMetrics {
            trs: 0.0,
            trs_reliable: false,
            entropy_ratio: 0.6,
            chroma_var_ratio: 0.4,
            smoothing_pct: 20,
            ..SkinMetrics::default()
        }),
        ..face(id)
    };
    let (u_bars, u_plastic) = engine.meter(&unreliable, &wedding);
    assert!((u_plastic.unwrap() - 0.5).abs() < 1e-6);
    assert!((u_bars.skin.unwrap() - (20.0 / 45.5)).abs() < 1e-5);
    assert_eq!(u_bars.shape, None);
    assert_eq!(u_bars.features, None);

    // Reliable TRS == 0 produces a finite overdone ratio (never inf/NaN).
    let zero_trs = skin_face(id, |m| {
        m.trs = 0.0;
        m.trs_reliable = true;
    });
    let (z_bars, _) = engine.meter(&zero_trs, &wedding);
    let z_skin = z_bars.skin.unwrap();
    assert!(z_skin.is_finite() && z_skin > 1.0, "got {z_skin}");
    assert_eq!(MeterZone::from_ratio(z_bars.skin), MeterZone::Overdone);

    // Plastic clamps to [0, 1].
    let extreme_low = SkinMetrics {
        trs: 1.5,
        trs_reliable: true,
        entropy_ratio: 1.5,
        chroma_var_ratio: 1.5,
        ..SkinMetrics::default()
    };
    assert_eq!(plastic_score(&extreme_low), 0.0);
    let extreme_high = SkinMetrics {
        trs: -0.5,
        trs_reliable: true,
        entropy_ratio: -0.5,
        chroma_var_ratio: -0.5,
        ..SkinMetrics::default()
    };
    assert_eq!(plastic_score(&extreme_high), 1.0);

    // Missing all metrics -> all bars None, plastic None.
    let (empty_bars, empty_plastic) = engine.meter(&face(id), &wedding);
    assert_eq!(
        (
            empty_bars.skin,
            empty_bars.shape,
            empty_bars.color,
            empty_bars.features,
            empty_plastic
        ),
        (None, None, None, None, None)
    );

    // effective_level: max level_effective across faces, 0 if none.
    assert_eq!(effective_level(&empty_inputs()), 0);
    let multi = GuardInputs {
        faces: vec![
            skin_face("00000000000000a1", |m| m.level_effective = 1),
            skin_face("00000000000000a2", |m| m.level_effective = 3),
            face("00000000000000a3"),
        ],
        ..empty_inputs()
    };
    assert_eq!(effective_level(&multi), 3);
}
