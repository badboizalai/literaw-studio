//! Guardrail action proposals (SPEC-R06 §4).
#![allow(clippy::unwrap_used)]

use std::cell::Cell;

use literaw_retouch::features::FeatureMetrics;
use literaw_retouch::guard::{
    Action, ActionMeasurements, DefaultGuardrailEngine, FaceInputs, GuardInputs, GuardState,
    GuardrailEngine, ResolvedContext, Rule, Warning, plan_action, resolve,
};
use literaw_retouch::liquify::LiquifyMetrics;
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::json;

const FACE: &str = "0000000000000001";

fn wedding() -> ResolvedContext {
    resolve(
        "wedding",
        Some(&json!({
            "retouch_level_default": 2,
            "default_smoothing_pct": 35,
            "liquify_max_pct": {"face": 4, "eye": 5, "body": 3},
            "grain_level": 1,
            "max_delta_L": 8
        })),
        None,
    )
    .context
}

fn face() -> FaceInputs {
    FaceInputs {
        face_id: FACE.into(),
        skin: None,
        features: None,
        liquify: None,
        skin_line_dev_deg: None,
    }
}

fn warning(rule: Rule, face: FaceInputs) -> Warning {
    DefaultGuardrailEngine
        .evaluate(
            &GuardInputs {
                faces: vec![face],
                grain_amount: None,
                image_line_bend_count: None,
                batch: None,
            },
            &wedding(),
            &GuardState::default(),
        )
        .0
        .into_iter()
        .find(|warning| warning.rule == rule)
        .unwrap()
}

fn layer(kind: &str, params: &serde_json::Value) -> serde_json::Value {
    json!({"id": "r1", "type": kind, "face_ref": {"faceId": FACE, "bboxNorm": [0.1, 0.1, 0.5, 0.5]}, "params": params})
}

// TC-INT-GRD-002 — G-05 measures actual candidates and keeps the largest passing amount.
#[test]
fn g05_reduces_only_tone_with_at_most_eight_samples() {
    let ctx = wedding();
    let observed = warning(
        Rule::G05,
        FaceInputs {
            skin: Some(SkinMetrics {
                mean_dlab: [10.0, 0.0, 0.0],
                ..Default::default()
            }),
            ..face()
        },
    );
    let mut tone = layer(
        "skin_tone",
        &json!({"amount": 100, "preset": "warm_white", "apply_to": "face_only"}),
    );
    tone["ai"] = json!({"task": "face_parts"});
    let layers = [tone];
    let calls = Cell::new(0);
    let measure = |_: &str, candidate: &[serde_json::Value]| {
        calls.set(calls.get() + 1);
        let amount = u8::try_from(candidate[0]["params"]["amount"].as_u64().unwrap()).unwrap();
        Some(FaceInputs {
            skin: Some(SkinMetrics {
                mean_dlab: [f32::from(amount) / 10.0, 0.0, 0.0],
                ..Default::default()
            }),
            ..face()
        })
    };
    let plan = plan_action(
        &layers,
        &observed,
        Action::ReduceToLimit,
        &ctx,
        &ActionMeasurements {
            face: Some(&measure),
            ..Default::default()
        },
    )
    .unwrap();
    let target = ctx.max_delta_l - 0.5;
    let reduced = u8::try_from(plan.layers[0]["params"]["amount"].as_u64().unwrap()).unwrap();
    assert!(f32::from(reduced) / 10.0 <= target && f32::from(reduced + 1) / 10.0 > target);
    assert_eq!(plan.diff.len(), 1);
    assert!(calls.get() <= 8);

    let no_passing_sample = |_: &str, _: &[serde_json::Value]| {
        Some(FaceInputs {
            skin: Some(SkinMetrics {
                mean_dlab: [10.0, 0.0, 0.0],
                ..Default::default()
            }),
            ..face()
        })
    };
    assert!(
        plan_action(
            &layers,
            &observed,
            Action::ReduceToLimit,
            &ctx,
            &ActionMeasurements {
                face: Some(&no_passing_sample),
                ..Default::default()
            }
        )
        .is_none()
    );
}

