//! SPEC-M05 T-M05-06 — IPC `mask_ai_generate` (subject/sky/person/background), lifecycle,
//! degradation, regeneration, cancellation, and CPU fallback.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use literaw_ai::face::{
    Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId, FaceQuality,
    FaceSet, Keypoints6, PointN, Pose, RectN,
};
use literaw_ai::parsing::{MaskClass, MaskSet, ParseError, PersonSegmenter, SEGMENTER_INPUT_SIZE};
use literaw_ai::runtime::{
    AiError, GateReason, Precision, Provider, ProviderClass, Session, SessionStats, TensorOwned,
    TensorSpec, TensorView,
};
use literaw_ai::service::fallback::Fallback;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::events::{AiChangeReason, AiRuntimeChanged};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use literaw_app::ipc::mask_ai::{
    MaskAiOptions, MaskAiResult, MaskAiTask, ParsingCapability, SceneSegInput, generate_scene_mask,
    regenerate_scene_mask_job, runtime_changed_event,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::{AiCachePort, CacheKey, Roi, develop::FeatureAnalysis};
use literaw_core::mask::ai_ref::{AiMaskState, FeatureAnalysisMaskSource, eval_ai_mask};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::params::SourceKind;
use literaw_core::params::mask::{Mask, MaskError};
use literaw_io::sidecar::{SIDECAR_SCHEMA_JSON, SidecarWriter, SourceInfo, load, sidecar_path};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const W: u32 = 64;
const H: u32 = 64;

const SPACE: AnalysisSpace = AnalysisSpace {
    width_px_full: W,
    height_px_full: H,
    orientation: 1,
    lens_profile_hash: [0; 32],
};

/// Synthetic sky-top / grass-bottom landscape image so `classic_sky` finds a clean sky.
struct SkyScene {
    seed: u8,
    delay: Duration,
}

impl AnalysisSource for SkyScene {
    fn analysis_image(
        &self,
        _: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        if !self.delay.is_zero() {
            let started = Instant::now();
            while started.elapsed() < self.delay {
                if cancel.is_cancelled() {
                    return Err(FaceError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let mut rgb8 = vec![0u8; (W * H * 3) as usize];
        for y in 0..H {
            for x in 0..W {
                let idx = ((y * W + x) * 3) as usize;
                if y < H / 2 {
                    // Clear blue sky gradient at top.
                    rgb8[idx] = 80;
                    rgb8[idx + 1] = 150;
                    rgb8[idx + 2] = 240;
                } else {
                    // Textured dark ground at bottom.
                    let tex = ((x.wrapping_mul(17) ^ y.wrapping_mul(31)) % 35) as u8;
                    rgb8[idx] = 45 + tex;
                    rgb8[idx + 1] = 75 + tex;
                    rgb8[idx + 2] = 35 + tex / 2;
                }
            }
        }
        Ok(AnalysisImage {
            w: W,
            h: H,
            rgb8,
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [self.seed; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w * h * 3) as usize])
    }
}

/// Sharp centered product on a smooth flat background so `classic_focus_saliency` finds a subject.
struct ProductScene(u8);

impl AnalysisSource for ProductScene {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        let mut rgb8 = vec![120u8; (W * H * 3) as usize];
        for y in (H / 4)..(3 * H / 4) {
            for x in (W / 4)..(3 * W / 4) {
                let idx = ((y * W + x) * 3) as usize;
                let hi = u8::from((x + y) % 2 == 0) * 80;
                rgb8[idx] = 170 + hi;
                rgb8[idx + 1] = 40;
                rgb8[idx + 2] = 30;
            }
        }
        Ok(AnalysisImage {
            w: W,
            h: H,
            rgb8,
            space: SPACE,
            exposure_gain: 1.0,
            ctx_hash: [self.0; 32],
        })
    }

    fn sample_affine(
        &self,
        _: &Affine2,
        w: u32,
        h: u32,
        _: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        Ok(vec![128; (w * h * 3) as usize])
    }
}

struct CenterPersonSegmenter {
    id: &'static str,
    fill: f32,
    delay: Duration,
    calls: Arc<AtomicUsize>,
}

impl PersonSegmenter for CenterPersonSegmenter {
    fn model_id(&self) -> &'static str {
        self.id
    }

    fn infer(
        &self,
        _: &[u8],
        _: u32,
        _: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            let started = Instant::now();
            while started.elapsed() < self.delay {
                if cancel.is_cancelled() {
                    return Err(ParseError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let n = SEGMENTER_INPUT_SIZE as usize;
        let mut out = vec![0.0f32; n * n];
        for y in (n / 4)..(3 * n / 4) {
            for x in (n / 4)..(3 * n / 4) {
                out[y * n + x] = self.fill;
            }
        }
        Ok(out)
    }
}

struct FailingSegmenter {
    error: fn() -> AiError,
}

impl PersonSegmenter for FailingSegmenter {
    fn model_id(&self) -> &'static str {
        "mediapipe-selfie-segmenter"
    }

    fn infer(
        &self,
        _: &[u8],
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        Err(ParseError::Ai((self.error)()))
    }
}

#[derive(Default)]
struct MemCache(Mutex<HashMap<CacheKey, Vec<u8>>>);

impl AiCachePort for MemCache {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(key).cloned()
    }

    fn put(&self, key: CacheKey, bytes: &[u8]) {
        self.0.lock().unwrap().insert(key, bytes.to_vec());
    }
}

struct Sink(mpsc::Sender<JobEvent>);

impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

struct NeutralGrid;

impl CoordMap for NeutralGrid {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
        px.map(|p| p * 2.0f32.powi(i32::from(level)) / 64.0)
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [W, H]
    }
}

impl GuideSource for NeutralGrid {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok(vec![[0.6, 0.0, 0.0]; (region.w * region.h) as usize])
    }
}

fn empty_faces() -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces: vec![],
        space: SPACE,
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        models: vec![],
        timings_ms: literaw_ai::face::FaceTimings::default(),
        rejected_count: 0,
        impl_version: 1,
    })
}

