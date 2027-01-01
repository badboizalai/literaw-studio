//! Face rules G-01..G-06 and the vectorscope skin line (SPEC-R06 `guardrail-rules.md` §2, §5).

#![allow(clippy::float_cmp, clippy::unwrap_used)] // exact contract values; test code

use literaw_retouch::{
    guard::{
        Action, FaceInputs, MessageParam, ResolvedContext, Rule, Severity, Warning, face_rules,
        resolve, skin_line_dev_deg,
    },
    liquify::LiquifyMetrics,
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

fn face() -> FaceInputs {
    FaceInputs {
        face_id: "00000000000000a1".to_owned(),
        skin: None,
        features: None,
        liquify: None,
        skin_line_dev_deg: None,
    }
}

fn skin(edit: impl FnOnce(&mut SkinMetrics)) -> FaceInputs {
    let mut metrics = SkinMetrics {
        trs: 0.8,
        trs_reliable: true,
        ..SkinMetrics::default()
    };
    edit(&mut metrics);
    FaceInputs {
        skin: Some(metrics),
        ..face()
    }
}

fn liquify(edit: impl FnOnce(&mut LiquifyMetrics)) -> FaceInputs {
    let mut metrics = LiquifyMetrics::default();
    edit(&mut metrics);
    FaceInputs {
        liquify: Some(metrics),
        ..face()
    }
}

fn fired(face: &FaceInputs, ctx: &ResolvedContext) -> Vec<(Rule, Severity)> {
    face_rules(face, ctx)
        .iter()
        .map(|w| (w.rule, w.severity))
        .collect()
}

fn only(face: &FaceInputs, ctx: &ResolvedContext) -> Warning {
    let mut warnings = face_rules(face, ctx);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    warnings.remove(0)
}

const G01: &[(Rule, Severity)] = &[(Rule::G01, Severity::Yellow)];
const G02: &[(Rule, Severity)] = &[(Rule::G02, Severity::Red)];

// TC-UNIT-GRD-002
#[test]
fn g01_g02_texture_and_smoothing_bounds() {
    let wedding = ctx("wedding");
    let trs = |v: f32| skin(|m| m.trs = v);
    let smooth = |v: u8| skin(|m| m.smoothing_pct = v);

    assert_eq!(fired(&trs(0.50), &wedding), []);
    assert_eq!(fired(&trs(0.49), &wedding), G01);
    assert_eq!(fired(&trs(0.15), &wedding), G01);
    assert_eq!(fired(&trs(0.14), &wedding), G02);
    assert_eq!(fired(&smooth(45), &wedding), []);
    assert_eq!(fired(&smooth(46), &wedding), G01);

    // An unreliable TRS leaves only the smoothing condition.
    let unreliable = |smoothing| {
        skin(|m| {
            m.trs = 0.1;
            m.trs_reliable = false;
            m.smoothing_pct = smoothing;
        })
    };
    assert_eq!(fired(&unreliable(45), &wedding), []);
    assert_eq!(fired(&unreliable(46), &wedding), G01);

    // No context: 70 %, and the level of the face picks the TRS limit.
    let none = ctx("none");
    assert_eq!(fired(&smooth(70), &none), []);
    assert_eq!(fired(&smooth(71), &none), G01);
    let at_level = |trs, level| {
        skin(|m| {
            m.trs = trs;
            m.level_effective = level;
        })
    };
    for (level, limit) in [(0, 0.675), (1, 0.675), (2, 0.495), (3, 0.36)] {
        assert_eq!(fired(&at_level(limit + 0.001, level), &none), []);
        assert_eq!(fired(&at_level(limit - 0.001, level), &none), G01);
    }
    // With a context the context level wins over the level of the face.
    assert_eq!(fired(&at_level(0.49, 3), &wedding), G01);

    // No default smoothing (street) falls back to 70 %.
    assert_eq!(fired(&smooth(70), &ctx("street")), []);
    assert_eq!(fired(&smooth(71), &ctx("street")), G01);
}

// TC-UNIT-GRD-002
#[test]
fn g01_g02_payload_switches_and_missing_metrics() {
    let mut wedding = ctx("wedding");
    let w = only(
        &skin(|m| {
            m.trs = 0.4;
            m.smoothing_pct = 60;
        }),
        &wedding,
    );
    assert_eq!(w.face_id.as_deref(), Some("00000000000000a1"));
    assert_eq!(w.message_key, "common.warning.guard_g01");
    assert_eq!((w.metric.as_str(), w.value), ("trs", 0.4));
    assert!((w.threshold - 0.495).abs() < 1e-6);
    assert_eq!(
        w.actions,
        [
            Action::Natural,
            Action::RestoreTexture,
            Action::Why,
            Action::Dismiss
        ]
    );
    let w = only(&skin(|m| m.smoothing_pct = 60), &wedding);
    assert_eq!((w.metric.as_str(), w.value), ("smoothing_pct", 60.0));
    assert!((w.threshold - 45.5).abs() < 1e-4);

    assert_eq!(fired(&face(), &wedding), []);

    // G-02 replaces G-01 only when it is on.
    let gone = skin(|m| m.trs = 0.1);
    wedding.rules_enabled.insert(Rule::G02, false);
    assert_eq!(fired(&gone, &wedding), G01);
    wedding.rules_enabled.insert(Rule::G01, false);
    assert_eq!(fired(&gone, &wedding), []);

    let mut wedding = ctx("wedding");
    wedding
        .overrides
        .insert("G01.smoothing_pct".to_owned(), 30.0);
    assert_eq!(fired(&skin(|m| m.smoothing_pct = 30), &wedding), []);
    assert_eq!(fired(&skin(|m| m.smoothing_pct = 31), &wedding), G01);
}

// TC-UNIT-GRD-003
#[test]
fn g03_eye_bounds() {
    let eye = |l: f32, r: f32| liquify(|m| m.eye_pct = [l, r, l.abs().max(r.abs())]);
    let yellow = &[(Rule::G03, Severity::Yellow)][..];
    let red = &[(Rule::G03, Severity::Red)][..];
    let wedding = ctx("wedding");
    assert_eq!(fired(&eye(5.0, 0.0), &wedding), []);
    assert_eq!(fired(&eye(5.1, 0.0), &wedding), yellow);
    assert_eq!(fired(&eye(0.0, -5.1), &wedding), yellow);
    assert_eq!(fired(&eye(12.0, 0.0), &wedding), yellow);
    assert_eq!(fired(&eye(12.1, 0.0), &wedding), red);

    for (value, text, threshold) in [(5.1, 5.1, 5.0), (12.14, 12.1, 12.0)] {
        let w = only(&eye(1.0, -value), &wedding);
        assert_eq!((w.metric.as_str(), w.value), ("eye_pct", value));
        assert_eq!(w.threshold, threshold);
        assert_eq!(w.params["x"], MessageParam::Number(text));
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

    let corporate = ctx("corporate");
    assert_eq!(fired(&eye(0.5, 0.0), &corporate), []);
    assert_eq!(fired(&eye(0.6, 0.0), &corporate), yellow);
    // `none` warns above 5 % although its level cap is 3 %.
    assert_eq!(fired(&eye(5.0, 0.0), &ctx("none")), []);
    assert_eq!(fired(&eye(5.1, 0.0), &ctx("none")), yellow);

    // A profile cap above 10 % does not raise the yellow limit.
    let mut loose = ctx("wedding");
    loose.liquify_max_pct.eye = 15.0;
    assert_eq!(fired(&eye(10.0, 0.0), &loose), []);
    assert_eq!(fired(&eye(10.1, 0.0), &loose), yellow);
    loose.overrides.insert("G03.eye_pct".to_owned(), 8.0);
    assert_eq!(fired(&eye(8.1, 0.0), &loose), yellow);
}

// TC-UNIT-GRD-003
#[test]
fn g04_shape_bounds_and_part() {
    type Set = fn(&mut LiquifyMetrics, f32);
    let wedding = ctx("wedding");
    let cases: [(&str, &str, Set, f32, f32); 4] = [
        ("jaw", "jaw_pct", |m, v| m.jaw_pct = v, 4.0, 8.0),
        (
            "nose",
            "nose_width_pct",
            |m, v| m.nose_width_pct = v,
            5.0,
            10.0,
        ),
        ("mouth", "mouth_pct", |m, v| m.mouth_pct = v, 5.0, 10.0),
        ("face", "disp_max_pct", |m, v| m.disp_max_pct = v, 4.0, 6.0),
    ];
    for (part, metric, set, yellow, red) in cases {
        for sign in [1.0, -1.0] {
            if part == "face" && sign < 0.0 {
                continue; // a length
            }
            let at = |v: f32| liquify(|m| set(m, sign * v));
            assert_eq!(fired(&at(yellow), &wedding), [], "{part}");
            for (value, severity, threshold) in [
                (yellow + 0.1, Severity::Yellow, yellow),
                (red, Severity::Yellow, yellow),
                (red + 0.2, Severity::Red, red),
            ] {
                let w = only(&at(value), &wedding);
                assert_eq!((w.rule, w.severity), (Rule::G04, severity), "{part}");
                assert_eq!((w.metric.as_str(), w.value), (metric, value));
                assert_eq!(w.threshold, threshold);
                assert_eq!(w.params["part"], MessageParam::Text(part.to_owned()));
            }
        }
    }

    let part = |edit: fn(&mut LiquifyMetrics)| match &only(&liquify(edit), &wedding).params["part"]
    {
        MessageParam::Text(part) => part.clone(),
        MessageParam::Number(n) => panic!("{n}"),
    };
    // Highest ratio at the reported level: the yellow ratio of the jaw does not count in red.
    let mixed = |m: &mut LiquifyMetrics| {
        m.jaw_pct = 7.9;
        m.nose_width_pct = 10.5;
    };
    assert_eq!(part(mixed), "nose");
    // Ties go to jaw, nose, mouth, face.
    let tie = |m: &mut LiquifyMetrics| {
        m.mouth_pct = 7.5;
        m.nose_width_pct = -7.5;
        m.disp_max_pct = 6.0;
    };
    assert_eq!(part(tie), "nose");

    // A zero cap means 0.5 %; `none` uses the level cap (level 1: 2 %).
    let disp = |v: f32| liquify(|m| m.disp_max_pct = v);
    for (id, limit) in [("corporate", 0.5), ("none", 2.0)] {
        assert_eq!(fired(&disp(limit), &ctx(id)), []);
        assert_eq!(only(&disp(limit + 0.1), &ctx(id)).threshold, limit);
    }
}

// TC-UNIT-GRD-004
#[test]
fn g05_relative_lightness_and_neck_bounds() {
    let dl = |v: f32| skin(|m| m.mean_dlab[0] = v);
    let neck = |before: f32, after: f32| skin(|m| m.face_neck_de = Some([before, after]));
    let g05 = &[(Rule::G05, Severity::Yellow)][..];
    let (wedding, corporate) = (ctx("wedding"), ctx("corporate"));
    assert_eq!(fired(&dl(8.0), &wedding), []);
    assert_eq!(fired(&dl(8.1), &wedding), g05);
    assert_eq!(fired(&dl(-8.1), &wedding), []);
    assert_eq!(fired(&dl(4.1), &wedding), []);
    assert_eq!(fired(&dl(4.0), &corporate), []);
    assert_eq!(fired(&dl(4.1), &corporate), g05);

    assert_eq!(fired(&neck(4.6, 4.8), &wedding), []);
    assert_eq!(fired(&neck(3.5, 4.2), &wedding), g05);
    assert_eq!(fired(&neck(3.0, 4.0), &wedding), []);

    let w = only(&dl(8.1), &wedding);
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("mean_dlab", 8.1, 8.0)
    );
    let w = only(&neck(3.5, 4.2), &wedding);
    assert_eq!(
        (w.metric.as_str(), w.value, w.threshold),
        ("face_neck_de", 4.2, 4.0)
    );

    let mut tighter = ctx("wedding");
    tighter.overrides.insert("G05.max_delta_l".to_owned(), 3.0);
    assert_eq!(fired(&dl(3.1), &tighter), g05);
}

/// Encoded sRGB colour with the given vectorscope angle, chroma and luma.
fn ycbcr(angle: f32, chroma: f32, y: f32) -> [f32; 3] {
    let (cr, cb) = angle.to_radians().sin_cos();
    let r = y + 1.5748 * chroma * cr;
    let b = y + 1.8556 * chroma * cb;
    [r, (y - 0.2126 * r - 0.0722 * b) / 0.7152, b]
}

// TC-UNIT-GRD-004
#[test]
fn skin_line_deviation_of_known_angles() {
    let dev = |rgb: [f32; 3]| skin_line_dev_deg(&[rgb; 9], &[1.0; 9]);
    for (angle, expected) in [
        (123.0, 0.0),
        (136.0, 13.0),
        (110.0, 13.0),
        (303.0, 180.0),
        (350.0, 133.0),
        (10.0, 113.0),
    ] {
        // Independent of how light the skin is.
        for y in [0.2, 0.5, 0.8] {
            let got = dev(ycbcr(angle, 0.08, y)).unwrap();
            assert!((got - expected).abs() < 0.01, "{angle} at {y}: {got}");
        }
    }
    assert_eq!(dev([0.5; 3]), None);
    assert_eq!(dev(ycbcr(136.0, 0.019, 0.5)), None);
    assert!(dev(ycbcr(136.0, 0.021, 0.5)).is_some());
}

// TC-UNIT-GRD-004
#[test]
fn skin_line_uses_only_unclipped_skin() {
    let (skin, other) = (ycbcr(136.0, 0.1, 0.5), ycbcr(250.0, 0.1, 0.5));
    let rgb = [skin, other, [1.0; 3], [0.0; 3], [f32::NAN; 3], skin];
    let got = skin_line_dev_deg(&rgb, &[1.0, 0.49, 1.0, 1.0, 1.0, 0.5]).unwrap();
    assert!((got - 13.0).abs() < 0.01, "{got}");
    assert_eq!(skin_line_dev_deg(&rgb, &[0.0; 6]), None);
    assert_eq!(skin_line_dev_deg(&[], &[]), None);
}

// TC-UNIT-GRD-004
#[test]
fn g06_skin_line_tone_and_context() {
    let g06 = &[(Rule::G06, Severity::Yellow)][..];
    let at = |dev: Option<f32>, tone: Option<&str>| FaceInputs {
        skin_line_dev_deg: dev,
        ..skin(|m| m.tone_preset = tone.map(str::to_owned))
    };
    let dev = skin_line_dev_deg(&[ycbcr(136.0, 0.1, 0.5)], &[1.0]);
    let wedding = ctx("wedding");
    assert_eq!(fired(&at(dev, Some("keep")), &wedding), g06);
    assert_eq!(fired(&at(dev, None), &wedding), g06);
    assert_eq!(fired(&at(dev, Some("cool_white")), &wedding), []);
    assert_eq!(fired(&at(dev, Some("keep")), &ctx("night_neon")), []);
    assert_eq!(fired(&at(None, Some("keep")), &wedding), []);
    assert_eq!(fired(&at(Some(12.0), None), &wedding), []);

    // Needs no SkinMetrics: a face without skin layers has no tone preset.
    let bare = FaceInputs {
        skin_line_dev_deg: dev,
        ..face()
    };
    let w = only(&bare, &wedding);
    assert_eq!(
        (w.metric.as_str(), w.threshold),
        ("skin_line_dev_deg", 12.0)
    );
    assert_eq!(w.actions, [Action::Why, Action::Dismiss]);

    let mut loose = ctx("wedding");
    loose.overrides.insert("G06.dev_deg".to_owned(), 20.0);
    assert_eq!(fired(&at(dev, None), &loose), []);
}
