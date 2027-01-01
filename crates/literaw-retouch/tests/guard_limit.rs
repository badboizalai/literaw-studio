//! R06 core limit, using the proposals that L01 and U08 pass to the engine.
#![allow(clippy::expect_used)]

use literaw_retouch::blemish::{
    BlemishKind, BlemishLayerParams, BlemishSpot, DarkCircleParams, SpotSource, spot_id,
};
use literaw_retouch::features::{EyeEnhanceParams, TeethWhitenParams};
use literaw_retouch::guard::{
    LimitError, LimitParams, LimitReport, LimitSource, ProposedLayer, ResolvedContext, limit,
    resolve,
};
use literaw_retouch::liquify::{LiquifyFaceParams, LiquifyMetrics};
use literaw_retouch::{skin, tone};
use serde_json::{Value, json};

const FACE_ID: &str = "0123456789abcdef";

fn graduation() -> ResolvedContext {
    let profile = json!({
        "retouch_level_default": 1,
        "default_smoothing_pct": 25,
        "liquify_max_pct": { "face": 3, "eye": 4, "body": 2 },
        "grain_level": 1,
        "max_delta_L": 8
    });
    resolve("graduation", Some(&profile), None).context
}

fn layer(index: usize, params: LimitParams) -> ProposedLayer {
    ProposedLayer {
        index,
        face_id: Some(FACE_ID.into()),
        params,
    }
}

fn changes(report: &LimitReport) -> Vec<(&str, i32, i32, &str)> {
    report
        .items
        .iter()
        .map(|item| {
            assert_eq!(item.face_id.as_deref(), Some(FACE_ID));
            (
                item.path.as_str(),
                item.requested,
                item.applied,
                item.reason_key.as_str(),
            )
        })
        .collect()
}

// TC-INT-GRD-004: L01 level-3 retouch_recipe after Amount 80, targeting graduation.
#[test]
fn preset_caps_expanded_recipe_after_amount_without_raising_low_values() {
    let preset: Value = serde_json::from_str(include_str!(
        "../../literaw-preset/tests/fixtures/valid/v20_retouch_recipe_level3.literaw-preset.json"
    ))
    .expect("L01 fixture");
    let recipe = &preset["retouch_recipe"];
    let level = serde_json::from_value(recipe["level"].clone()).expect("recipe level");
    let skin_tone = serde_json::from_value(recipe["skin_tone"].clone()).expect("recipe tone");
    let amount: u16 = serde_json::from_value(preset["amount_default"].clone()).expect("Amount");
    let scale = |v: u8| u8::try_from(u16::from(v) * amount.min(100) / 100).expect("percentage");

    let mut smooth = skin::level_defaults(level, None).expect("recipe smoothing");
    smooth.amount = scale(smooth.amount);
    smooth.dnb = 0;
    let mut tone = tone::level_defaults(level, None, Some(skin_tone))
        .tone
        .expect("recipe tone layer");
    tone.amount =
        scale(serde_json::from_value(recipe["skin_tone_amount"].clone()).expect("tone strength"));
    let (applied, report) = limit(
        LimitSource::Preset,
        vec![
            layer(2, LimitParams::SkinSmooth(smooth.clone())),
            layer(5, LimitParams::Tone(tone::ToneLayer::Tone(tone.clone()))),
        ],
        &graduation(),
        None,
    )
    .expect("typed preset proposal");

    assert_eq!(report.source, LimitSource::Preset);
    assert_eq!(
        changes(&report),
        [
            (
                "/retouch/layers/2/params/amount",
                40,
                20,
                "common.guard.limit.reason_level_cap"
            ),
            (
                "/retouch/layers/5/params/amount",
                80,
                0,
                "common.guard.limit.reason_level_cap"
            ),
        ]
    );
    smooth.amount = 20;
    tone.amount = 0;
    assert_eq!(
        applied,
        [
            layer(2, LimitParams::SkinSmooth(smooth)),
            layer(5, LimitParams::Tone(tone::ToneLayer::Tone(tone))),
        ]
    );
}