fn one_face() -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces: vec![Face {
            face_id: FaceId(1),
            bbox: RectN {
                x: 0.35,
                y: 0.30,
                w: 0.30,
                h: 0.35,
            },
            score: 0.99,
            presence: None,
            keypoints: Keypoints6([PointN { x: 0.5, y: 0.45 }; 6]),
            landmarks: None,
            iod_px: 12.0,
            face_w_px: 18.0,
            face_h_px: 22.0,
            pose: Pose {
                roll_deg: 0.0,
                yaw_deg: 0.0,
                pitch_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 0,
        }],
        space: SPACE,
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        models: vec![],
        timings_ms: literaw_ai::face::FaceTimings::default(),
        rejected_count: 0,
        impl_version: 1,
    })
}

fn open(
    image: &std::path::Path,
    writer: &Arc<SidecarWriter>,
) -> (SessionRegistry, Arc<EditSession>) {
    let sessions = SessionRegistry::default();
    open_session(
        &sessions,
        writer,
        OpenRequest {
            session_id: "s1".to_owned(),
            image_id: "img1".to_owned(),
            image,
            source: SourceInfo {
                filename: "scene.RAF".to_owned(),
                size: 4,
                fast_hash: "blake3:abcd".to_owned(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (
                Roi {
                    x: 0,
                    y: 0,
                    w: W,
                    h: H,
                },
                1,
            ),
            stamp: "20270102T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let session = sessions.get("s1").unwrap();
    (sessions, session)
}

fn assert_ai_owner(mask: &Value) {
    let schema: Value = serde_json::from_str(SIDECAR_SCHEMA_JSON).unwrap();
    let defs = &schema["$defs"];
    let owner = json!({
        "$ref": "#/$defs/ai_owner",
        "$defs": {
            "ai_owner": defs["ai_owner"],
            "ai_mask_ref": defs["ai_mask_ref"],
            "face_ref": defs["face_ref"],
        },
    });
    assert!(jsonschema::is_valid(&owner, mask), "{mask}");
}

fn wait_terminal(rx: &mpsc::Receiver<JobEvent>) -> (Vec<JobEvent>, JobEvent) {
    let mut all = Vec::new();
    let terminal = loop {
        let ev = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let is_term = matches!(
            ev,
            JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_)
        );
        if is_term {
            break ev;
        }
        all.push(ev);
    };
    // Ensure no second terminal event arrives.
    while let Ok(extra) = rx.recv_timeout(Duration::from_millis(30)) {
        assert!(
            !matches!(
                extra,
                JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_)
            ),
            "duplicate terminal event: {extra:?}"
        );
    }
    (all, terminal)
}

// TC-INT-SEG-004, TC-PERF-SEG-003
#[test]
#[allow(clippy::too_many_lines)]
fn sky_and_subject_background_job_cache_hit_and_pending_background_render() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("scene.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (_sessions, session) = open(&image, &writer);
    let cache = Arc::new(MemCache::default());

    // 1. Sky cache miss -> returns {jobId} <= 20 ms, emits one terminal job://done.
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));
    let started = Instant::now();
    let res = generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Sky,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(SkyScene {
                seed: 1,
                delay: Duration::ZERO,
            }),
            faces: None,
            segmenter: None,
            cache: cache.clone(),
            ctx_hash: Some([1; 32]),
        },
    )
    .unwrap();
    let elapsed = started.elapsed();
    let job_id = match res {
        MaskAiResult::Job(started_job) => started_job.job_id,
        MaskAiResult::Cached(_) => panic!("expected background job on cache miss"),
    };
    assert!(
        elapsed < Duration::from_millis(200),
        "job start took {elapsed:?}"
    );
    let (_progress, terminal) = wait_terminal(&rx);
    let summary = match terminal {
        JobEvent::Done(done) => {
            assert_eq!(done.job_id, job_id);
            done.summary
        }
        other => panic!("expected job://done, got {other:?}"),
    };
    assert_eq!(summary["kind"], "ai.mask");
    assert_eq!(summary["sessionId"], "s1");
    assert_eq!(summary["task"], "sky");
    assert_eq!(summary["classes"], json!(["sky"]));
    assert_eq!(summary["missing"], json!([]));
    assert_eq!(summary["capability"], "basic");
    assert_eq!(summary["regenerated"], false);
    assert_eq!(session.history_list().entries.len(), 1);
    assert_eq!(
        session.history_list().entries[0].label_key,
        "common.history.mask_add"
    );

    // Verify sidecar P13 schema compliance for classic sky.
    writer.flush(&image, Duration::from_secs(5)).unwrap();
    let doc = load(&sidecar_path(&image), "blake3:abcd", 4)
        .unwrap()
        .unwrap()
        .doc;
    let sky_mask = &doc.params.masks[0];
    assert_eq!(sky_mask["name_key"], "edit.mask.sky.label");
    assert_eq!(sky_mask["ai"]["task"], "sky");
    assert_eq!(sky_mask["ai"]["model"], "classic@1");
    assert_eq!(sky_mask["ai"]["capability"], "lite");
    assert!(sky_mask.get("face_ref").is_none());
    assert_ai_owner(sky_mask);

    // 2. TC-PERF-SEG-003: Sky cache hit -> synchronous Cached result <= 50 ms, no job spawned.
    let hit_start = Instant::now();
    let cached_res = generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Sky,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(SkyScene {
                seed: 1,
                delay: Duration::from_secs(5), // must not be called on cache hit
            }),
            faces: None,
            segmenter: None,
            cache: cache.clone(),
            ctx_hash: Some([1; 32]),
        },
    )
    .unwrap();
    let hit_elapsed = hit_start.elapsed();
    match cached_res {
        MaskAiResult::Cached(ready) => {
            assert_eq!(ready.classes, vec!["sky"]);
            assert!(ready.missing.is_empty());
            assert_eq!(ready.capability, ParsingCapability::Basic);
        }
        MaskAiResult::Job(_) => panic!("expected synchronous cache hit"),
    }
    assert!(
        hit_elapsed < Duration::from_millis(50),
        "cache hit took {hit_elapsed:?}"
    );

    // 3. Background on classic product scene (0 faces) -> uses subject plane + invert:true + suggestion:true.
    let (tx2, rx2) = mpsc::channel();
    let jobs2 = JobRegistry::with_sink(Arc::new(Sink(tx2)));
    let bg_res = generate_scene_mask(
        session.clone(),
        &jobs2,
        MaskAiTask::Background,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(ProductScene(2)),
            faces: Some(empty_faces()),
            segmenter: None,
            cache: cache.clone(),
            ctx_hash: Some([2; 32]),
        },
    )
    .unwrap();
    assert!(matches!(bg_res, MaskAiResult::Job(_)));
    let (_p, bg_term) = wait_terminal(&rx2);
    let bg_summary = match bg_term {
        JobEvent::Done(done) => done.summary,
        other => panic!("expected background job://done, got {other:?}"),
    };
    assert_eq!(bg_summary["task"], "background");
    assert_eq!(bg_summary["classes"], json!(["subject"]));
    assert_eq!(bg_summary["suggestion"], true);
    assert_eq!(bg_summary["capability"], "basic");

    let masks = session.params().params.0["masks"].clone();
    let bg_val = masks
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == bg_summary["maskId"])
        .unwrap();
    assert_eq!(bg_val["ai"]["task"], "subject");
    assert_eq!(bg_val["invert"], true);
    assert_eq!(bg_val["name_key"], "edit.mask.background.label");
    assert_ai_owner(bg_val);

    // Pending background mask must render alpha = 0 (not invert empty alpha into full image!).
    let bg_mask: Mask = serde_json::from_value(bg_val.clone()).unwrap();
    let cancel = CancellationToken::new();
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: W,
        h: H,
    };
    let n14 = vec![[0.18f32; 3]; (W * H) as usize];
    let pending_out = eval_ai_mask(
        &bg_mask,
        region,
        &NeutralGrid,
        &n14,
        &FeatureAnalysisMaskSource::absent(AiMaskState::Pending, &cancel),
    )
    .unwrap();
    assert_eq!(pending_out.state, AiMaskState::Pending);
    assert!(
        pending_out.alpha.iter().all(|&a| a == 0.0),
        "pending background must not invert empty alpha to full image"
    );

    // Once the cached subject MaskSet is ready, background mask evaluates inverted subject.
    let cached_subject_bytes = cache
        .0
        .lock()
        .unwrap()
        .values()
        .find(|bytes| {
            MaskSet::from_bytes(bytes)
                .ok()
                .is_some_and(|set| set.plane(MaskClass::Subject, None).is_some())
        })
        .unwrap()
        .clone();
    let subject_set = MaskSet::from_bytes(&cached_subject_bytes).unwrap();
    let analysis = FeatureAnalysis {
        key: [0; 32],
        source_size_l0: [W, H],
        coords: Arc::new(NeutralGrid),
        guide: Arc::new(NeutralGrid),
        masks: Arc::new(subject_set),
        faces: vec![],
    };
    let ready_out = eval_ai_mask(
        &bg_mask,
        region,
        &NeutralGrid,
        &n14,
        &FeatureAnalysisMaskSource::ready(&analysis, &cancel),
    )
    .unwrap();
    assert_eq!(ready_out.state, AiMaskState::Ok);
    // Corner pixel is outside the centered product -> inverted background alpha should be > 0.5.
    assert!(ready_out.alpha[0] > 0.5);
    // Center pixel is inside the product -> inverted background alpha should be < 0.5.
    let center = ((H / 2) * W + (W / 2)) as usize;
    assert!(ready_out.alpha[center] < 0.5);
}

