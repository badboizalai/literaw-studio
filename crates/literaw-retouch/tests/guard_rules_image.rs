//! Image/batch rules G-07..G-11 and feature/identity rules G-12..G-13
//! (SPEC-R06 `guardrail-rules.md` §2).

#![allow(clippy::float_cmp, clippy::unwrap_used)] // exact contract values; test code

use literaw_retouch::{
    features::FeatureMetrics,
    guard::{
        Action, BatchEvent, FaceInputs, GuardInputs, ResolvedContext, Rule, Severity, Warning,
        feature_identity_rules, image_rules, resolve,
    },
    liquify::{Limited, LiquifyMetrics},
    skin::metrics::SkinMetrics,
};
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

fn inputs() -> GuardInputs {
    GuardInputs {
        faces: Vec::new(),
        grain_amount: None,
        image_line_bend_count: None,
        batch: None,
    }
}

fn skin_level(id: &str, level: u8) -> FaceInputs {
    FaceInputs {
        skin: Some(SkinMetrics {
            level_effective: level,
            ..SkinMetrics::default()
        }),
        ..face(id)
    }
}

fn liquify(id: &str, edit: impl FnOnce(&mut LiquifyMetrics)) -> FaceInputs {
    let mut metrics = LiquifyMetrics::default();
    edit(&mut metrics);
    FaceInputs {
        liquify: Some(metrics),
        ..face(id)
    }
}

fn features(edit: impl FnOnce(&mut FeatureMetrics)) -> FaceInputs {
    let mut metrics = FeatureMetrics::default();
    edit(&mut metrics);
    FaceInputs {
        features: Some(metrics),
        ..face("00000000000000a1")
    }
}

fn fired_image(inp: &GuardInputs, ctx: &ResolvedContext) -> Vec<(Rule, Severity)> {
    image_rules(inp, ctx)
        .iter()
        .map(|w| (w.rule, w.severity))
        .collect()
}

fn only_image(inp: &GuardInputs, ctx: &ResolvedContext) -> Warning {
    let mut warnings = image_rules(inp, ctx);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    warnings.remove(0)
}

fn fired_extra(f: &FaceInputs, ctx: &ResolvedContext) -> Vec<(Rule, Severity)> {
    feature_identity_rules(f, ctx)
        .iter()
        .map(|w| (w.rule, w.severity))
        .collect()
}

fn only_extra(f: &FaceInputs, ctx: &ResolvedContext) -> Warning {
    let mut warnings = feature_identity_rules(f, ctx);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    warnings.remove(0)
}

// TC-UNIT-GRD-005
#[test]
fn g07_corporate_level_and_active_liquify() {
    let corporate = ctx("corporate");
    let wedding = ctx("wedding");
    let g07 = &[(Rule::G07, Severity::Yellow)][..];

    // Level 1 does not trigger; level 2 triggers in corporate only.
    let l1 = GuardInputs {
        faces: vec![skin_level("00000000000000a1", 1)],
        ..inputs()
    };
    assert_eq!(fired_image(&l1, &corporate), []);

    let l2 = GuardInputs {
        faces: vec![skin_level("00000000000000a1", 2)],
        ..inputs()
    };
    let w = only_image(&l2, &corporate);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G07, Severity::Yellow, None)
    );
    assert_eq!(w.message_key, "common.warning.guard_g07");
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("level_effective", 2.0, 2.0)
    );
    assert_eq!(w.actions, [Action::Natural, Action::Why, Action::Dismiss]);
    assert_eq!(fired_image(&l2, &wedding), []);

    // Active liquify > 0.5 % triggers; inactive liquify does not.
    let inactive = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| {
            m.active = false;
            m.disp_max_pct = 2.0;
            m.eye_pct = [2.0, 0.0, 2.0];
        })],
        ..inputs()
    };
    assert_eq!(fired_image(&inactive, &corporate), []);

    let at_bound = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| {
            m.active = true;
            m.disp_max_pct = 0.5;
            m.eye_pct = [0.5, -0.5, 0.5];
        })],
        ..inputs()
    };
    assert_eq!(fired_image(&at_bound, &corporate), []);

    let active_disp = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| {
            m.active = true;
            m.disp_max_pct = 0.6;
        })],
        ..inputs()
    };
    assert_eq!(fired_image(&active_disp, &corporate), g07);

    let active_eye = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| {
            m.active = true;
            m.eye_pct = [0.0, -0.6, 0.6];
        })],
        ..inputs()
    };
    assert_eq!(fired_image(&active_eye, &corporate), g07);

    // Disabled rule does not fire.
    let mut off = corporate;
    off.rules_enabled.insert(Rule::G07, false);
    assert_eq!(fired_image(&l2, &off), []);
}

