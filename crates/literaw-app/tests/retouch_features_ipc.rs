//! SPEC-R04 integration through the session operations used by the retouch commands.
#![allow(clippy::unwrap_used)]

use std::sync::{Arc, Mutex, mpsc};

use literaw_app::ipc::retouch_skin::{FeatureSkipDto, LayerInput};
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use serde_json::json;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use literaw_ai::face::{Affine2, Face, FaceId};
use literaw_ai::parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource};
use literaw_app::ipc::retouch_skin::SkinLevel;
use literaw_app::session::skin::{SkinBackend, SkinPlane};
use literaw_retouch::features::CapHit;
use literaw_retouch::features::metrics::{CapActivity, FeatureCrop};
use literaw_retouch::skin::metrics::SkinMetrics;

fn session() -> Arc<EditSession> {
    session_with_history().0
}

fn session_with_history() -> (
    Arc<EditSession>,
    mpsc::Receiver<literaw_core::params::ParamChange>,
) {
    let (history, events) = mpsc::channel();
    let session = Arc::new(EditSession::new(
        "r04",
        "synthetic",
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

// TC-INT-FEAT-002
#[test]
fn validation_is_atomic_and_reports_the_invalid_feature_parameter() {
    let (session, history) = session_with_history();
    let layer: LayerInput = serde_json::from_value(json!({
        "type": "eye_enhance",
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.1, 0.1, 0.8, 0.8] },
        "params": { "brighten": 101, "vessel": 0, "detail": 0 }
    }))
    .unwrap();
    let error = serde_json::to_value(session.skin_layer_upsert(&layer).unwrap_err()).unwrap();
    assert_eq!(error["code"], "E_INVALID_ARG");
    assert_eq!(error["params"]["path"], "/layer/params/brighten");
    assert_eq!(session.version(), 0);
    assert!(history.try_recv().is_err());
}

// TC-INT-FEAT-004
#[test]
fn metrics_envelope_includes_an_empty_feature_array_while_unavailable() {
    let wire = serde_json::to_value(session().skin_metrics()).unwrap();
    assert_eq!(wire["features"], json!([]));
}

fn face() -> literaw_ai::face::Face {
    use literaw_ai::face::{Face, FaceId, FaceQuality, Keypoints6, PointN, Pose, RectN};
    Face {
        face_id: FaceId(1),
        bbox: RectN {
            x: 0.1,
            y: 0.1,
            w: 0.8,
            h: 0.8,
        },
        score: 1.0,
        presence: None,
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: None,
        iod_px: 80.0,
        face_w_px: 192.0,
        face_h_px: 192.0,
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

struct Analysis;

impl literaw_app::session::skin::SkinBackend for Analysis {
    fn face_skin(
        &self,
        _: &literaw_ai::face::Face,
    ) -> Option<literaw_app::session::skin::SkinPlane> {
        None
    }

    fn measure(&self, _: &DevelopParams) -> Vec<literaw_retouch::skin::metrics::SkinMetrics> {
        Vec::new()
    }
}

// TC-INT-FEAT-003
#[test]
fn automatic_retouch_reports_feature_availability_by_layer() {
    let session = session();
    session.set_skin_backend(Arc::new(Analysis));
    let result = session
        .skin_apply_auto(
            &[face()],
            literaw_app::ipc::retouch_skin::SkinLevel::Natural,
            None,
            None,
        )
        .unwrap();
    let wire = serde_json::to_value(result).unwrap();
    assert_eq!(
        wire["featureNotices"],
        json!([
            {"faceId": "0000000000000001", "type": "eye_enhance", "reason": "ai_low_confidence"},
            {"faceId": "0000000000000001", "type": "teeth_whiten", "reason": "ai_low_confidence"}
        ])
    );
    assert_eq!(session.version(), 0);
}

// TC-INT-FEAT-005
#[test]
fn observation_data_stays_out_of_the_persisted_params() {
    let logs = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::clone(&logs);
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .with_writer(move || LogWriter(Arc::clone(&output)))
            .finish(),
    )
    .unwrap();
    for _ in 0..20 {
        let session = session();
        session.set_skin_backend(Arc::new(fixture(50, 1.0)));
        let result = tauri::async_runtime::block_on(literaw_app::ipc::guard::ipc_guard(
            "ret_apply_auto",
            || async { session.skin_apply_auto(&[face()], SkinLevel::Studio, None, None) },
        ))
        .unwrap();
        assert_eq!(result.layer_ids.len(), 5);
        let measured = wait_metrics(&session);
        assert!(measured["teethLStar"].is_array());
        assert!(
            session.params().params.0["retouch"]
                .get("features")
                .is_none()
        );
    }
    let logs = String::from_utf8(logs.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("ret_apply_auto"));
    for forbidden in [
        "0000000000000001",
        "bbox",
        "synthetic",
        "sclera",
        "teethLStar",
        "rednessReduction",
    ] {
        assert!(!logs.contains(forbidden), "{logs}");
    }
}

struct LogWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
struct Fixture(Arc<MaskSet>);

impl SkinBackend for Fixture {
    fn face_skin(&self, _: &Face) -> Option<SkinPlane> {
        Some(SkinPlane {
            low_confidence: false,
            ai: json!({"task": "face_parts", "classes": ["face_skin"], "model": "fixture@1", "capability": "lite"}),
        })
    }

    fn measure(&self, _: &DevelopParams) -> Vec<SkinMetrics> {
        Vec::new()
    }

    fn feature_masks(&self) -> Option<Arc<MaskSet>> {
        Some(Arc::clone(&self.0))
    }

    fn feature_crop(
        &self,
        _: FaceId,
        params: &DevelopParams,
        face_width: f32,
    ) -> Option<FeatureCrop> {
        assert!((face_width - 384.0).abs() < f32::EPSILON);
        let edited = params
            .retouch
            .layers
            .iter()
            .any(|layer| layer["type"] == "eye_enhance");
        Some(FeatureCrop {
            before: vec![[0.4, 0.38, 0.35]; 384],
            after: vec![
                if edited {
                    [0.6, 0.58, 0.55]
                } else {
                    [0.4, 0.38, 0.35]
                };
                384
            ],
            sclera: vec![1.0; 384],
            iris: Vec::new(),
            teeth: vec![1.0; 384],
            lips: Vec::new(),
            vessel_weight: Vec::new(),
            cap_activity: vec![
                CapActivity {
                    cap: CapHit::ScleraLMax,
                    hits: 20,
                    pixels: 384,
                },
                CapActivity {
                    cap: CapHit::TeethLMax,
                    hits: 19,
                    pixels: 384,
                },
            ],
        })
    }
}

fn fixture(teeth_pixels: usize, confidence: f32) -> Fixture {
    let plane = |count, confidence| {
        let mut data = vec![0; 100];
        data[..count].fill(255);
        MaskPlane::new(
            10,
            10,
            Affine2 {
                m: [[0.1, 0.0, 0.0], [0.0, 0.1, 0.0]],
            },
            Arc::from(data),
            confidence,
            MaskSource::Heuristic,
        )
    };
    Fixture(Arc::new(MaskSet {
        capability: Capability::Basic,
        faceset_hash: [0; 32],
        mask_w: 10,
        mask_h: 10,
        global: BTreeMap::new(),
        faces: vec![FaceMasks {
            face_id: FaceId(1),
            planes: [
                (MaskClass::EyeL, plane(100, confidence)),
                (MaskClass::ScleraL, plane(100, confidence)),
                (MaskClass::IrisL, plane(20, confidence)),
                (MaskClass::Teeth, plane(teeth_pixels, confidence)),
                (MaskClass::MouthInner, plane(100, 1.0)),
            ]
            .into(),
        }],
        face_owner: None,
        models: Vec::new(),
        impl_version: 1,
    }))
}

#[allow(clippy::needless_pass_by_value)] // call sites pass `json!` literals
fn upsert(kind: &str, params: serde_json::Value) -> LayerInput {
    serde_json::from_value(json!({
        "type": kind,
        "faceRef": { "faceId": "0000000000000001", "bboxNorm": [0.1, 0.1, 0.8, 0.8] },
        "params": params,
    }))
    .unwrap()
}

// TC-INT-FEAT-002
#[test]
fn low_confidence_eyes_accept_manual_edits_but_r04_auto_and_teeth_are_skipped() {
    let session = session();
    session.set_skin_backend(Arc::new(fixture(4, 0.1)));
    let initial = session
        .skin_apply_auto(&[face()], SkinLevel::Natural, None, None)
        .unwrap();
    assert_eq!(
        initial.feature_notices[0].reason,
        FeatureSkipDto::AiLowConfidence
    );
    assert_eq!(
        initial.feature_notices[1].reason,
        FeatureSkipDto::TeethNotVisible
    );
    let mut profile = face();
    profile.quality.profile = true;
    let turned = session
        .skin_apply_auto(&[profile], SkinLevel::Natural, None, None)
        .unwrap();
    assert!(
        turned
            .feature_notices
            .iter()
            .all(|n| n.reason == FeatureSkipDto::FaceProfile)
    );
    let eye = upsert(
        "eye_enhance",
        json!({"brighten": 20, "vessel": 0, "detail": 0}),
    );
    let edited = session.feature_layer_upsert(&eye, &[face()]).unwrap();
    assert_eq!(
        edited.feature_notices[0].reason,
        FeatureSkipDto::AiLowConfidence
    );
    assert!(!edited.layer_id.is_empty());

    let session = session_for_low_teeth();
    let before = session.params().params.0;
    let teeth = upsert("teeth_whiten", json!({"amount": 100}));
    let result = session.feature_layer_upsert(&teeth, &[face()]).unwrap();
    assert_eq!(
        result.feature_notices[0].reason,
        FeatureSkipDto::AiLowConfidence
    );
    assert_eq!(result.params_version, 0);
    assert_eq!(session.params().params.0, before);
}

// TC-INT-FEAT-002
#[test]
fn low_confidence_teeth_are_pixel_identical() {
    use literaw_retouch::features::{
        FeatureSkip, FeatureStats, RegionStats, TeethInput, TeethWhitenParams, TeethWhitener,
    };
    let mut pixels = [[0.7, 0.02, 0.08]; 16];
    let before = pixels.map(|p| p.map(f32::to_bits));
    let report = TeethWhitener::new()
        .unwrap()
        .apply(
            &FeatureStats {
                face_id: "0000000000000001".into(),
                iod_px: 4.0,
                teeth: Some(RegionStats::default()),
                sclera: None,
                iris: None,
                lips: None,
                iris_lambda_lut: [0.0; 101],
                vesselness: Vec::new(),
            },
            &mut pixels,
            &TeethInput {
                width: 4,
                height: 4,
                teeth: &[1.0; 16],
                mouth_inner: &[1.0; 16],
                low_confidence: true,
            },
            TeethWhitenParams { amount: 100 },
            1.0,
        )
        .unwrap();
    assert_eq!(report.skipped, Some(FeatureSkip::AiLowConfidence));
    assert_eq!(pixels.map(|p| p.map(f32::to_bits)), before);
}

fn session_for_low_teeth() -> Arc<EditSession> {
    let session = session();
    session.set_skin_backend(Arc::new(fixture(50, 0.1)));
    session
}

// TC-INT-FEAT-003
#[test]
fn auto_defaults_and_r06_limit_share_one_history_change_and_keep_manual_layers() {
    let (session, history) = session_with_history();
    let mut fixture = fixture(50, 1.0);
    let mut faces = vec![face()];
    for id in [2, 3] {
        let mut subject = face();
        subject.face_id = FaceId(id);
        faces.push(subject);
        let set = Arc::make_mut(&mut fixture.0);
        set.faces.push(FaceMasks {
            face_id: FaceId(id),
            ..set.faces[0].clone()
        });
    }
    session.set_skin_backend(Arc::new(fixture));
    let eye = upsert(
        "eye_enhance",
        json!({"brighten": 90, "vessel": 50, "detail": 30}),
    );
    let manual = session.feature_layer_upsert(&eye, &[face()]).unwrap();
    assert!(history.try_recv().is_ok());
    let mut previous_ids = None;
    for (profile, level, expected, expected_auto) in [
        ("corporate", SkinLevel::Light, [10, 25, 0, 15], 9),
        ("wedding", SkinLevel::Natural, [20, 40, 15, 25], 15),
        ("wedding", SkinLevel::Studio, [30, 50, 25, 35], 15),
    ] {
        let context = literaw_retouch::guard::resolve(profile, None, Some(level.number())).context;
        let applied = session
            .retouch_apply_auto(&faces, level, None, None, &context)
            .unwrap();
        assert_eq!(applied.layer_ids.len(), expected_auto);
        if expected_auto == 15
            && let Some(previous) = previous_ids.replace(applied.layer_ids.clone())
        {
            assert_eq!(applied.layer_ids, previous);
        }
        assert!(applied.feature_notices.is_empty());
        let current = session.params().params.0;
        let layers = current["retouch"]["layers"].as_array().unwrap();
        assert_eq!(layers.len(), expected_auto + 1);
        let saved_manual = layers.iter().find(|l| l["id"] == manual.layer_id).unwrap();
        assert_eq!(saved_manual["params"], eye.params.0);
        let auto_eye = layers
            .iter()
            .find(|l| l["type"] == "eye_enhance" && l["auto"] == true)
            .unwrap();
        let teeth = layers
            .iter()
            .find(|l| l["type"] == "teeth_whiten" && l["auto"] == true)
            .unwrap();
        assert_eq!(
            auto_eye["params"],
            json!({"brighten": expected[0], "vessel": expected[1], "detail": expected[2]})
        );
        assert_eq!(teeth["params"], json!({"amount": expected[3]}));
        assert!(!layers.iter().any(|l| l["type"] == "lip_color"));
        assert!(history.try_recv().is_ok());
        assert!(history.try_recv().is_err());
    }
    let corporate = literaw_retouch::guard::resolve("corporate", None, Some(3)).context;
    session
        .retouch_apply_auto(&[face()], SkinLevel::Studio, None, None, &corporate)
        .unwrap();
    let current = session.params().params.0;
    let layers = current["retouch"]["layers"].as_array().unwrap();
    let auto_eye = layers
        .iter()
        .find(|l| l["type"] == "eye_enhance" && l["auto"] == true)
        .unwrap();
    assert_eq!(
        auto_eye["params"],
        json!({"brighten": 20, "vessel": 40, "detail": 15})
    );
    let teeth = layers.iter().find(|l| l["type"] == "teeth_whiten").unwrap();
    assert_eq!(teeth["params"]["amount"], 25);
}

fn wait_metrics(session: &EditSession) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let value = serde_json::to_value(session.skin_metrics()).unwrap();
        if value["features"].as_array().is_some_and(|v| !v.is_empty()) {
            return value["features"][0].clone();
        }
        assert!(Instant::now() < deadline, "metrics did not arrive");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// TC-INT-FEAT-004
#[test]
fn metrics_report_current_crop_caps_and_unavailable_regions() {
    let session = session();
    session.set_skin_backend(Arc::new(fixture(50, 1.0)));
    let original = wait_metrics(&session);
    assert_eq!(original["scleraDlStar"], 0.0);
    session
        .feature_layer_upsert(
            &upsert(
                "eye_enhance",
                json!({"brighten": 20, "vessel": 0, "detail": 0}),
            ),
            &[face()],
        )
        .unwrap();
    assert!(session.skin_metrics().features.is_empty());
    let edited = wait_metrics(&session);
    assert_eq!(edited["faceId"], "0000000000000001");
    assert!(edited["scleraDlStar"].as_f64().unwrap() > 0.0);
    assert_eq!(edited["capHits"], json!(["sclera_l_max"]));
    for key in [
        "irisContrastRatio",
        "irisDlStar",
        "lipDh",
        "lipCRatio",
        "rednessReduction",
    ] {
        assert!(edited.as_object().unwrap().contains_key(key));
        assert!(edited[key].is_null(), "{key}");
    }
    for key in [
        "scleraLStar",
        "teethLStar",
        "teethBStar",
        "yellowReduction",
        "teethVsScleraDl",
        "teethL95",
    ] {
        assert!(!edited[key].is_null(), "{key}");
    }
}