// TC-INT-SEG-004, AC-M05-01
#[test]
#[allow(clippy::too_many_lines)]
fn degradation_errors_distinguish_missing_model_from_gate_and_revoked() {
    type Case = (
        &'static str,
        fn() -> AiError,
        ErrorCode,
        Option<&'static str>,
    );
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("scene.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (_sessions, session) = open(&image, &writer);

    let cases: [Case; 3] = [
        (
            "missing_file",
            || AiError::ModelRequired {
                model_id: "mediapipe-selfie-segmenter".into(),
                size_bytes: 2 * (1 << 20),
            },
            ErrorCode::ModelRequired,
            None,
        ),
        (
            "gate_blocked",
            || AiError::Gate(GateReason::YellowUnapproved),
            ErrorCode::AiFailed,
            Some("license_gate"),
        ),
        (
            "revoked",
            || AiError::Gate(GateReason::Revoked),
            ErrorCode::AiFailed,
            Some("revoked"),
        ),
    ];

    for (label, make_err, expected_code, expected_reason) in cases {
        let (tx, rx) = mpsc::channel();
        let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));
        let res = generate_scene_mask(
            session.clone(),
            &jobs,
            MaskAiTask::Person,
            &MaskAiOptions {
                classes: Some(vec!["person".to_owned()]),
                face_ref: None,
            },
            SceneSegInput {
                source: Arc::new(ProductScene(3)),
                faces: Some(one_face()),
                segmenter: Some((
                    Arc::new(FailingSegmenter { error: make_err }),
                    "1.0.0".to_owned(),
                )),
                cache: Arc::new(MemCache::default()),
                ctx_hash: Some([3; 32]),
            },
        )
        .unwrap();
        assert!(matches!(res, MaskAiResult::Job(_)), "{label}");
        let (_p, term) = wait_terminal(&rx);
        match term {
            JobEvent::Failed(failed) => {
                assert_eq!(failed.error.code, expected_code, "{label}");
                if let Some(reason) = expected_reason {
                    let params = serde_json::to_value(&failed.error.params).unwrap();
                    assert_eq!(params["reason"], reason, "{label}");
                } else {
                    let params = serde_json::to_value(&failed.error.params).unwrap();
                    assert_eq!(params["modelId"], "mediapipe-selfie-segmenter", "{label}");
                    assert_eq!(params["sizeMb"], 2.0, "{label}");
                }
            }
            other => panic!("{label}: expected job://failed, got {other:?}"),
        }
    }
    // Failed jobs never write masks or History.
    assert!(
        session
            .params()
            .params
            .0
            .get("masks")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    );
    assert!(session.history_list().entries.is_empty());

    // Subject with unknown A02 (faces: None) + blocked segmenter must NOT fall back to classic;
    // it propagates E_AI_FAILED (reason: license_gate).
    let (tx_s, rx_s) = mpsc::channel();
    let jobs_s = JobRegistry::with_sink(Arc::new(Sink(tx_s)));
    generate_scene_mask(
        session.clone(),
        &jobs_s,
        MaskAiTask::Subject,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(ProductScene(4)),
            faces: None,
            segmenter: Some((
                Arc::new(FailingSegmenter {
                    error: || AiError::Gate(GateReason::YellowUnapproved),
                }),
                "1.0.0".to_owned(),
            )),
            cache: Arc::new(MemCache::default()),
            ctx_hash: Some([4; 32]),
        },
    )
    .unwrap();
    let (_p, term_s) = wait_terminal(&rx_s);
    match term_s {
        JobEvent::Failed(failed) => {
            assert_eq!(failed.error.code, ErrorCode::AiFailed);
            let params = serde_json::to_value(&failed.error.params).unwrap();
            assert_eq!(params["reason"], "license_gate");
        }
        other => panic!("expected license_gate failure when A02 unknown, got {other:?}"),
    }

    // Background with an empty subject plane (fill = 0.0) fails without creating a mask.
    let (tx_b, rx_b) = mpsc::channel();
    let jobs_b = JobRegistry::with_sink(Arc::new(Sink(tx_b)));
    generate_scene_mask(
        session.clone(),
        &jobs_b,
        MaskAiTask::Background,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(ProductScene(5)),
            faces: Some(one_face()),
            segmenter: Some((
                Arc::new(CenterPersonSegmenter {
                    id: "mediapipe-selfie-segmenter",
                    fill: 0.0,
                    delay: Duration::ZERO,
                    calls: Arc::new(AtomicUsize::new(0)),
                }),
                "1.0.0".to_owned(),
            )),
            cache: Arc::new(MemCache::default()),
            ctx_hash: Some([5; 32]),
        },
    )
    .unwrap();
    let (_p, term_b) = wait_terminal(&rx_b);
    assert!(
        matches!(term_b, JobEvent::Failed(f) if f.error.code == ErrorCode::AiFailed),
        "empty subject must fail background creation"
    );
    assert!(
        session
            .params()
            .params
            .0
            .get("masks")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    );

    // Invalid option classes for sky -> E_INVALID_ARG immediately.
    let (tx, _rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));
    let err = generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Sky,
        &MaskAiOptions {
            classes: Some(vec!["hair".to_owned()]),
            face_ref: None,
        },
        SceneSegInput {
            source: Arc::new(ProductScene(3)),
            faces: None,
            segmenter: None,
            cache: Arc::new(MemCache::default()),
            ctx_hash: Some([3; 32]),
        },
    )
    .err()
    .unwrap();
    assert_eq!(err.code, ErrorCode::InvalidArg);
}