// TC-UNIT-GRD-005
#[test]
fn g08_line_bend_from_faces_and_image() {
    let wedding = ctx("wedding");

    // Missing liquify and missing image count -> no warning.
    assert_eq!(fired_image(&inputs(), &wedding), []);

    // Face line bend count.
    let face_bend = GuardInputs {
        faces: vec![
            liquify("00000000000000a1", |m| m.line_bend_count = 1),
            liquify("00000000000000a2", |m| m.line_bend_count = 2),
        ],
        ..inputs()
    };
    let w = only_image(&face_bend, &wedding);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G08, Severity::Yellow, None)
    );
    assert_eq!(w.message_key, "common.warning.guard_g08");
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("line_bend_count", 3.0, 0.0)
    );
    assert_eq!(
        w.actions,
        [Action::ProtectLines, Action::Why, Action::Dismiss]
    );

    // Image-only line bend count (missing face LiquifyMetrics).
    let img_bend = GuardInputs {
        faces: vec![face("00000000000000a1")],
        image_line_bend_count: Some(1),
        ..inputs()
    };
    let w = only_image(&img_bend, &wedding);
    assert_eq!((w.rule, w.value), (Rule::G08, 1.0));

    // Sum of face + image.
    let both = GuardInputs {
        image_line_bend_count: Some(4),
        ..face_bend
    };
    assert_eq!(only_image(&both, &wedding).value, 7.0);

    // Zero counts do not fire.
    let zero = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| m.line_bend_count = 0)],
        image_line_bend_count: Some(0),
        ..inputs()
    };
    assert_eq!(fired_image(&zero, &wedding), []);
}

// TC-UNIT-GRD-005
#[test]
fn g09_beauty_ad_and_fashion_once_per_image() {
    let beauty_ad = ctx("beauty_ad");
    let fashion = ctx("fashion");
    let wedding = ctx("wedding");

    // Multiple faces over threshold still produce exactly one G-09 warning per image.
    let multi = GuardInputs {
        faces: vec![
            liquify("00000000000000a1", |m| m.eye_pct = [6.0, 0.0, 6.0]),
            liquify("00000000000000a2", |m| m.disp_max_pct = 4.0),
        ],
        ..inputs()
    };
    let w = only_image(&multi, &beauty_ad);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G09, Severity::Info, None)
    );
    assert_eq!(w.message_key, "common.warning.guard_g09");
    assert_eq!(w.actions, [Action::Why, Action::Dismiss]);
    assert_eq!(fired_image(&multi, &fashion), [(Rule::G09, Severity::Info)]);
    assert_eq!(fired_image(&multi, &wedding), []);

    // Exact boundary values do not fire; just above each bound fires.
    let at_bounds = GuardInputs {
        faces: vec![liquify("00000000000000a1", |m| {
            m.eye_pct = [5.0, -5.0, 5.0];
            m.jaw_pct = -4.0;
            m.nose_width_pct = 5.0;
            m.mouth_pct = -5.0;
            m.disp_max_pct = 3.0;
        })],
        ..inputs()
    };
    assert_eq!(fired_image(&at_bounds, &beauty_ad), []);

    for edit in [
        (|m: &mut LiquifyMetrics| m.eye_pct = [0.0, -5.1, 5.1]) as fn(&mut LiquifyMetrics),
        |m| m.jaw_pct = -4.1,
        |m| m.nose_width_pct = 5.1,
        |m| m.mouth_pct = -5.1,
        |m| m.disp_max_pct = 3.1,
    ] {
        let inp = GuardInputs {
            faces: vec![liquify("00000000000000a1", edit)],
            ..inputs()
        };
        assert_eq!(fired_image(&inp, &fashion), [(Rule::G09, Severity::Info)]);
    }
}

