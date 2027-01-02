//! T-R03-09: `ret_apply_auto{skinTone}`, `ret_layer_upsert` for R03 layers, L01 recipe mapping,
//! context rules, `toneNotices`, validation errors, atomic undo, and `ret_get_metrics` R03 fields.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use literaw_ai::face::{Face, FaceId, FaceQuality, Keypoints6, PointN, Pose, RectN};
use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::retouch_skin::{
    LayerInput, SkinLevel, SkinSkipReason, SkinToneWire, ToneNoticeDto, ToneNoticeReasonDto,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands::ParamsJson;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::skin::{SkinBackend, SkinPlane};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use literaw_preset::RetouchRecipe;
use literaw_retouch::guard::resolve;
use literaw_retouch::skin::metrics::SkinMetrics;
use literaw_retouch::tone::TonePreset;
use serde_json::{Value, json};

struct ToneBackend {
    allowed: Vec<TonePreset>,
    body_ok: bool,
    neck_ok: bool,
    metrics: Vec<SkinMetrics>,
}

impl Default for ToneBackend {
    fn default() -> Self {
        Self {
            allowed: vec![
                TonePreset::Keep,
                TonePreset::CoolWhite,
                TonePreset::WarmWhite,
                TonePreset::Cream,
                TonePreset::Honey,
            ],
            body_ok: true,
            neck_ok: true,
            metrics: Vec::new(),
        }
    }
}

impl SkinBackend for ToneBackend {
    fn face_skin(&self, face: &Face) -> Option<SkinPlane> {
        (face.face_id.0 != 4).then(|| SkinPlane {
            low_confidence: face.face_id.0 == 3,
            ai: json!({
                "task": "face_parts",
                "classes": ["face_skin"],
                "model": "face_parts@1.0.0",
                "capability": "full"
            }),
        })
    }

    fn measure(&self, _params: &DevelopParams) -> Vec<SkinMetrics> {
        self.metrics.clone()
    }

    fn tone_preset_allowed(&self, preset: TonePreset) -> bool {
        preset == TonePreset::Keep || self.allowed.contains(&preset)
    }

    fn body_skin_available(&self, _face: &Face, needs_neck: bool) -> bool {
        self.body_ok && (!needs_neck || self.neck_ok)
    }
}

fn id(n: u64) -> String {
    format!("{n:016x}")
}

fn face(n: u64, width: f32) -> Face {
    let point = PointN { x: 0.5, y: 0.5 };
    Face {
        face_id: FaceId(n),
        bbox: RectN {
            x: 0.1,
            y: 0.1,
            w: 0.2,
            h: 0.2,
        },
        score: 0.9,
        presence: None,
        keypoints: Keypoints6([point; 6]),
        landmarks: None,
        iod_px: width / 2.0,
        face_w_px: width,
        face_h_px: width,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality {
            too_small: false,
            profile: false,
            occluded_partial: false,
            low_light: false,
            cut_by_frame: false,
        },
        roi_passes: 0,
    }
}

fn open(params: &Value, backend: ToneBackend) -> Arc<EditSession> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-r03-09-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let image = dir.join("IMG_0001.RAF");
    let request = OpenRequest {
        session_id: "s1".into(),
        image_id: "img1".into(),
        image: &image,
        source: SourceInfo {
            filename: "IMG_0001.RAF".into(),
            size: 4,
            fast_hash: "blake3:abcd".into(),
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: serde_json::Map::new(),
        },
        view: (
            Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            1,
        ),
        stamp: "20270101T000000",
    };
    open_session(&sessions, &writer, request, |_| {}, |_| {}, |_| {}).unwrap();
    let session = sessions.get("s1").unwrap();
    if *params != json!({}) {
        session.set_params(params, None, None).unwrap();
    }
    session.set_skin_backend(Arc::new(backend));
    session
}

