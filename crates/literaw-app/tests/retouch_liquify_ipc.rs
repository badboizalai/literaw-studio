//! SPEC-R05 T-R05-08 integration tests: metrics, IPC transactions, manual brush strokes,
//! post-warp overlay, no-auto, sync confirmation hook, invalid/unbound faces, and privacy.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use literaw_ai::face::{
    AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT,
    Landmarks478, Point3N, PointN, Pose, RectN,
};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_app::ipc::retouch_liquify::{LiquifyDabDto, LiquifyNoticeReasonDto};
use literaw_app::ipc::retouch_skin::{LayerInput, SkinLevel};
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::skin::{
    LiquifyLineData, LiquifySource, LiquifySyncDecision, SkinBackend, SkinPlane,
};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use literaw_retouch::guard::{LimitParams, LimitSource, ProposedLayer, limit, resolve};
use literaw_retouch::liquify::{
    Caps, FaceEmbedder, LineSet, LiquifyBrushTool, LiquifyDab, LiquifyFaceParams, ManualGrid, V2,
    scale_to_caps, validate_layer,
};
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::json;

#[allow(dead_code, clippy::many_single_char_names)]
#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

const IMG_W: u32 = 1024;
const IMG_H: u32 = 1024;

fn make_session() -> (
    Arc<EditSession>,
    mpsc::Receiver<literaw_core::params::ParamChange>,
) {
    let (history, events) = mpsc::channel();
    let session = Arc::new(EditSession::new(
        "r05",
        "i00000000000000000000000000000001",
        ParamStore::new(DevelopParams::default(), SourceKind::Raw),
        (
            Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            1,
        ),
        history,
        |_| {},
    ));
    (session, events)
}

fn syn_landmarks_normalized(variant_idx: u64) -> Landmarks478 {
    let syn = syn_face::variant(variant_idx, 0.0);
    // syn_face::variant produces coordinates around ~[0, 1500]; normalize cleanly into [0.15, 0.85].
    let (mut min_x, mut max_x) = (f64::MAX, f64::MIN);
    let (mut min_y, mut max_y) = (f64::MAX, f64::MIN);
    for p in &syn {
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    let span = (max_x - min_x).max(max_y - min_y).max(1.0);
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);
    let pts: Vec<Point3N> = syn
        .iter()
        .map(|p| Point3N {
            x: (0.5 + (p[0] - cx) / span * 0.5) as f32,
            y: (0.5 + (p[1] - cy) / span * 0.5) as f32,
            z: (p[2] / span * 0.5) as f32,
        })
        .collect();
    match pts.into_boxed_slice().try_into() {
        Ok(arr) => arr,
        Err(v) => panic!("expected {LANDMARK_COUNT} landmarks, got {}", v.len()),
    }
}

fn valid_face(id: u64) -> Face {
    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: 0.25,
            y: 0.25,
            w: 0.5,
            h: 0.5,
        },
        score: 0.99,
        presence: Some(0.99),
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: Some(syn_landmarks_normalized(0)),
        iod_px: 140.0,
        face_w_px: 420.0,
        face_h_px: 512.0,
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
        roi_passes: 1,
    }
}

fn face_set(faces: Vec<Face>) -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces,
        space: AnalysisSpace {
            width_px_full: IMG_W,
            height_px_full: IMG_H,
            orientation: 1,
            lens_profile_hash: [0u8; 32],
        },
        rejected_count: 0,
        models: vec!["test@1".to_owned()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    })
}

struct LiquifyTestBackend {
    faces: Arc<FaceSet>,
    lines: Option<LiquifyLineData>,
    embed: Option<(bool, Arc<dyn FaceEmbedder>)>,
}

impl SkinBackend for LiquifyTestBackend {
    fn face_skin(&self, _face: &Face) -> Option<SkinPlane> {
        Some(SkinPlane {
            low_confidence: false,
            ai: json!({
                "task": "face_parts",
                "classes": ["face_skin"],
                "model": "test@1",
                "capability": "cpu"
            }),
        })
    }

    fn measure(&self, _params: &DevelopParams) -> Vec<SkinMetrics> {
        Vec::new()
    }

    fn liquify_faces(&self) -> Option<Arc<FaceSet>> {
        Some(Arc::clone(&self.faces))
    }

    fn liquify_lines(&self) -> Option<LiquifyLineData> {
        self.lines.clone()
    }

    fn liquify_image_size(&self) -> Option<(u32, u32)> {
        Some((IMG_W, IMG_H))
    }

    fn liquify_embedder(&self) -> Option<(bool, Arc<dyn FaceEmbedder>)> {
        self.embed.clone()
    }
}