// TC-UNIT-GRD-005
#[test]
fn g10_batch_graduation_sync_threshold_and_override() {
    let graduation = ctx("graduation");
    let batch = |n: u32| GuardInputs {
        batch: Some(BatchEvent {
            qualifying_images: n,
        }),
        ..inputs()
    };

    assert_eq!(fired_image(&inputs(), &graduation), []);
    assert_eq!(fired_image(&batch(9), &graduation), []);

    let w = only_image(&batch(10), &graduation);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G10, Severity::Info, None)
    );
    assert_eq!(w.message_key, "common.warning.guard_g10");
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("qualifying_images", 10.0, 10.0)
    );
    // Batch event warning is not a session-dismissible warning.
    assert_eq!(w.actions, [Action::Why]);

    assert_eq!(
        fired_image(&batch(12), &graduation),
        [(Rule::G10, Severity::Info)]
    );

    let mut custom = graduation;
    custom.overrides.insert("G10.min_images".to_owned(), 5.0);
    assert_eq!(fired_image(&batch(4), &custom), []);
    assert_eq!(
        fired_image(&batch(5), &custom),
        [(Rule::G10, Severity::Info)]
    );

    // Disabled in `none` context by default.
    assert_eq!(fired_image(&batch(12), &ctx("none")), []);
}

// TC-UNIT-GRD-005
#[test]
fn g11_corporate_grain_threshold_and_override() {
    let corporate = ctx("corporate");
    let wedding = ctx("wedding");
    let grain = |amount: Option<u8>| GuardInputs {
        grain_amount: amount,
        ..inputs()
    };

    assert_eq!(fired_image(&grain(None), &corporate), []);
    assert_eq!(fired_image(&grain(Some(10)), &corporate), []);
    assert_eq!(fired_image(&grain(Some(11)), &wedding), []);

    let w = only_image(&grain(Some(11)), &corporate);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G11, Severity::Info, None)
    );
    assert_eq!(w.message_key, "common.warning.guard_g11");
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("grain_amount", 11.0, 10.0)
    );
    assert_eq!(w.actions, [Action::Why, Action::Dismiss]);

    let mut custom = corporate;
    custom.overrides.insert("G11.grain_amount".to_owned(), 15.0);
    assert_eq!(fired_image(&grain(Some(15)), &custom), []);
    assert_eq!(
        fired_image(&grain(Some(16)), &custom),
        [(Rule::G11, Severity::Info)]
    );
}

// TC-UNIT-GRD-006
#[test]
fn g12_feature_bounds_and_missing_metrics() {
    let wedding = ctx("wedding");
    let g12 = &[(Rule::G12, Severity::Yellow)][..];

    // Missing FeatureMetrics or all Option fields None -> no warning.
    assert_eq!(fired_extra(&face("00000000000000a1"), &wedding), []);
    assert_eq!(fired_extra(&features(|_| {}), &wedding), []);

    // Exact bounds do not trigger.
    let at_bounds = features(|m| {
        m.teeth_l_star = Some([85.0, 90.0]);
        m.sclera_l_star = Some([86.0, 90.0]);
        m.iris_contrast_ratio = Some(0.9);
    });
    assert_eq!(fired_extra(&at_bounds, &wedding), []);

    // Teeth L* after > 90 (sclera/iris missing -> skipped, still fires on teeth).
    let w = only_extra(&features(|m| m.teeth_l_star = Some([85.0, 90.5])), &wedding);
    assert_eq!(
        (w.rule, w.severity, w.face_id.as_deref()),
        (Rule::G12, Severity::Yellow, Some("00000000000000a1"))
    );
    assert_eq!(w.message_key, "common.warning.guard_g12");
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("teeth_l_star", 90.5, 90.0)
    );
    assert_eq!(
        w.actions,
        [
            Action::Natural,
            Action::ReduceToLimit,
            Action::Why,
            Action::Dismiss
        ]
    );

    // Sclera L* after > 90.
    let w = only_extra(
        &features(|m| m.sclera_l_star = Some([86.0, 90.1])),
        &wedding,
    );
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("sclera_l_star", 90.1, 90.0)
    );

    // Iris contrast ratio < 0.9.
    let w = only_extra(&features(|m| m.iris_contrast_ratio = Some(0.89)), &wedding);
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("iris_contrast_ratio", 0.89, 0.9)
    );

    // Rule disabled.
    let mut off = wedding;
    off.rules_enabled.insert(Rule::G12, false);
    assert_eq!(
        fired_extra(&features(|m| m.teeth_l_star = Some([85.0, 92.0])), &off),
        []
    );
    let _ = g12;
}