// TC-INT-AI-010
#[test]
#[allow(clippy::too_many_lines)]
fn regeneration_on_version_change_preserves_brush_skips_history_and_persists_on_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("portrait.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (sessions, session) = open(&image, &writer);
    let cache = Arc::new(MemCache::default());
    let calls_v1 = Arc::new(AtomicUsize::new(0));

    // 1. Create a subject mask with segmenter v1.0.0.
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));
    generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Subject,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(ProductScene(10)),
            faces: Some(one_face()),
            segmenter: Some((
                Arc::new(CenterPersonSegmenter {
                    id: "mediapipe-selfie-segmenter",
                    fill: 0.9,
                    delay: Duration::ZERO,
                    calls: calls_v1.clone(),
                }),
                "1.0.0".to_owned(),
            )),
            cache: cache.clone(),
            ctx_hash: Some([10; 32]),
        },
    )
    .unwrap();
    let (_p, term) = wait_terminal(&rx);
    let mask_id = match term {
        JobEvent::Done(done) => done.summary["maskId"].as_str().unwrap().to_owned(),
        other => panic!("expected done, got {other:?}"),
    };

    // Add a user brush component and a local adjustment on top of the AI mask.
    session
        .mask_component_add(
            &mask_id,
            &json!({
                "op": "add",
                "type": "linear",
                "p0": [0.1, 0.1],
                "p1": [0.9, 0.9]
            }),
        )
        .unwrap();
    session
        .mask_set_adjust(&mask_id, &json!({ "exposure": 0.5 }))
        .unwrap();
    writer.flush(&image, Duration::from_secs(5)).unwrap();

    // Reopen session from sidecar (empty in-memory History, saved @1.0.0).
    drop(session);
    sessions.close("s1");
    let (_reopened, session) = open(&image, &writer);
    let history_before = session.history_list().entries.len();

    // 2. Regenerate with segmenter v1.1.0 on the same cache -> cache miss because version changed.
    let calls_v2 = Arc::new(AtomicUsize::new(0));
    let (tx2, rx2) = mpsc::channel();
    let jobs2 = JobRegistry::with_sink(Arc::new(Sink(tx2)));
    let regen_job =
        regenerate_scene_mask_job(session.clone(), &jobs2, mask_id.clone(), move |_| {
            Ok(SceneSegInput {
                source: Arc::new(ProductScene(10)),
                faces: Some(one_face()),
                segmenter: Some((
                    Arc::new(CenterPersonSegmenter {
                        id: "mediapipe-selfie-segmenter",
                        fill: 0.95,
                        delay: Duration::ZERO,
                        calls: calls_v2,
                    }),
                    "1.1.0".to_owned(),
                )),
                cache: cache.clone(),
                ctx_hash: Some([10; 32]),
            })
        })
        .unwrap();
    let (_p, regen_term) = wait_terminal(&rx2);
    let regen_summary = match regen_term {
        JobEvent::Done(done) => {
            assert_eq!(done.job_id, regen_job);
            done.summary
        }
        other => panic!("expected regen done, got {other:?}"),
    };
    assert_eq!(regen_summary["kind"], "ai.mask");
    assert_eq!(regen_summary["task"], "subject");
    assert_eq!(regen_summary["maskId"], mask_id);
    assert_eq!(regen_summary["regenerated"], true);

    // No History entry recorded by automatic regeneration.
    assert_eq!(session.history_list().entries.len(), history_before);

    // In-memory mask has @1.1.0 and preserved components + adjust.
    let mem_mask = &session.params().params.0["masks"][0];
    assert_eq!(mem_mask["ai"]["model"], "mediapipe-selfie-segmenter@1.1.0");
    assert_eq!(mem_mask["components"].as_array().unwrap().len(), 1);
    assert_eq!(mem_mask["adjust"]["exposure"], 0.5);

    // Disk sidecar still has @1.0.0 until the next save.
    let disk_before = load(&sidecar_path(&image), "blake3:abcd", 4)
        .unwrap()
        .unwrap()
        .doc;
    assert_eq!(
        disk_before.params.masks[0]["ai"]["model"],
        "mediapipe-selfie-segmenter@1.0.0"
    );

    // Next user edit triggers save -> sidecar now persists @1.1.0 with brush + adjust intact.
    session
        .set_params(&json!({ "exposure": { "ev": 0.25 } }), None, None)
        .unwrap();
    writer.flush(&image, Duration::from_secs(5)).unwrap();
    let disk_after = load(&sidecar_path(&image), "blake3:abcd", 4)
        .unwrap()
        .unwrap()
        .doc;
    assert_eq!(
        disk_after.params.masks[0]["ai"]["model"],
        "mediapipe-selfie-segmenter@1.1.0"
    );
    assert_eq!(
        disk_after.params.masks[0]["components"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(disk_after.params.masks[0]["adjust"]["exposure"], 0.5);
    assert_ai_owner(&disk_after.params.masks[0]);
}

// TC-INT-AI-014
#[test]
fn cancel_stops_within_200ms_and_writes_no_mask_or_history() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("cancel.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (_sessions, session) = open(&image, &writer);
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));

    let res = generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Sky,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(SkyScene {
                seed: 20,
                delay: Duration::from_secs(3),
            }),
            faces: None,
            segmenter: None,
            cache: Arc::new(MemCache::default()),
            ctx_hash: Some([20; 32]),
        },
    )
    .unwrap();
    let job_id = match res {
        MaskAiResult::Job(j) => j.job_id,
        MaskAiResult::Cached(_) => panic!("expected background job"),
    };
    let cancel_start = Instant::now();
    jobs.cancel(&job_id).unwrap();
    let (_p, term) = wait_terminal(&rx);
    let stop_elapsed = cancel_start.elapsed();
    assert!(matches!(term, JobEvent::Cancelled(_)), "got {term:?}");
    assert!(
        stop_elapsed < Duration::from_millis(200),
        "cancel took {stop_elapsed:?}"
    );
    assert!(
        session
            .params()
            .params
            .0
            .get("masks")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    );
    assert!(session.history_list().entries.is_empty());
}