fn wait_for_liquify_metrics(
    session: &EditSession,
    want_active: bool,
) -> literaw_app::ipc::retouch_skin::SkinMetricsResp {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let resp = session.skin_metrics();
        if !resp.liquify.is_empty() && resp.liquify[0].active == want_active {
            return resp;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for liquify metrics (got {:?})",
            resp.liquify
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

struct RecordingLayer {
    logs: Arc<Mutex<Vec<String>>>,
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RecordingLayer {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        struct Visitor<'a>(&'a mut String);
        impl tracing::field::Visit for Visitor<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                use std::fmt::Write;
                let _ = write!(self.0, "{}={value:?} ", field.name());
            }
        }
        let mut buf = String::new();
        event.record(&mut Visitor(&mut buf));
        self.logs.lock().unwrap().push(buf);
    }
}

// TC-INT-LIQ-001
#[test]
#[allow(clippy::too_many_lines)]
fn tc_int_liq_001_sidecar_validation_ordering_and_log_privacy() {
    use tracing_subscriber::layer::SubscriberExt;

    let logs = Arc::new(Mutex::new(Vec::new()));
    let subscriber = tracing_subscriber::registry().with(RecordingLayer {
        logs: Arc::clone(&logs),
    });
    let _ = tracing::subscriber::set_global_default(subscriber);

    let (session, _events) = make_session();
    let f = valid_face(1);
    let faces = vec![f.clone()];

    // Invalid slider range -> E_INVALID_ARG with pointer, params unchanged.
    let bad_slider: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
        "params": { "eye_size": 101 }
    }))
    .unwrap();
    let err = serde_json::to_value(
        session
            .liquify_layer_upsert(&bad_slider, &faces)
            .unwrap_err(),
    )
    .unwrap();
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["params"]["path"], "/layer/params/eye_size");
    assert_eq!(session.version(), 0);

    // Missing faceRef -> E_INVALID_ARG.
    let no_ref: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "params": { "eye_size": 20 }
    }))
    .unwrap();
    let err =
        serde_json::to_value(session.liquify_layer_upsert(&no_ref, &faces).unwrap_err()).unwrap();
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["params"]["path"], "/layer/faceRef");

    // Non-legacy face with bboxNorm: null -> E_INVALID_ARG.
    let null_bbox: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": null },
        "params": { "eye_size": 20 }
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(
            session
                .liquify_layer_upsert(&null_bbox, &faces)
                .unwrap_err()
        )
        .unwrap()["code"],
        "E_INVALID_ARG"
    );

    // Drag slider 100 times -> only integer params + face_ref saved, no landmarks/field in sidecar.
    let mut layer_id = None;
    for step in 1..=100_i8 {
        let input: LayerInput = serde_json::from_value(json!({
            "id": layer_id,
            "type": "liquify_face",
            "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
            "params": { "face_width": -step, "protect_lines": true }
        }))
        .unwrap();
        let up = session.liquify_layer_upsert(&input, &faces).unwrap();
        layer_id = Some(up.layer_id);
    }

    // Verify stored layer validates against R05 schema and contains no landmark/field data.
    let params = session.params();
    let stored = &params.params.0["retouch"]["layers"][0];
    assert_eq!(stored["type"], "liquify_face");
    assert!(validate_layer(stored).is_ok());
    let serialized = serde_json::to_string(stored).unwrap();
    assert!(!serialized.contains("landmarks"));
    assert!(!serialized.contains("grid"));

    // Verify manual brush stroke places liquify_manual after liquify_face (DEC-074/117) and
    // commits as 1 History entry.
    let v_before = session.version();
    let started = session
        .liquify_brush_begin(LiquifyBrushTool::Push, 0.12, 60.0)
        .unwrap();
    let dab_dto = LiquifyDabDto {
        x: 0.41234,
        y: 0.51234,
        dx: 0.015,
        dy: -0.005,
    };
    assert!(format!("{dab_dto:?}").contains("redacted"));
    let _ = session
        .liquify_brush_append(&started.stroke_id, &[LiquifyDab::from(dab_dto)])
        .unwrap();
    // Not committed yet!
    assert_eq!(session.version(), v_before);
    let ended = session.liquify_brush_end(&started.stroke_id).unwrap();
    assert_eq!(ended.params_version, v_before + 1);
    assert!(!ended.size_warning);

    let layers = session.params().params.0["retouch"]["layers"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0]["type"], "liquify_face");
    assert_eq!(layers[1]["type"], "liquify_manual");

    // Cancel stroke commits nothing.
    let v_after_manual = session.version();
    let c = session
        .liquify_brush_begin(LiquifyBrushTool::Bloat, 0.1, 50.0)
        .unwrap();
    let _ = session
        .liquify_brush_append(
            &c.stroke_id,
            &[LiquifyDab {
                x: 0.5,
                y: 0.5,
                dx: 0.0,
                dy: 0.0,
            }],
        )
        .unwrap();
    session.liquify_brush_cancel(&c.stroke_id).unwrap();
    assert_eq!(session.version(), v_after_manual);

    // Overlay returns warped points without changing paramsVersion, and Debug redacts coords.
    let overlay = session.liquify_overlay(&faces, "0000000000000001").unwrap();
    assert_eq!(session.version(), v_after_manual);
    assert!(!overlay.control_points.is_empty());
    assert_eq!(overlay.ellipse_points.len(), 36);
    assert!(!format!("{overlay:?}").contains("0.41234"));

    // Privacy check: no landmark/dab coordinates leaked in tracing logs.
    let captured = logs.lock().unwrap().join("\n");
    assert!(!captured.contains("0.41234"));
    assert!(!captured.contains("0.51234"));
}