// TC-INT-GRD-004: already-confirmed one-face sync; R05 sees the destination measurements.
#[test]
fn confirmed_sync_uses_destination_caps_and_reports_each_changed_slider() {
    let smooth = skin::level_defaults(3, None).expect("level 3");
    let liquify = LiquifyFaceParams {
        eye_size: 60,
        nose_width: -12,
        protect_lines: false,
        ..LiquifyFaceParams::default()
    };
    let measure = |face_id: &str, p: &LiquifyFaceParams| {
        assert_eq!(face_id, FACE_ID);
        let eye = f32::from(p.eye_size) * 0.15;
        let nose = f32::from(p.nose_width) * 0.12;
        LiquifyMetrics {
            eye_pct: [eye, eye, eye.abs()],
            nose_width_pct: nose,
            disp_max_pct: nose.abs(),
            lambda_eff: 1.0,
            ..LiquifyMetrics::default()
        }
    };
    let (applied, report) = limit(
        LimitSource::Sync,
        vec![
            layer(1, LimitParams::SkinSmooth(smooth)),
            layer(4, LimitParams::LiquifyFace(liquify)),
        ],
        &graduation(),
        Some(&measure),
    )
    .expect("confirmed sync");
    assert_eq!(report.source, LimitSource::Sync);
    assert_eq!(
        changes(&report),
        [
            (
                "/retouch/layers/1/params/amount",
                50,
                20,
                "common.guard.limit.reason_level_cap"
            ),
            (
                "/retouch/layers/1/params/dnb",
                50,
                0,
                "common.guard.limit.reason_level_cap"
            ),
            (
                "/retouch/layers/4/params/eye_size",
                60,
                26,
                "common.guard.limit.reason_liquify_cap"
            ),
            (
                "/retouch/layers/4/params/nose_width",
                -12,
                -5,
                "common.guard.limit.reason_liquify_cap"
            ),
        ]
    );
    let LimitParams::LiquifyFace(after) = &applied[1].params else {
        panic!("liquify payload");
    };
    assert!(measure(FACE_ID, after).eye_pct[2] <= 4.0);
    assert!(!after.protect_lines);
}

// TC-INT-GRD-004: manual (including Apply full) returns the original proposal and no diff.
#[test]
fn manual_is_identity_without_measurements() {
    let requested = vec![
        layer(
            1,
            LimitParams::SkinSmooth(skin::level_defaults(3, None).expect("level 3")),
        ),
        layer(
            4,
            LimitParams::LiquifyFace(LiquifyFaceParams {
                eye_size: 60,
                ..LiquifyFaceParams::default()
            }),
        ),
    ];
    let (applied, report) = limit(LimitSource::Manual, requested.clone(), &graduation(), None)
        .expect("manual requires no metrics");
    assert_eq!(applied, requested);
    assert_eq!(report.source, LimitSource::Manual);
    assert!(report.items.is_empty());
}

// TC-INT-GRD-004: R02 and R04 use their own caps, and Natural restores level defaults.
#[test]
fn auto_caps_and_natural_defaults_are_distinct() {
    let requested = vec![
        layer(0, LimitParams::DarkCircle(DarkCircleParams { amount: 50 })),
        layer(
            1,
            LimitParams::EyeEnhance(EyeEnhanceParams {
                brighten: 80,
                vessel: 5,
                detail: 30,
            }),
        ),
        layer(
            2,
            LimitParams::TeethWhiten(TeethWhitenParams { amount: 40 }),
        ),
    ];
    let ctx = graduation();
    let (applied, report) = limit(LimitSource::Auto, requested.clone(), &ctx, None).expect("auto");
    assert_eq!(
        applied,
        [
            layer(0, LimitParams::DarkCircle(DarkCircleParams { amount: 0 })),
            layer(
                1,
                LimitParams::EyeEnhance(EyeEnhanceParams {
                    brighten: 20,
                    vessel: 5,
                    detail: 15
                })
            ),
            layer(
                2,
                LimitParams::TeethWhiten(TeethWhitenParams { amount: 25 })
            ),
        ]
    );
    assert_eq!(report.items.len(), 4);
    let (natural, _) = limit(LimitSource::Natural, requested, &ctx, None).expect("natural");
    assert_eq!(
        natural,
        [
            layer(0, LimitParams::DarkCircle(DarkCircleParams { amount: 0 })),
            layer(
                1,
                LimitParams::EyeEnhance(EyeEnhanceParams {
                    brighten: 10,
                    vessel: 25,
                    detail: 0
                })
            ),
            layer(
                2,
                LimitParams::TeethWhiten(TeethWhitenParams { amount: 15 })
            ),
        ]
    );
}

// TC-INT-GRD-004: reject liquify in auto/preset and require sync measurements.
#[test]
fn liquify_cannot_enter_auto_or_preset_and_sync_requires_measurements() {
    let requested = vec![layer(
        0,
        LimitParams::LiquifyFace(LiquifyFaceParams {
            eye_size: 60,
            ..LiquifyFaceParams::default()
        }),
    )];
    let ctx = graduation();
    for source in [LimitSource::Auto, LimitSource::Preset] {
        assert!(matches!(
            limit(source, requested.clone(), &ctx, None),
            Err(LimitError::LiquifySource)
        ));
    }
    assert!(matches!(
        limit(LimitSource::Sync, requested, &ctx, None),
        Err(LimitError::MissingLiquifyMeasurements)
    ));
}

