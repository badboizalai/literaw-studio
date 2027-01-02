//! T-R01-10: `ret_*` skin layers — History atomicity, metrics versions, texture restore, the
//! stored `ai` fallback and the F04 allowlist.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_ai::face::{Face, FaceId, FaceQuality, Keypoints6, PointN, Pose, RectN};
use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::retouch_skin::{LayerInput, OverlayKind, SkinLevel, SkinSkipReason};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands::ParamsJson;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::skin::{SkinBackend, SkinPlane};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::{Value, json};

/// Face 3 has a low-confidence plane, face 4 no plane.
#[derive(Default)]
struct Backend {
    measured: AtomicU32,
}

impl SkinBackend for Backend {
    fn face_skin(&self, face: &Face) -> Option<SkinPlane> {
        (face.face_id.0 != 4).then(|| SkinPlane {
            low_confidence: face.face_id.0 == 3,
            ai: json!({"task": "face_parts", "classes": ["face_skin"],
                "model": "m@1.0.0", "capability": "full"}),
        })
    }

    fn measure(&self, params: &DevelopParams) -> Vec<SkinMetrics> {
        self.measured.fetch_add(1, Ordering::SeqCst);
        let amount = params.retouch.layers.first().map_or(0, |l| {
            u8::try_from(l["params"]["amount"].as_u64().unwrap_or(0)).unwrap_or(0)
        });
        vec![SkinMetrics {
            face_id: id(1),
            trs: 0.5,
            trs_reliable: true,
            smoothing_pct: amount,
            ..SkinMetrics::default()
        }]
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

fn open(params: &Value) -> Arc<EditSession> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-r01-10-{}-{n}", std::process::id()));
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
    session
}

fn with_backend(params: &Value) -> (Arc<EditSession>, Arc<Backend>) {
    let session = open(params);
    let backend = Arc::new(Backend::default());
    session.set_skin_backend(backend.clone());
    (session, backend)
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

fn input(kind: &str, params: Value) -> LayerInput {
    LayerInput {
        id: None,
        kind: kind.to_owned(),
        params: ParamsJson(params),
        face_ref: None,
        ai: None,
        mask_ref: Some("m1".to_owned()),
        opacity: None,
        enabled: None,
    }
}

fn smooth(mode: &str) -> Value {
    json!({"mode": mode, "amount": 40, "texture": 60})
}

fn masks() -> Value {
    json!([{"id": "m1", "type": "brush"}])
}

fn manual() -> Value {
    json!({"id": "rmanual", "type": "skin_smooth", "mask": {"ref": "m1"},
        "params": {"mode": "highpass", "amount": 12, "texture": 90}})
}

// TC-INT-SKIN-001
#[test]
fn defaults_apply_and_delete_keep_manual_layers() {
    let (s, _) = with_backend(&json!({"masks": masks(), "retouch": {"layers": [manual()]}}));
    let faces = [
        face(1, 500.0),
        face(2, 50.0),
        face(3, 500.0),
        face(4, 500.0),
    ];
    let before = s.version();
    let applied = s
        .skin_apply_auto(&faces, SkinLevel::Natural, None, None)
        .unwrap();
    // Natural creates skin_smooth + R03 skin_redness + skin_even for the 1 eligible face.
    assert_eq!(applied.layer_ids.len(), 3);
    assert_eq!(applied.params_version, before + 1);
    let skipped: Vec<_> = applied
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
    let all = layers(&s);
    assert_eq!(all.len(), 4);
    assert_eq!(all[0]["type"], "skin_redness");
    assert_eq!(all[1]["type"], "skin_even");
    assert_eq!(all[2], manual());
    let auto = &all[3];
    assert_eq!(auto["type"], "skin_smooth");
    assert_eq!(auto["auto"], true);
    assert_eq!(auto["face_ref"]["faceId"], id(1));
    assert_eq!(auto["ai"]["classes"], json!(["face_skin"]));
    let p = &auto["params"];
    assert_eq!(
        (&p["mode"], &p["amount"], &p["texture"], &p["dnb"]),
        (&json!("highpass"), &json!(35), &json!(70), &json!(30))
    );

    // Re-applying updates the same layers; a profile percentage is capped by the level.
    let studio = s
        .skin_apply_auto(&faces[..1], SkinLevel::Studio, None, Some(90))
        .unwrap();
    assert_eq!(studio.layer_ids, applied.layer_ids);
    assert_eq!(layers(&s)[3]["params"]["mode"], "freqsep");
    assert_eq!(layers(&s)[3]["params"]["amount"], 50);

    // Asked-for faces only; an unknown one is `no_face` and nothing changes.
    let before = s.version();
    let none = s
        .skin_apply_auto(&faces, SkinLevel::Light, Some(&[id(9)]), None)
        .unwrap();
    assert_eq!(none.params_version, before);
    assert_eq!(none.skipped[0].reason, SkinSkipReason::NoFace);

    let deleted = s.skin_layer_delete(&applied.layer_ids).unwrap();
    assert_eq!(deleted.params_version, before + 1);
    assert_eq!(layers(&s), [manual()]);
    assert_eq!(s.history_list().entries.len(), 4);
    // One History step: undo brings the auto layers back.
    s.undo().unwrap();
    assert_eq!(layers(&s).len(), 4);

    let err = s.skin_layer_delete(&["rnothing".to_owned()]).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}

#[test]
fn apply_auto_needs_the_skin_planes() {
    let s = open(&json!({}));
    let err = s
        .skin_apply_auto(&[face(1, 500.0)], SkinLevel::Natural, None, None)
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidState);
}

#[test]
fn upsert_validates_and_stores_the_sidecar_names() {
    let s = open(&json!({"masks": masks()}));
    let added = s
        .skin_layer_upsert(&input("skin_smooth", smooth("freqsep")))
        .unwrap();
    assert!(added.scale_fallback);
    let stored = &layers(&s)[0];
    assert_eq!(stored["id"], added.layer_id);
    assert_eq!(stored["mask"]["ref"], "m1");

    let before = s.version();
    for (bad, at) in [
        (
            input(
                "skin_smooth",
                json!({"mode":"freqsep","amount":101,"texture":1}),
            ),
            "/layer/params/amount",
        ),
        (
            input(
                "skin_smooth",
                json!({"mode":"freqsep","amount":-1,"texture":1}),
            ),
            "/layer/params/amount",
        ),
        (
            input(
                "skin_smooth",
                json!({"mode":"freqsep","amount":1,"texture":1,"x":1}),
            ),
            "/layer/params/x",
        ),
        (
            input("skin_smooth", json!({"amount":1,"texture":1})),
            "/layer/params/mode",
        ),
        (input("skin_smooth", smooth("ai")), "/layer/params/mode"),
        (input("unknown_layer", json!({})), "/layer/type"),
        (
            LayerInput {
                mask_ref: Some("m9".into()),
                ..input("skin_smooth", smooth("highpass"))
            },
            "/layer/maskRef",
        ),
        (
            LayerInput {
                mask_ref: None,
                ..input("skin_smooth", smooth("highpass"))
            },
            "/layer",
        ),
        (
            input(
                "dnb_manual",
                json!({"strokes":[{"sign":"dodge","flow_pct":2,"radius":0.1,"feather":80,
                    "pts":"lrs1:AAAA"}]}),
            ),
            "/layer/params/strokes/0/pts",
        ),
    ] {
        let err = s.skin_layer_upsert(&bad).unwrap_err();
        assert_eq!(
            (err.code, path(&err)),
            (ErrorCode::InvalidArg, at.to_owned())
        );
    }
    assert_eq!(s.version(), before);
}

// TC-INT-SKIN-002
#[test]
fn metrics_belong_to_the_current_version() {
    let (s, backend) = with_backend(&json!({"masks": masks()}));
    let wait = |s: &EditSession| {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let m = s.skin_metrics();
            if m.trs.is_some() {
                return m;
            }
            assert!(Instant::now() < end, "metrics never came");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait(&s);
    let measured = backend.measured.load(Ordering::SeqCst);

    let mut layer = input("skin_smooth", smooth("highpass"));
    let added = s.skin_layer_upsert(&layer).unwrap();
    // Not measured yet: no number of an older version.
    let stale = s.skin_metrics();
    assert!(stale.trs.is_none() && stale.faces.is_empty());
    layer.id = Some(added.layer_id);
    layer.params.0["amount"] = json!(41);
    s.skin_layer_upsert(&layer).unwrap();
    let m = wait(&s);
    assert_eq!(m.faces[0].smoothing_pct, 41);
    assert!(m.faces[0].trs_reliable);
    // Both edits fell in one debounce window.
    assert_eq!(backend.measured.load(Ordering::SeqCst), measured + 1);
}

// TC-INT-SKIN-003
#[test]
fn restoring_texture_is_one_history_step_for_all_layers_of_a_face() {
    let layer = |rid: &str, face: u64, texture: u8| {
        json!({"id": rid, "type": "skin_smooth", "mask": {"ref": "m1"},
            "face_ref": {"faceId": id(face), "bboxNorm": [0.1, 0.1, 0.2, 0.2]},
            "params": {"mode": "highpass", "amount": 35, "texture": texture}})
    };
    let s = open(&json!({"masks": masks(), "retouch": {"layers":
        [layer("ra", 1, 40), layer("rb", 1, 95), layer("rc", 2, 40)]}}));
    let textures = |s: &EditSession| -> Vec<u64> {
        layers(s)
            .iter()
            .map(|l| l["params"]["texture"].as_u64().unwrap())
            .collect()
    };
    let before = s.version();
    assert_eq!(
        s.skin_restore_texture(&id(1), 15).unwrap().params_version,
        before + 1
    );
    assert_eq!(textures(&s), [55, 100, 40]);
    s.undo().unwrap();
    assert_eq!(textures(&s), [40, 95, 40]);
    let err = s.skin_restore_texture(&id(7), 15).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
}

// TC-INT-SKIN-006
#[test]
fn a_stored_ai_layer_keeps_its_mode_and_new_ai_is_refused() {
    let old = json!({"id": "rai", "type": "skin_smooth", "mask": {"ref": "m1"}, "extra": 7,
        "params": {"mode": "ai", "amount": 40, "texture": 60}});
    let s = open(&json!({"masks": masks(), "retouch": {"layers": [old]}}));
    let err = s
        .skin_layer_upsert(&input("skin_smooth", smooth("ai")))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    s.skin_layer_upsert(&input("skin_smooth", smooth("highpass")))
        .unwrap();
    assert_eq!(layers(&s)[0], old);

    // Editing that layer keeps `ai` and unknown fields.
    let mut edit = input("skin_smooth", json!({"mode":"ai","amount":40,"texture":80}));
    edit.id = Some("rai".into());
    s.skin_layer_upsert(&edit).unwrap();
    assert_eq!(layers(&s)[0]["params"]["mode"], "ai");
    assert_eq!(layers(&s)[0]["extra"], 7);
}

#[test]
fn the_overlay_is_viewer_state_only() {
    let s = open(&json!({}));
    let before = s.version();
    s.skin_set_overlay(OverlayKind::DnbObserve);
    assert_eq!(s.skin_overlay(), OverlayKind::DnbObserve);
    s.skin_set_overlay(OverlayKind::None);
    assert_eq!(s.skin_overlay(), OverlayKind::None);
    assert_eq!(s.version(), before);
}

// F04 allowlist: every command is registered, listed in build.rs and granted to the window.
#[test]
fn commands_are_allow_listed() {
    let build = include_str!("../build.rs");
    let capability = include_str!("../capabilities/main.json");
    let registry = include_str!("../src/ipc/mod.rs");
    let seen = Mutex::new(0);
    for name in [
        "ret_apply_auto",
        "ret_layer_upsert",
        "ret_layer_delete",
        "ret_get_metrics",
        "ret_set_overlay",
    ] {
        assert!(build.contains(&format!("\"{name}\"")), "{name}: build.rs");
        let allow = format!("\"allow-{}\"", name.replace('_', "-"));
        assert!(capability.contains(&allow), "{name}: capability");
        assert!(
            registry.contains(&format!("retouch_skin::{name}")),
            "{name}"
        );
        *seen.lock().unwrap() += 1;
    }
    assert_eq!(*seen.lock().unwrap(), 5);
}