// TC-INT-LIQ-002
#[test]
fn tc_int_liq_002_metrics_and_scale_to_caps_through_r06_limit() {
    let (session, _events) = make_session();
    let f = valid_face(1);
    let faces = vec![f.clone()];

    // Background vertical line near the right cheek in analysis coords.
    let lines = LiquifyLineData {
        lines: Arc::new(LineSet {
            segments: vec![[V2::new(760.0, 260.0), V2::new(760.0, 740.0)]],
            analysis_to_export: 4.0,
        }),
        person_excl: vec![0.0; (IMG_W * IMG_H) as usize],
        w: IMG_W,
        h: IMG_H,
    };
    session.set_skin_backend(Arc::new(LiquifyTestBackend {
        faces: face_set(faces.clone()),
        lines: Some(lines),
        embed: None,
    }));

    // Upsert a strong slider layer.
    let input: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
        "params": {
            "eye_size": 80,
            "face_width": -80,
            "jaw_vline": 60,
            "protect_lines": false
        }
    }))
    .unwrap();
    let _ = session.liquify_layer_upsert(&input, &faces).unwrap();

    // Background worker measures real LiquifyMetrics + ImageLiquifyMetrics.
    let resp = wait_for_liquify_metrics(&session, true);
    let m = &resp.liquify[0];
    assert_eq!(m.face_id, "0000000000000001");
    assert!(m.active);
    assert!(m.eye_pct[2] > 6.0);
    assert!(m.disp_max_pct > 4.0);
    assert_eq!(m.embed_sim, None);
    assert!(resp.image_line_bend_max_px >= 0.0);

    // R06 `limit` with `LimitSource::Sync` uses real measurement + `scale_to_caps` to cap to
    // level 2 ({face: 4 %, eye: 5 %}).
    let ctx = resolve("none", None, Some(2)).context;
    let proposed = vec![ProposedLayer {
        index: 0,
        face_id: Some("0000000000000001".to_owned()),
        params: LimitParams::LiquifyFace(LiquifyFaceParams {
            eye_size: 80,
            face_width: -80,
            jaw_vline: 60,
            protect_lines: true,
            ..LiquifyFaceParams::default()
        }),
    }];
    let measure_fn = |_fid: &str, p: &LiquifyFaceParams| {
        let (tmp_session, _) = make_session();
        let tmp_input: LayerInput = serde_json::from_value(json!({
            "type": "liquify_face",
            "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
            "params": p
        }))
        .unwrap();
        let _ = tmp_session
            .liquify_layer_upsert(&tmp_input, &faces)
            .unwrap();
        tmp_session.liquify_measure_now(&faces, None, None).0[0].clone()
    };
    let (limited_layers, changes) =
        limit(LimitSource::Sync, proposed, &ctx, Some(&measure_fn)).unwrap();
    assert!(!changes.items.is_empty());
    let LimitParams::LiquifyFace(capped) = limited_layers[0].params else {
        panic!("expected liquify params");
    };
    let after_metrics = measure_fn("0000000000000001", &capped);
    assert!(
        after_metrics.disp_max_pct <= 4.05,
        "disp_max_pct = {}",
        after_metrics.disp_max_pct
    );
    assert!(
        after_metrics.eye_pct[2] <= 5.05,
        "eye_pct = {:?}",
        after_metrics.eye_pct
    );

    // Direct scale_to_caps check with {face: 4 %, eye: 5 %}.
    let caps = Caps {
        disp_max_pct: Some(4.0),
        eye_pct: Some(5.0),
        part_pct: Vec::new(),
        id_drift: None,
    };
    let scaled = scale_to_caps(
        &LiquifyFaceParams {
            eye_size: 80,
            face_width: -80,
            ..LiquifyFaceParams::default()
        },
        &caps,
        |p| measure_fn("0000000000000001", p),
    )
    .unwrap();
    let scaled_m = measure_fn("0000000000000001", &scaled.after);
    assert!(scaled_m.disp_max_pct <= 4.05);
    assert!(scaled_m.eye_pct[2] <= 5.05);
}