fn layers(s: &EditSession) -> Vec<Value> {
    s.params().params.0["retouch"]["layers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn path(err: &IpcError) -> String {
    match err.params.as_ref().and_then(|p| p.get("path")) {
        Some(ParamValue::Str(s)) => s.clone(),
        _ => String::new(),
    }
}

fn face_ref(n: u64) -> ParamsJson {
    ParamsJson(json!({"faceId": id(n), "bboxNorm": [0.1, 0.1, 0.2, 0.2]}))
}

fn ai_ref() -> ParamsJson {
    ParamsJson(json!({
        "task": "face_parts",
        "classes": ["face_skin"],
        "model": "face_parts@1.0.0",
        "capability": "full"
    }))
}

// TC-INT-SKIN-070: wire mapping (old cool/warm/keep + new cream/honey), levels, explicit tone
// selection, absent vs keep, manual layer preservation, DEC-074 ordering, and atomic undo.
#[test]
#[allow(clippy::too_many_lines)]
fn apply_auto_levels_wire_tones_ordering_and_undo() {
    let s = open(&json!({}), ToneBackend::default());
    let f1 = [face(1, 500.0)];
    let none_ctx = resolve("none", None, Some(3)).context;

    // Fresh image + studio without skinTone: redness 40 + even 50 + smooth, NO skin_tone.
    let v0 = s.version();
    let res = s
        .retouch_apply_auto_with_tone(&f1, SkinLevel::Studio, None, None, &none_ctx, None)
        .unwrap();
    assert_eq!(res.params_version, v0 + 1);
    assert!(res.tone_notices.is_empty());
    let all = layers(&s);
    let types: Vec<_> = all.iter().map(|l| l["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["skin_redness", "skin_even", "skin_smooth"]);
    assert_eq!(all[0]["params"], json!({"amount": 40, "keep_flush": 40}));
    assert_eq!(
        all[1]["params"],
        json!({"amount": 50, "keep_flush": 40, "body_match": 0})
    );

    // Every wire value maps to its stored preset id (old + new cream/honey).
    for (wire_str, wire, stored) in [
        ("keep", SkinToneWire::Keep, "keep"),
        ("cool", SkinToneWire::Cool, "cool_white"),
        ("warm", SkinToneWire::Warm, "warm_white"),
        ("cream", SkinToneWire::Cream, "cream"),
        ("honey", SkinToneWire::Honey, "honey"),
    ] {
        let parsed: SkinToneWire = serde_json::from_value(json!(wire_str)).unwrap();
        assert_eq!(parsed, wire);
        assert_eq!(SkinToneWire::from_recipe_id(stored), Some(wire));
    }
    assert!(serde_json::from_value::<SkinToneWire>(json!("porcelain")).is_err());

    for (wire, stored) in [
        (SkinToneWire::Warm, "warm_white"),
        (SkinToneWire::Cool, "cool_white"),
        (SkinToneWire::Cream, "cream"),
        (SkinToneWire::Honey, "honey"),
    ] {
        let applied = s
            .retouch_apply_auto_with_tone(&f1, SkinLevel::Studio, None, None, &none_ctx, Some(wire))
            .unwrap();
        assert!(applied.tone_notices.is_empty());
        let all = layers(&s);
        let types: Vec<_> = all.iter().map(|l| l["type"].as_str().unwrap()).collect();
        assert_eq!(
            types,
            ["skin_redness", "skin_even", "skin_smooth", "skin_tone"]
        );
        let tone = &all[3];
        assert_eq!(tone["auto"], true);
        assert_eq!(
            tone["params"],
            json!({"preset": stored, "amount": 40, "apply_to": "all_skin"})
        );
    }

    // Absent skinTone keeps the existing tone layer (honey from the loop above).
    let nat_ctx = resolve("none", None, Some(2)).context;
    s.retouch_apply_auto_with_tone(&f1, SkinLevel::Natural, None, None, &nat_ctx, None)
        .unwrap();
    let all = layers(&s);
    assert_eq!(all[0]["params"]["amount"], 20);
    assert_eq!(all[1]["params"]["amount"], 30);
    assert_eq!(all[3]["type"], "skin_tone");
    assert_eq!(all[3]["params"]["preset"], "honey");

    // Add a manual skin_tone layer on the same face; `keep` removes ONLY the auto one.
    let manual = s
        .tone_layer_upsert(
            &LayerInput {
                id: None,
                kind: "skin_tone".into(),
                params: ParamsJson(json!({
                    "preset": "cream",
                    "amount": 55,
                    "apply_to": "face_only"
                })),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: Some(90),
                enabled: Some(true),
            },
            &f1,
        )
        .unwrap();
    let before_keep = s.version();
    s.retouch_apply_auto_with_tone(
        &f1,
        SkinLevel::Natural,
        None,
        None,
        &nat_ctx,
        Some(SkinToneWire::Keep),
    )
    .unwrap();
    assert_eq!(s.version(), before_keep + 1);
    let tone_layers: Vec<_> = layers(&s)
        .into_iter()
        .filter(|l| l["type"] == "skin_tone")
        .collect();
    assert_eq!(tone_layers.len(), 1);
    assert_eq!(tone_layers[0]["id"], manual.layer_id);
    assert_eq!(tone_layers[0]["params"]["preset"], "cream");

    // Atomic undo brings the auto tone layer back in one step.
    s.undo().unwrap();
    let tone_layers: Vec<_> = layers(&s)
        .into_iter()
        .filter(|l| l["type"] == "skin_tone")
        .collect();
    assert_eq!(tone_layers.len(), 2);

    // Light level creates NO R03 layers (and removes auto redness/even).
    let light_ctx = resolve("none", None, Some(1)).context;
    let s_light = open(&json!({}), ToneBackend::default());
    s_light
        .retouch_apply_auto_with_tone(
            &f1,
            SkinLevel::Light,
            None,
            None,
            &light_ctx,
            Some(SkinToneWire::Warm),
        )
        .unwrap();
    let types: Vec<_> = layers(&s_light)
        .iter()
        .map(|l| l["type"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(types, ["skin_smooth"]);
}

// TC-INT-SKIN-070: context rules (newborn, elderly/mens, corporate + ctx_blocked) and
// TC-INT-SKIN-073: body_mask_unavailable fallback (missing body mask and multi-face) + skipped.
#[test]
#[allow(clippy::too_many_lines)]
fn context_rules_and_notices() {
    let f1 = [face(1, 500.0)];

    // corporate + skinTone:'cool' keeps redness/even, blocks skin_tone with ctx_blocked.
    let s = open(&json!({}), ToneBackend::default());
    let corp = resolve("corporate", None, Some(3)).context;
    let res = s
        .retouch_apply_auto_with_tone(
            &f1,
            SkinLevel::Studio,
            None,
            None,
            &corp,
            Some(SkinToneWire::Cool),
        )
        .unwrap();
    assert_eq!(
        res.tone_notices,
        [ToneNoticeDto {
            face_id: id(1),
            reason: ToneNoticeReasonDto::CtxBlocked,
        }]
    );
    let types: Vec<_> = layers(&s)
        .iter()
        .map(|l| l["type"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(types, ["skin_redness", "skin_even", "skin_smooth"]);

    // newborn skips all auto R03 layers and reports ctx_blocked when a non-keep tone is asked.
    let s_nb = open(&json!({}), ToneBackend::default());
    let nb = resolve("newborn", None, Some(3)).context;
    let newborn_result = s_nb
        .retouch_apply_auto_with_tone(
            &f1,
            SkinLevel::Studio,
            None,
            None,
            &nb,
            Some(SkinToneWire::Warm),
        )
        .unwrap();
    assert_eq!(
        newborn_result.tone_notices,
        [ToneNoticeDto {
            face_id: id(1),
            reason: ToneNoticeReasonDto::CtxBlocked,
        }]
    );
    assert!(!layers(&s_nb).iter().any(|l| matches!(
        l["type"].as_str(),
        Some("skin_redness" | "skin_even" | "skin_tone")
    )));

    // elderly / mens clamp auto skin_even to 30 even at Studio.
    for ctx_name in ["elderly", "mens"] {
        let s_ctx = open(&json!({}), ToneBackend::default());
        let ctx = resolve(ctx_name, None, Some(3)).context;
        s_ctx
            .retouch_apply_auto_with_tone(&f1, SkinLevel::Studio, None, None, &ctx, None)
            .unwrap();
        let even = layers(&s_ctx)
            .into_iter()
            .find(|l| l["type"] == "skin_even")
            .unwrap();
        assert_eq!(even["params"]["amount"], 30, "context {ctx_name}");
    }

    // Missing body mask -> body_mask_unavailable on auto tone and upsert all_skin / body_match.
    let s_no_body = open(
        &json!({}),
        ToneBackend {
            body_ok: false,
            ..ToneBackend::default()
        },
    );
    let none_ctx = resolve("none", None, Some(3)).context;
    let fallback_result = s_no_body
        .retouch_apply_auto_with_tone(
            &f1,
            SkinLevel::Studio,
            None,
            None,
            &none_ctx,
            Some(SkinToneWire::Warm),
        )
        .unwrap();
    assert_eq!(
        fallback_result.tone_notices,
        [ToneNoticeDto {
            face_id: id(1),
            reason: ToneNoticeReasonDto::BodyMaskUnavailable,
        }]
    );

    // Multi-face photo: global body_skin cannot be assigned per face -> body_mask_unavailable.
    let s_multi = open(&json!({}), ToneBackend::default());
    let f2 = [face(1, 500.0), face(2, 480.0)];
    let res_multi = s_multi
        .retouch_apply_auto_with_tone(
            &f2,
            SkinLevel::Natural,
            None,
            None,
            &none_ctx,
            Some(SkinToneWire::Cream),
        )
        .unwrap();
    assert_eq!(
        res_multi.tone_notices,
        [
            ToneNoticeDto {
                face_id: id(1),
                reason: ToneNoticeReasonDto::BodyMaskUnavailable,
            },
            ToneNoticeDto {
                face_id: id(2),
                reason: ToneNoticeReasonDto::BodyMaskUnavailable,
            },
        ]
    );

    // Skipped faces (too small, low_confidence, no plane) get R01 skip reasons and no R03 layers.
    let s_skip = open(&json!({}), ToneBackend::default());
    let mixed = [
        face(1, 500.0),
        face(2, 50.0),
        face(3, 500.0),
        face(4, 500.0),
    ];
    let res_skip = s_skip
        .retouch_apply_auto_with_tone(&mixed, SkinLevel::Natural, None, None, &none_ctx, None)
        .unwrap();
    let skipped: Vec<_> = res_skip
        .skipped
        .iter()
        .map(|k| (k.face_id.clone(), k.reason))
        .collect();
    assert_eq!(
        skipped,
        [
            (id(2), SkinSkipReason::FaceTooSmall),
            (id(3), SkinSkipReason::AiLowConfidence),
            (id(4), SkinSkipReason::NoFace),
        ]
    );
    assert!(
        layers(&s_skip)
            .iter()
            .all(|l| l["face_ref"]["faceId"] == id(1))
    );
}

// TC-INT-SKIN-070: L01 recipe mapping (level 0 no-op, 1-3 -> wire, stored id -> wire, amount &
// min(t, 1) scaling in one atomic patch).
#[test]
fn l01_recipe_maps_and_scales_in_one_patch() {
    let s = open(&json!({}), ToneBackend::default());
    let f1 = [face(1, 500.0)];
    let ctx = resolve("none", None, Some(3)).context;

    // Level 0 creates no layers and keeps version unchanged.
    let v0 = s.version();
    let zero = RetouchRecipe {
        level: 0,
        skin_tone: Some("warm_white".into()),
        skin_tone_amount: Some(60),
    };
    let res0 = s.retouch_apply_recipe(&f1, &zero, 1.0, None, &ctx).unwrap();
    assert!(res0.layer_ids.is_empty());
    assert_eq!(res0.params_version, v0);
    assert!(layers(&s).is_empty());

    // Level 3 with stored id `cream`, amount 60, scale 0.5 -> tone 30, redness 20, even 25.
    let recipe = RetouchRecipe {
        level: 3,
        skin_tone: Some("cream".into()),
        skin_tone_amount: Some(60),
    };
    let res = s
        .retouch_apply_recipe(&f1, &recipe, 0.5, None, &ctx)
        .unwrap();
    assert_eq!(res.params_version, v0 + 1);
    let all = layers(&s);
    assert_eq!(
        all.iter().find(|l| l["type"] == "skin_redness").unwrap()["params"]["amount"],
        20
    );
    assert_eq!(
        all.iter().find(|l| l["type"] == "skin_even").unwrap()["params"]["amount"],
        25
    );
    let tone = all.iter().find(|l| l["type"] == "skin_tone").unwrap();
    assert_eq!(tone["params"]["preset"], "cream");
    assert_eq!(tone["params"]["amount"], 30);

    // Scale > 1.0 is clamped to min(t, 1.0) per L01.
    s.retouch_apply_recipe(&f1, &recipe, 1.8, None, &ctx)
        .unwrap();
    let all = layers(&s);
    assert_eq!(
        all.iter().find(|l| l["type"] == "skin_redness").unwrap()["params"]["amount"],
        40
    );
    assert_eq!(
        all.iter().find(|l| l["type"] == "skin_even").unwrap()["params"]["amount"],
        50
    );
    assert_eq!(
        all.iter().find(|l| l["type"] == "skin_tone").unwrap()["params"]["amount"],
        60
    );
}

// TC-INT-SKIN-070: gate enforcement, validation errors with JSON Pointers, saved layer reload,
// manual low-confidence editing, and atomic upsert/undo.
#[test]
#[allow(clippy::too_many_lines)]
fn upsert_validation_gate_and_undo() {
    // Only `keep` and `warm_white` passed the gate.
    let gated = ToneBackend {
        allowed: vec![TonePreset::Keep, TonePreset::WarmWhite],
        body_ok: true,
        neck_ok: false,
        metrics: Vec::new(),
    };
    let saved_cool = json!({
        "id": "rcool00000001",
        "type": "skin_tone",
        "enabled": true,
        "opacity": 100,
        "face_ref": {"faceId": id(1), "bboxNorm": [0.1, 0.1, 0.2, 0.2]},
        "ai": {"task": "face_parts", "classes": ["face_skin"], "model": "face_parts@1.0.0", "capability": "full"},
        "params": {"preset": "cool_white", "amount": 40, "apply_to": "face_only"},
        "x_custom": 7
    });
    let s = open(&json!({"retouch": {"layers": [saved_cool]}}), gated);
    let f1 = [face(1, 500.0)];
    let ctx = resolve("none", None, Some(3)).context;
    let v_start = s.version();

    // Selecting an ungated preset in ret_apply_auto fails with /skinTone, no History change.
    let err = s
        .retouch_apply_auto_with_tone(
            &f1,
            SkinLevel::Studio,
            None,
            None,
            &ctx,
            Some(SkinToneWire::Cream),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(path(&err), "/skinTone");
    assert_eq!(s.version(), v_start);

    // Creating a new skin_tone layer with an ungated preset fails with /layer/params/preset.
    let err = s
        .tone_layer_upsert(
            &LayerInput {
                id: None,
                kind: "skin_tone".into(),
                params: ParamsJson(json!({"preset": "honey", "amount": 30})),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            &f1,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(path(&err), "/layer/params/preset");

    // Existing saved ungated `cool_white` can be edited (amount/opacity) keeping its preset and
    // unknown fields (`x_custom`), while switching it to another ungated preset (`honey`) fails.
    let edited = s
        .tone_layer_upsert(
            &LayerInput {
                id: Some("rcool00000001".into()),
                kind: "skin_tone".into(),
                params: ParamsJson(json!({
                    "preset": "cool_white",
                    "amount": 25,
                    "apply_to": "face_only"
                })),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: Some(80),
                enabled: Some(true),
            },
            &f1,
        )
        .unwrap();
    assert_eq!(edited.layer_id, "rcool00000001");
    assert_eq!(layers(&s)[0]["params"]["amount"], 25);
    assert_eq!(layers(&s)[0]["x_custom"], 7);

    let err = s
        .tone_layer_upsert(
            &LayerInput {
                id: Some("rcool00000001".into()),
                kind: "skin_tone".into(),
                params: ParamsJson(json!({"preset": "honey", "amount": 25})),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            &f1,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    assert_eq!(path(&err), "/layer/params/preset");

    // Invalid field paths & missing neck notice on skin_even body_match > 0.
    let bad_cases = [
        (
            LayerInput {
                id: None,
                kind: "skin_even".into(),
                params: ParamsJson(json!({"amount": 101})),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            "/layer/params/amount",
        ),
        (
            LayerInput {
                id: None,
                kind: "skin_redness".into(),
                params: ParamsJson(json!({"amount": 40, "extra": 1})),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            "/layer/params/extra",
        ),
        (
            LayerInput {
                id: None,
                kind: "skin_even".into(),
                params: ParamsJson(json!({"amount": 40})),
                face_ref: Some(face_ref(1)),
                ai: Some(ai_ref()),
                mask_ref: Some("m1".into()),
                opacity: None,
                enabled: None,
            },
            "/layer/maskRef",
        ),
        (
            LayerInput {
                id: None,
                kind: "skin_even".into(),
                params: ParamsJson(json!({"amount": 40})),
                face_ref: None,
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            "/layer/faceRef",
        ),
    ];
    let v_before_bad = s.version();
    for (bad_in, expect_path) in bad_cases {
        let err = s.tone_layer_upsert(&bad_in, &f1).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArg);
        assert_eq!(path(&err), expect_path);
    }
    assert_eq!(s.version(), v_before_bad);

    let missing_plane = s
        .tone_layer_upsert(
            &LayerInput {
                id: None,
                kind: "skin_redness".into(),
                params: ParamsJson(json!({"amount": 35})),
                face_ref: Some(face_ref(4)),
                ai: Some(ai_ref()),
                mask_ref: None,
                opacity: None,
                enabled: None,
            },
            &[face(4, 500.0)],
        )
        .unwrap_err();
    assert_eq!(missing_plane.code, ErrorCode::InvalidState);
    assert_eq!(s.version(), v_before_bad);

    // skin_even with body_match > 0 when neck_ok == false reports body_mask_unavailable.
    let up_even = s
        .tone_layer_upsert(
            &LayerInput {
                id: None,
                kind: "skin_even".into(),
                params: ParamsJson(json!({"amount": 50, "keep_flush": 40, "body_match": 80})),
                face_ref: Some(face_ref(1)),
                ai: None,
                mask_ref: None,
                opacity: Some(100),
                enabled: Some(true),
            },
            &f1,
        )
        .unwrap();
    assert_eq!(
        up_even.tone_notices,
        [ToneNoticeDto {
            face_id: id(1),
            reason: ToneNoticeReasonDto::BodyMaskUnavailable,
        }]
    );

    // Manual edit on a low-confidence face (face 3) is allowed.
    let f3 = [face(3, 500.0)];
    let low_conf = s
        .tone_layer_upsert(
            &LayerInput {
                id: None,
                kind: "skin_redness".into(),
                params: ParamsJson(json!({"amount": 35, "keep_flush": 40})),
                face_ref: Some(face_ref(3)),
                ai: None,
                mask_ref: None,
                opacity: Some(100),
                enabled: Some(true),
            },
            &f3,
        )
        .unwrap();
    assert!(!low_conf.layer_id.is_empty());
    assert_eq!(
        low_conf.tone_notices,
        [ToneNoticeDto {
            face_id: id(3),
            reason: ToneNoticeReasonDto::AiLowConfidence,
        }]
    );

    // Undo reverts the manual upsert cleanly.
    let count_before = layers(&s).len();
    s.undo().unwrap();
    assert_eq!(layers(&s).len(), count_before - 1);
}

// TC-INT-SKIN-071: `ret_get_metrics` exposes R03 SkinMetrics fields in camelCase with debounce and
// filters non-finite values.
#[test]
fn skin_metrics_exposes_r03_fields_in_camel_case() {
    let backend = ToneBackend {
        metrics: vec![
            SkinMetrics {
                face_id: id(1),
                trs: 0.85,
                trs_reliable: true,
                mean_dlab: [2.5, 1.25, 0.75],
                face_neck_de: Some([6.5, 3.25]),
                tone_preset: Some("warm_white".into()),
                tone_amount: 38,
                ..SkinMetrics::default()
            },
            SkinMetrics {
                face_id: id(2),
                trs: 0.90,
                trs_reliable: true,
                mean_dlab: [0.0, 0.0, 0.0],
                face_neck_de: None,
                tone_preset: None,
                tone_amount: 0,
                ..SkinMetrics::default()
            },
            SkinMetrics {
                face_id: id(3),
                mean_dlab: [f32::NAN, 0.0, 0.0],
                ..SkinMetrics::default()
            },
        ],
        ..ToneBackend::default()
    };
    let s = open(&json!({}), backend);
    let deadline = Instant::now() + Duration::from_secs(2);
    let resp = loop {
        let r = s.skin_metrics();
        if !r.faces.is_empty() {
            break r;
        }
        assert!(Instant::now() < deadline, "metrics timed out");
        std::thread::sleep(Duration::from_millis(20));
    };
    // Face 3 has NaN in mean_dlab and must be filtered out.
    assert_eq!(resp.faces.len(), 2);
    let v = serde_json::to_value(&resp).unwrap();
    assert_eq!(v["faces"][0]["faceId"], id(1));
    assert_eq!(v["faces"][0]["meanDlab"], json!([2.5, 1.25, 0.75]));
    assert_eq!(v["faces"][0]["faceNeckDe"], json!([6.5, 3.25]));
    assert_eq!(v["faces"][0]["tonePreset"], "warm_white");
    assert_eq!(v["faces"][0]["toneAmount"], 38);
    assert_eq!(v["faces"][1]["faceNeckDe"], Value::Null);
    assert_eq!(v["faces"][1]["tonePreset"], Value::Null);
    assert_eq!(v["faces"][1]["toneAmount"], 0);
}