const LEVEL_CAP: &str = "common.guard.limit.reason_level_cap";
const CONTEXT_CAP: &str = "common.guard.limit.reason_context_cap";

// TC-INT-GRD-004: corporate context caps, blemish filtering, and R03 layers.
#[test]
fn corporate_caps_blemish_and_tone_layers() {
    let corporate = resolve(
        "corporate",
        Some(&json!({
            "retouch_level_default": 1,
            "default_smoothing_pct": 10,
            "liquify_max_pct": { "face": 0, "eye": 0, "body": 0 },
            "grain_level": 0,
            "max_delta_L": 4
        })),
        None,
    )
    .context;
    let mut smooth = skin::level_defaults(2, None).expect("level 2");
    smooth.amount = 30;
    let spot = |xy: f32, kind: BlemishKind| BlemishSpot {
        id: spot_id(FACE_ID, xy, xy, kind),
        x: xy,
        y: xy,
        r: 0.01,
        kind,
        selected: true,
        src: Some(SpotSource {
            x: xy + 0.05,
            y: xy + 0.05,
        }),
    };
    let blemish = BlemishLayerParams {
        amount: 100,
        sensitivity: 50,
        keep_moles: true,
        keep_freckles: true,
        spots: vec![
            spot(0.4, BlemishKind::Acne),
            spot(0.5, BlemishKind::DarkSpot),
        ],
    };
    let even = tone::SkinEvenParams {
        amount: 40,
        keep_flush: 40,
        body_match: 20,
    };
    let redness = tone::SkinRednessParams {
        amount: 30,
        keep_flush: 40,
    };
    let (applied, report) = limit(
        LimitSource::Sync,
        vec![
            layer(0, LimitParams::SkinSmooth(smooth)),
            layer(1, LimitParams::Blemish(blemish)),
            layer(2, LimitParams::Tone(tone::ToneLayer::Even(even))),
            layer(3, LimitParams::Tone(tone::ToneLayer::Redness(redness))),
        ],
        &corporate,
        None,
    )
    .expect("corporate sync");
    assert_eq!(
        changes(&report),
        [
            ("/retouch/layers/0/params/amount", 30, 10, CONTEXT_CAP),
            ("/retouch/layers/0/params/dnb", 30, 0, LEVEL_CAP),
            ("/retouch/layers/1/params/spots/1/selected", 1, 0, LEVEL_CAP),
            ("/retouch/layers/2/params/amount", 40, 0, LEVEL_CAP),
            ("/retouch/layers/2/params/body_match", 20, 0, LEVEL_CAP),
            ("/retouch/layers/3/params/amount", 30, 0, LEVEL_CAP),
        ]
    );
    let LimitParams::Blemish(after_blemish) = &applied[1].params else {
        panic!("blemish payload");
    };
    assert!(after_blemish.spots[0].selected);
    assert!(!after_blemish.spots[1].selected);
}

// TC-INT-GRD-004: Natural restores both smoothing and texture to wedding defaults.
#[test]
fn natural_restores_skin_amount_and_texture_in_wedding() {
    let wedding = resolve(
        "wedding",
        Some(&json!({
            "retouch_level_default": 2,
            "default_smoothing_pct": 35,
            "liquify_max_pct": { "face": 4, "eye": 5, "body": 3 },
            "grain_level": 1,
            "max_delta_L": 8
        })),
        None,
    )
    .context;
    let mut over_smooth = skin::level_defaults(2, None).expect("level 2");
    over_smooth.amount = 62;
    over_smooth.texture = 40;
    let (natural, nat_report) = limit(
        LimitSource::Natural,
        vec![layer(0, LimitParams::SkinSmooth(over_smooth))],
        &wedding,
        None,
    )
    .expect("natural skin");
    assert_eq!(
        changes(&nat_report),
        [
            (
                "/retouch/layers/0/params/amount",
                62,
                35,
                "common.guard.limit.reason_level_cap"
            ),
            (
                "/retouch/layers/0/params/texture",
                40,
                70,
                "common.guard.limit.reason_context_cap"
            ),
        ]
    );
    let LimitParams::SkinSmooth(after_skin) = &natural[0].params else {
        panic!("skin payload");
    };
    assert_eq!(after_skin.amount, 35);
    assert_eq!(after_skin.texture, 70);
}