// TC-INT-LIQ-003
#[test]
fn tc_int_liq_003_auto_never_creates_liquify_and_sync_requires_confirmation() {
    let (session, _events) = make_session();
    let faces3 = vec![valid_face(1), valid_face(2), valid_face(3)];
    session.set_skin_backend(Arc::new(LiquifyTestBackend {
        faces: face_set(faces3.clone()),
        lines: None,
        embed: None,
    }));

    // Auto studio on 3 faces creates NO liquify_face / liquify_manual layer.
    let auto_res = session
        .skin_apply_auto(&faces3, SkinLevel::Studio, None, None)
        .unwrap();
    assert!(!auto_res.layer_ids.is_empty());
    let layers = session.params().params.0["retouch"]["layers"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        layers
            .iter()
            .all(|l| l["type"] != "liquify_face" && l["type"] != "liquify_manual"),
        "ret_apply_auto must never create liquify layers"
    );

    // Sync with 0 faces or >= 2 faces is skipped per DEC-106.
    let p = LiquifyFaceParams {
        eye_size: 40,
        face_width: -40,
        ..LiquifyFaceParams::default()
    };
    assert_eq!(
        session
            .liquify_apply_external(LiquifySource::Sync, &p, &[], true, None)
            .unwrap(),
        LiquifySyncDecision::SkippedNoFace
    );
    assert_eq!(
        session
            .liquify_apply_external(LiquifySource::Sync, &p, &faces3, true, None)
            .unwrap(),
        LiquifySyncDecision::SkippedAmbiguousFace
    );

    // Sync with 1 face without confirmation returns summary and writes nothing.
    let one_face = vec![valid_face(1)];
    let v_before = session.version();
    let decision = session
        .liquify_apply_external(LiquifySource::Sync, &p, &one_face, false, None)
        .unwrap();
    assert!(matches!(
        decision,
        LiquifySyncDecision::RequiresConfirmation(ref s)
            if s.face_id == "0000000000000001" && s.face_count == 1
    ));
    assert_eq!(session.version(), v_before);

    // With explicit confirmation + level 2 caps -> writes capped layer.
    let caps = Caps {
        disp_max_pct: Some(4.0),
        eye_pct: Some(5.0),
        part_pct: Vec::new(),
        id_drift: Some(0.025),
    };
    let applied = session
        .liquify_apply_external(LiquifySource::Sync, &p, &one_face, true, Some(&caps))
        .unwrap();
    assert!(matches!(applied, LiquifySyncDecision::Applied { .. }));
    assert_eq!(session.version(), v_before + 1);
}