// TC-UNIT-GRD-006
#[test]
fn g13_geometry_identity_bounds_and_limited_flag() {
    let g13 = &[(Rule::G13, Severity::Yellow)][..];

    // Missing LiquifyMetrics -> no warning.
    assert_eq!(fired_extra(&face("00000000000000a1"), &ctx("wedding")), []);

    // id_drift limits by L_ref: level 1 -> 0.015, level 2 -> 0.025, level 3 -> 0.035.
    for (id, limit) in [
        ("corporate", 0.015),
        ("wedding", 0.025),
        ("beauty_ad", 0.035),
    ] {
        let context = ctx(id);
        let safe = liquify("00000000000000a1", |m| m.id_drift = limit);
        assert_eq!(fired_extra(&safe, &context), [], "{id}");
        let over = liquify("00000000000000a1", |m| m.id_drift = limit + 0.001);
        let w = only_extra(&over, &context);
        assert_eq!(
            (w.rule, w.severity, w.face_id.as_deref()),
            (Rule::G13, Severity::Yellow, Some("00000000000000a1"))
        );
        assert_eq!(w.message_key, "common.warning.guard_g13");
        assert_eq!(w.metric, "id_drift");
        assert!((w.threshold - limit).abs() < 1e-6);
        assert_eq!(
            w.actions,
            [
                Action::Natural,
                Action::ReduceToLimit,
                Action::Why,
                Action::Dismiss
            ]
        );
    }

    // `none` context uses max(1, skin.level_effective) for L_ref.
    let none = ctx("none");
    for (level, limit) in [(0, 0.015), (1, 0.015), (2, 0.025), (3, 0.035)] {
        let mut f = liquify("00000000000000a1", |m| m.id_drift = limit + 0.001);
        f.skin = Some(SkinMetrics {
            level_effective: level,
            ..SkinMetrics::default()
        });
        assert_eq!(fired_extra(&f, &none), g13, "level {level}");
        f.liquify.as_mut().unwrap().id_drift = limit;
        assert_eq!(fired_extra(&f, &none), [], "level {level}");
    }

    // Asymmetry > 2 %.
    let wedding = ctx("wedding");
    assert_eq!(
        fired_extra(&liquify("00000000000000a1", |m| m.asym_pct = 2.0), &wedding),
        []
    );
    let w = only_extra(&liquify("00000000000000a1", |m| m.asym_pct = 2.1), &wedding);
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("asym_pct", 2.1, 2.0)
    );

    // Limited::Identity triggers G-13; Limited::Fold alone does not.
    assert_eq!(
        fired_extra(
            &liquify("00000000000000a1", |m| m.limited = vec![Limited::Fold]),
            &wedding
        ),
        []
    );
    let w = only_extra(
        &liquify("00000000000000a1", |m| m.limited = vec![Limited::Identity]),
        &wedding,
    );
    assert_eq!(
        (w.metric.as_str(), w.rule, w.severity),
        ("limited", Rule::G13, Severity::Yellow)
    );

    // v1 G-13 is geometry-only: embed_sim does not trigger G-13.
    let low_embed = liquify("00000000000000a1", |m| m.embed_sim = Some(0.1));
    assert_eq!(fired_extra(&low_embed, &wedding), []);
}