// TC-INT-GRD-002 — G-12 tests the triggering feature without weakening unrelated sliders.
#[test]
fn g12_reduces_brighten_until_sclera_and_iris_fit() {
    let ctx = wedding();
    let observed = warning(
        Rule::G12,
        FaceInputs {
            features: Some(FeatureMetrics {
                sclera_l_star: Some([75.0, 95.0]),
                iris_contrast_ratio: Some(0.8),
                ..Default::default()
            }),
            ..face()
        },
    );
    let layers = [layer(
        "eye_enhance",
        &json!({"brighten": 100, "vessel": 30, "detail": 40}),
    )];
    let calls = Cell::new(0);
    let measure = |_: &str, candidate: &[serde_json::Value]| {
        calls.set(calls.get() + 1);
        let strength =
            f32::from(u8::try_from(candidate[0]["params"]["brighten"].as_u64().unwrap()).unwrap());
        Some(FaceInputs {
            features: Some(FeatureMetrics {
                sclera_l_star: Some([75.0, 75.0 + strength * 0.2]),
                iris_contrast_ratio: Some(1.0 - strength * 0.002),
                ..Default::default()
            }),
            ..face()
        })
    };
    let plan = plan_action(
        &layers,
        &observed,
        Action::ReduceToLimit,
        &ctx,
        &ActionMeasurements {
            face: Some(&measure),
            ..Default::default()
        },
    )
    .unwrap();
    let reduced = plan.layers[0]["params"]["brighten"].as_u64().unwrap();
    assert!((49..=50).contains(&reduced));
    assert_eq!(plan.layers[0]["params"]["detail"], 40);
    assert_eq!(plan.layers[0]["params"]["vessel"], 30);
    assert_eq!(plan.diff.len(), 1);
    assert!(calls.get() <= 8);
}

// TC-INT-GRD-002 — a red G-03 uses the yellow activation limit when reducing.
#[test]
fn g03_scale_and_g08_line_protection_preserve_other_faces() {
    let ctx = wedding();
    let measure = |_: &str, params: &literaw_retouch::liquify::LiquifyFaceParams| {
        let eye_pct = f32::from(params.eye_size) * 0.15;
        LiquifyMetrics {
            eye_pct: [eye_pct; 3],
            line_bend_count: 1,
            lambda_eff: 1.0,
            ..Default::default()
        }
    };
    let observed_face = FaceInputs {
        liquify: Some(LiquifyMetrics {
            eye_pct: [15.0; 3],
            line_bend_count: 1,
            ..Default::default()
        }),
        ..face()
    };
    let g03 = warning(Rule::G03, observed_face.clone());
    let g08 = warning(Rule::G08, observed_face);
    let mut primary = layer(
        "liquify_face",
        &serde_json::to_value(literaw_retouch::liquify::LiquifyFaceParams::default()).unwrap(),
    );
    primary["params"]["eye_size"] = json!(100);
    primary["params"]["protect_lines"] = json!(false);
    let mut other = primary.clone();
    other["face_ref"]["faceId"] = json!("0000000000000002");
    let layers = [primary, other];
    let plan = plan_action(
        &layers,
        &g03,
        Action::ReduceToLimit,
        &ctx,
        &ActionMeasurements {
            liquify: Some(&measure),
            ..Default::default()
        },
    )
    .unwrap();
    assert!((1..=33).contains(&plan.layers[0]["params"]["eye_size"].as_i64().unwrap()));
    assert_eq!(plan.layers[1], layers[1]);

    // G-08 is image-wide. Its measurement identifies the face contributing the bent line.
    let plan = plan_action(
        &layers,
        &g08,
        Action::ProtectLines,
        &ctx,
        &ActionMeasurements {
            observed: &[FaceInputs {
                liquify: Some(LiquifyMetrics {
                    line_bend_count: 1,
                    ..Default::default()
                }),
                ..face()
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(plan.layers[0]["params"]["protect_lines"], true);
    assert_eq!(plan.layers[1], layers[1]);
}

// TC-INT-GRD-002 — the preview for a saved legacy layer shows its stored texture.
#[test]
fn restore_texture_updates_legacy_alias_without_touching_mask() {
    let observed = warning(
        Rule::G01,
        FaceInputs {
            skin: Some(SkinMetrics {
                smoothing_pct: 62,
                ..Default::default()
            }),
            ..face()
        },
    );
    let mut skin = layer("skin_smooth", &json!({"smooth": 62, "tex_keep": 95}));
    skin["algo"] = json!("light");
    skin["mask"] = json!({"ref": "m1"});
    let plan = plan_action(
        &[skin],
        &observed,
        Action::RestoreTexture,
        &wedding(),
        &ActionMeasurements::default(),
    )
    .unwrap();
    assert_eq!(plan.diff.len(), 1);
    assert_eq!(plan.diff[0].path, "/retouch/layers/0/params/tex_keep");
    assert_eq!(plan.diff[0].from, 95);
    assert_eq!(plan.diff[0].to, 100);
    assert_eq!(plan.layers[0]["mask"]["ref"], "m1");
}