// TC-INT-AI-007
#[test]
#[allow(clippy::too_many_lines)]
fn gpu_failure_falls_back_to_cpu_and_emits_runtime_changed() {
    struct GpuFaultSession {
        stats: SessionStats,
    }
    impl Session for GpuFaultSession {
        fn run(
            &mut self,
            _: &[TensorView<'_>],
            _: &CancellationToken,
        ) -> Result<Vec<TensorOwned>, AiError> {
            Err(AiError::Runtime("DirectML fault".into()))
        }
        fn stats(&self) -> &SessionStats {
            &self.stats
        }
        fn input_specs(&self) -> &[TensorSpec] {
            &[]
        }
        fn output_specs(&self) -> &[TensorSpec] {
            &[]
        }
    }

    struct CpuOkSession {
        stats: SessionStats,
    }
    impl Session for CpuOkSession {
        fn run(
            &mut self,
            _: &[TensorView<'_>],
            _: &CancellationToken,
        ) -> Result<Vec<TensorOwned>, AiError> {
            let n = SEGMENTER_INPUT_SIZE as usize;
            let mut data = vec![0.0f32; n * n];
            for y in (n / 4)..(3 * n / 4) {
                for x in (n / 4)..(3 * n / 4) {
                    data[y * n + x] = 0.9;
                }
            }
            let dim = i64::from(SEGMENTER_INPUT_SIZE);
            Ok(vec![TensorOwned {
                name: "mask".into(),
                shape: vec![1, dim, dim, 1],
                data,
            }])
        }
        fn stats(&self) -> &SessionStats {
            &self.stats
        }
        fn input_specs(&self) -> &[TensorSpec] {
            &[]
        }
        fn output_specs(&self) -> &[TensorSpec] {
            &[]
        }
    }

    struct FallbackSegmenter {
        fallback: Arc<Fallback>,
        used_cpu: Arc<AtomicBool>,
    }

    impl PersonSegmenter for FallbackSegmenter {
        fn model_id(&self) -> &'static str {
            "mediapipe-selfie-segmenter"
        }

        fn infer(
            &self,
            _: &[u8],
            _: u32,
            _: u32,
            cancel: &CancellationToken,
        ) -> Result<Vec<f32>, ParseError> {
            let mut gpu = GpuFaultSession {
                stats: SessionStats {
                    create_ms: 0.0,
                    provider: Some(Provider::DirectMl { adapter_luid: 0 }),
                    precision: Some(Precision::Fp32),
                    nodes_per_provider: vec![],
                    vram_delta_mb: None,
                },
            };
            let out = self
                .fallback
                .run(
                    self.model_id(),
                    &mut gpu,
                    || {
                        Ok(Box::new(CpuOkSession {
                            stats: SessionStats {
                                create_ms: 0.0,
                                provider: Some(Provider::OrtCpu { threads: 2 }),
                                precision: Some(Precision::Fp32),
                                nodes_per_provider: vec![],
                                vram_delta_mb: None,
                            },
                        }) as Box<dyn Session>)
                    },
                    &[],
                    cancel,
                )
                .map_err(ParseError::Ai)?;
            if out.fell_back {
                self.used_cpu.store(true, Ordering::SeqCst);
            }
            Ok(out.outputs.into_iter().next().unwrap().data)
        }
    }

    let events: Arc<Mutex<Vec<AiRuntimeChanged>>> = Arc::new(Mutex::new(Vec::new()));
    let events_sink = events.clone();
    let fallback = Arc::new(Fallback::new(move |change| {
        events_sink
            .lock()
            .unwrap()
            .push(runtime_changed_event(&change));
    }));
    let used_cpu = Arc::new(AtomicBool::new(false));

    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("fallback.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (_sessions, session) = open(&image, &writer);
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));

    generate_scene_mask(
        session.clone(),
        &jobs,
        MaskAiTask::Subject,
        &MaskAiOptions::default(),
        SceneSegInput {
            source: Arc::new(ProductScene(30)),
            faces: Some(one_face()),
            segmenter: Some((
                Arc::new(FallbackSegmenter {
                    fallback,
                    used_cpu: used_cpu.clone(),
                }),
                "1.0.0".to_owned(),
            )),
            cache: Arc::new(MemCache::default()),
            ctx_hash: Some([30; 32]),
        },
    )
    .unwrap();
    let (_p, term) = wait_terminal(&rx);
    assert!(matches!(term, JobEvent::Done(_)), "got {term:?}");
    assert!(used_cpu.load(Ordering::SeqCst));
    let emitted = events.lock().unwrap();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].provider, "cpu");
    assert_eq!(emitted[0].reason, AiChangeReason::CpuFallback);
    assert_eq!(
        emitted[0].model_id.as_deref(),
        Some("mediapipe-selfie-segmenter")
    );
}