// TC-INT-LIQ-004
#[test]
fn tc_int_liq_004_invalid_faces_are_disabled_and_unbound_layers_stay_intact() {
    let (session, _events) = make_session();

    let mut profile = valid_face(1);
    profile.pose.yaw_deg = 60.0;
    profile.quality.profile = true;

    let mut too_small = valid_face(2);
    too_small.quality.too_small = true;

    let mut cut = valid_face(3);
    cut.quality.cut_by_frame = true;

    let mut no_lm = valid_face(4);
    no_lm.landmarks = None;

    let good = valid_face(5);
    let faces = vec![profile, too_small, cut, no_lm, good];

    for (fid, expected) in [
        ("0000000000000001", LiquifyNoticeReasonDto::FaceProfile),
        ("0000000000000002", LiquifyNoticeReasonDto::FaceTooSmall),
        ("0000000000000003", LiquifyNoticeReasonDto::FaceCutByFrame),
        ("0000000000000004", LiquifyNoticeReasonDto::NoLandmarks),
        ("0000000000000099", LiquifyNoticeReasonDto::Unbound),
    ] {
        let input: LayerInput = serde_json::from_value(json!({
            "type": "liquify_face",
            "faceRef": { "faceId": fid, "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
            "params": { "eye_size": 30 }
        }))
        .unwrap();
        let res = session.liquify_layer_upsert(&input, &faces).unwrap();
        assert!(
            res.layer_id.is_empty(),
            "new layer must not be created for {fid}"
        );
        assert_eq!(res.liquify_notices.len(), 1);
        assert_eq!(res.liquify_notices[0].reason, expected);
    }
    assert_eq!(session.version(), 0);

    // Pre-existing saved unbound layer in sidecar stays untouched when another layer is edited,
    // is not applied, and is reported as unbound in metrics.
    let unbound_layer = json!({
        "id": "r_unbound_1",
        "type": "liquify_face",
        "enabled": true,
        "face_ref": { "faceId": "0000000000000099", "bboxNorm": [0.1, 0.1, 0.3, 0.3] },
        "params": { "face_width": -50, "protect_lines": true }
    });
    session
        .set_params(
            &json!({"retouch": {"layers": [unbound_layer.clone()]}}),
            None,
            None,
        )
        .unwrap();

    // Edit valid face 5 -> unbound layer remains intact in sidecar.
    let edit_good: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "faceRef": { "faceId": "0000000000000005", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
        "params": { "eye_size": 25 }
    }))
    .unwrap();
    let _ = session.liquify_layer_upsert(&edit_good, &faces).unwrap();
    let stored = session.params().params.0["retouch"]["layers"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        stored.iter().any(|l| l["id"] == "r_unbound_1"),
        "unbound layer must stay in sidecar"
    );

    let (metrics, _, notices) = session.liquify_measure_now(&faces, None, None);
    // Only valid face 5 is measured; unbound 99 is NOT applied and IS reported in notices.
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].face_id, "0000000000000005");
    assert!(notices.iter().any(|n| {
        n.face_id.as_deref() == Some("0000000000000099")
            && n.reason == LiquifyNoticeReasonDto::Unbound
    }));
}

// TC-INT-LIQ-006
#[test]
fn tc_int_liq_006_embed_sim_is_none_in_v1_and_mock_stays_in_memory() {
    struct MockEmbedder {
        calls: Mutex<u32>,
    }
    impl FaceEmbedder for MockEmbedder {
        fn cosine_similarity(&self, _face_id: &str, _before: &[V2], _after: &[V2]) -> Option<f32> {
            *self.calls.lock().unwrap() += 1;
            Some(0.9425)
        }
    }

    let (session, _events) = make_session();
    let faces = vec![valid_face(1)];
    let input: LayerInput = serde_json::from_value(json!({
        "type": "liquify_face",
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.25, 0.25, 0.5, 0.5] },
        "params": {
            "eye_size": 100,
            "face_width": -100,
            "jaw_vline": 100,
            "chin": -100,
            "nose_width": -100,
            "mouth_size": 100,
            "smile": 100
        }
    }))
    .unwrap();
    let _ = session.liquify_layer_upsert(&input, &faces).unwrap();

    // v1 default (flag disabled): embed_sim is None, embedder never called, geometric guard active.
    let mock = MockEmbedder {
        calls: Mutex::new(0),
    };
    let (m_v1, _, _) = session.liquify_measure_now(&faces, None, Some((false, &mock)));
    assert_eq!(m_v1[0].embed_sim, None);
    assert_eq!(*mock.calls.lock().unwrap(), 0);
    assert!(m_v1[0].id_drift <= 0.051);

    // Future flag enabled with mock trait: embed_sim populated in memory, nothing written to params.
    let (m_future, _, _) = session.liquify_measure_now(&faces, None, Some((true, &mock)));
    assert_eq!(m_future[0].embed_sim, Some(0.9425));
    assert_eq!(*mock.calls.lock().unwrap(), 1);
    let sidecar_str = serde_json::to_string(&session.params().params.0).unwrap();
    assert!(!sidecar_str.contains("0.9425"));
    assert!(!sidecar_str.contains("embed"));

    // Verify manual grid validation rejects > 1 MiB payloads.
    let grid = ManualGrid::for_image(128, 128).unwrap();
    let encoded = grid.encode().unwrap();
    let mut bad_manual = serde_json::to_value(&encoded.params).unwrap();
    bad_manual["data"] = json!("A".repeat(1_400_000));
    let manual_input: LayerInput = serde_json::from_value(json!({
        "type": "liquify_manual",
        "params": bad_manual
    }))
    .unwrap();
    let err = serde_json::to_value(
        session
            .liquify_layer_upsert(&manual_input, &[])
            .unwrap_err(),
    )
    .unwrap();
    assert_eq!(err["code"], "E_INVALID_ARG");
}
