//! SPEC-M04 T-M04-10 IPC and sidecar integration.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};

use literaw_ai::face::regions::{FACE_OVAL, IRIS_LEFT_CENTER, IRIS_RIGHT_CENTER};
use literaw_ai::face::{
    Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId, FaceQuality,
    FaceSet, Keypoints6, LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
};
use literaw_ai::parsing::{
    CLASS_FACE_SKIN, FaceParser, MULTICLASS_CLASSES, MULTICLASS_INPUT_SIZE, MULTICLASS_NUM_CLASSES,
    MaskClass, MaskSet, ParseError, PersonSegmenter, SEGMENTER_INPUT_SIZE,
};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use literaw_app::ipc::mask_ai::{
    FaceRef, MaskAiOptions, MaskAiTask, ParsingInput, resolve_reference, start_mask_job,
};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::analysis::parsing::PersonParsingPipeline;
use literaw_core::graph::{AiCachePort, CacheKey, Roi, develop::FeatureAnalysis};
use literaw_core::mask::ai_ref::{AiMaskState, FeatureAnalysisMaskSource, eval_ai_mask};
use literaw_core::mask::coord::{CoordMap, RenderRegion};
use literaw_core::mask::stroke::GuideSource;
use literaw_core::params::SourceKind;
use literaw_core::params::mask::{Mask, MaskError};
use literaw_io::sidecar::{
    SIDECAR_SCHEMA_JSON, SidecarDoc, SidecarWriter, SourceInfo, load, sidecar_path, write_atomic,
};
use literaw_telemetry::bundle::{BundleInput, BundleKind, preview};
use literaw_telemetry::redact::Redactor;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const SPACE: AnalysisSpace = AnalysisSpace {
    width_px_full: 16,
    height_px_full: 16,
    orientation: 1,
    lens_profile_hash: [0; 32],
};

struct Image(u8);

impl AnalysisSource for Image {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
        Ok(AnalysisImage {
            w: 16,
            h: 16,
            rgb8: vec![128; 16 * 16 * 3],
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

struct NeutralGrid;

impl CoordMap for NeutralGrid {
    fn s_to_o(&self, level: u8, px: [f32; 2]) -> [f32; 2] {
        px.map(|p| p * 2.0f32.powi(i32::from(level)) / 16.0)
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        [16, 16]
    }
}

impl GuideSource for NeutralGrid {
    fn oklab(&self, region: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok(vec![[0.6, 0.0, 0.0]; (region.w * region.h) as usize])
    }
}

fn m01_alpha(set: MaskSet, mask: &Mask) -> Vec<f32> {
    let cancel = CancellationToken::new();
    let analysis = FeatureAnalysis {
        key: [0; 32],
        source_size_l0: [16, 16],
        coords: Arc::new(NeutralGrid),
        guide: Arc::new(NeutralGrid),
        masks: Arc::new(set),
        faces: vec![],
    };
    let region = RenderRegion {
        level: 0,
        x: 0,
        y: 0,
        w: 16,
        h: 16,
    };
    let out = eval_ai_mask(
        mask,
        region,
        &NeutralGrid,
        &[[0.18; 3]; 256],
        &FeatureAnalysisMaskSource::ready(&analysis, &cancel),
    )
    .unwrap();
    assert_eq!(out.state, AiMaskState::Ok);
    out.alpha
}

struct EmptyPerson;

impl PersonSegmenter for EmptyPerson {
    fn model_id(&self) -> &'static str {
        "fixture-segmenter"
    }

    fn infer(
        &self,
        _: &[u8],
        _: u32,
        _: u32,
        _: &CancellationToken,
    ) -> Result<Vec<f32>, ParseError> {
        Ok(vec![
            0.0;
            (SEGMENTER_INPUT_SIZE * SEGMENTER_INPUT_SIZE) as usize
        ])
    }
}

struct FaceSkinModel;

impl FaceParser for FaceSkinModel {
    fn model_id(&self) -> &'static str {
        "fixture-multiclass"
    }

    fn classes(&self) -> &'static [&'static str] {
        &MULTICLASS_CLASSES
    }

    fn infer(&self, _: &[u8], _: &CancellationToken) -> Result<Vec<f32>, ParseError> {
        let mut pixel = [0.0; MULTICLASS_NUM_CLASSES];
        pixel[CLASS_FACE_SKIN] = 1.0;
        Ok(pixel.repeat((MULTICLASS_INPUT_SIZE * MULTICLASS_INPUT_SIZE) as usize))
    }
}

#[derive(Default)]
struct Cache(Mutex<HashMap<CacheKey, Vec<u8>>>);

impl AiCachePort for Cache {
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

fn face(id: u64, bbox: RectN) -> Face {
    Face {
        face_id: FaceId(id),
        bbox,
        score: 0.98,
        presence: None,
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: None,
        iod_px: 4.0,
        face_w_px: 8.0,
        face_h_px: 8.0,
        pose: Pose {
            roll_deg: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 0,
    }
}

fn input(seed: u8, faces: Vec<Face>, cache: Arc<Cache>) -> ParsingInput {
    ParsingInput {
        source: Arc::new(Image(seed)),
        faces: Arc::new(FaceSet {
            faces,
            space: SPACE,
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            models: vec![],
            timings_ms: literaw_ai::face::FaceTimings::default(),
            rejected_count: 0,
            impl_version: 1,
        }),
        pipeline: Arc::new(PersonParsingPipeline::new(
            None,
            Some((Arc::new(EmptyPerson), "fixture-segmenter@1".to_owned())),
        )),
        cache,
    }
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
                filename: "private.RAF".to_owned(),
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
                    w: 16,
                    h: 16,
                },
                1,
            ),
            stamp: "20270101T000000",
        },
        |_| {},
        |_| {},
        |_| {},
    )
    .unwrap();
    let session = sessions.get("s1").unwrap();
    (sessions, session)
}

fn run(
    session: &Arc<EditSession>,
    task: MaskAiTask,
    options: &MaskAiOptions,
    input: ParsingInput,
) -> Result<Value, ErrorCode> {
    let (tx, rx) = mpsc::channel();
    let jobs = JobRegistry::with_sink(Arc::new(Sink(tx)));
    let job = start_mask_job(session.clone(), &jobs, task, options, move |_| Ok(input))
        .map_err(|error| error.code)?;
    loop {
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            JobEvent::Done(done) => {
                assert_eq!(done.job_id, job);
                return Ok(done.summary);
            }
            JobEvent::Failed(failed) => return Err(failed.error.code),
            JobEvent::Cancelled(_) => return Err(ErrorCode::Cancelled),
            _ => {}
        }
    }
}

#[test]
fn sidecar_ai_capability_round_trips_and_legacy_masks_stay_absent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private.literaw.json");
    let mut raw = json!({
        "schema_version": 3,
        "source": {"filename":"private.RAF", "size":4, "fast_hash":"blake3:abcd", "kind":"raw"},
        "masks": [{"id":"m1", "type":"ai",
            "ai":{"task":"person", "classes":["person"], "model":"fixture@1"}}]
    });
    for capability in [None, Some("full"), Some("lite"), Some("cpu")] {
        let ai = raw["masks"][0]["ai"].as_object_mut().unwrap();
        if let Some(capability) = capability {
            ai.insert("capability".into(), json!(capability));
        }
        write_atomic(&path, &serde_json::to_vec(&raw).unwrap(), false).unwrap();
        let mut doc: SidecarDoc = load(&path, "blake3:abcd", 4).unwrap().unwrap().doc;
        let mask: Mask = serde_json::from_value(doc.params.masks[0].clone()).unwrap();
        doc.params.masks[0] = serde_json::to_value(mask).unwrap();
        write_atomic(
            &path,
            &serde_json::to_vec(&doc.to_value().unwrap()).unwrap(),
            false,
        )
        .unwrap();
        let reread = load(&path, "blake3:abcd", 4).unwrap().unwrap().doc;
        assert_eq!(
            reread.params.masks[0]["ai"]
                .get("capability")
                .and_then(Value::as_str),
            capability
        );
    }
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

// TC-INT-PARSE-006
#[test]
fn person_job_writes_one_reference_and_recomputes_after_cache_loss() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("private.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (_sessions, session) = open(&image, &writer);
    let cache = Arc::new(Cache::default());
    let summary = run(
        &session,
        MaskAiTask::Person,
        &MaskAiOptions::default(),
        input(1, vec![], cache.clone()),
    )
    .unwrap();
    assert_eq!(summary["kind"], "ai.mask");
    assert_eq!(summary["sessionId"], "s1");
    assert_eq!(summary["task"], "person");
    assert_eq!(summary["classes"], json!(["person"]));
    assert_eq!(summary["capability"], "reduced");
    assert_eq!(
        session.history_list().entries.last().unwrap().label_key,
        "common.history.mask_add"
    );
    writer.flush(&image, Duration::from_secs(5)).unwrap();
    let doc = load(&sidecar_path(&image), "blake3:abcd", 4)
        .unwrap()
        .unwrap()
        .doc;
    let mask = &doc.params.masks[0];
    assert_eq!(mask["id"], summary["maskId"]);
    assert_eq!(mask["ai"]["capability"], "lite");
    assert!(mask.get("face_ref").is_none());
    assert_ai_owner(mask);
    assert_eq!(
        run(
            &session,
            MaskAiTask::FaceParts,
            &MaskAiOptions::default(),
            input(2, vec![], cache.clone())
        ),
        Err(ErrorCode::NoFace)
    );

    let before = cache.0.lock().unwrap().values().next().unwrap().clone();
    let new_cache = Arc::new(Cache::default());
    run(
        &session,
        MaskAiTask::Person,
        &MaskAiOptions::default(),
        input(1, vec![], new_cache.clone()),
    )
    .unwrap();
    assert_eq!(
        new_cache.0.lock().unwrap().values().next().unwrap(),
        &before
    );
    let masks = literaw_ai::parsing::MaskSet::from_bytes(&before).unwrap();
    let plane = masks.plane(MaskClass::Person, None).unwrap();
    assert!(plane.data.iter().all(|&alpha| alpha == 0));
}

// TC-INT-PARSE-006
#[test]
#[allow(clippy::too_many_lines)] // one fixture through generation, save, reopen and A04
fn face_job_rebinds_second_face_and_recovers_reference_on_another_cache() {
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("private.RAF");
    let writer = Arc::new(SidecarWriter::start());
    let (sessions, session) = open(&image, &writer);
    let first = RectN {
        x: 0.0,
        y: 0.1,
        w: 0.5,
        h: 0.8,
    };
    let second = RectN {
        x: 0.55,
        y: 0.25,
        w: 0.4,
        h: 0.5,
    };
    let faces = || {
        [(1, first), (2, second)]
            .into_iter()
            .map(|(id, bbox)| {
                let mut f = face(id, bbox);
                let mut landmarks = Box::new(
                    [Point3N {
                        x: bbox.x + bbox.w * 0.5,
                        y: bbox.y + bbox.h * 0.5,
                        z: 0.0,
                    }; LANDMARK_COUNT],
                );
                for (i, &index) in (0u16..).zip(FACE_OVAL) {
                    let angle = f32::from(i) * std::f32::consts::TAU / 36.0;
                    landmarks[usize::from(index)].x += bbox.w * 0.45 * angle.cos();
                    landmarks[usize::from(index)].y += bbox.h * 0.45 * angle.sin();
                }
                landmarks[usize::from(IRIS_LEFT_CENTER)].x += bbox.w * 0.22;
                landmarks[usize::from(IRIS_RIGHT_CENTER)].x -= bbox.w * 0.22;
                f.landmarks = Some(landmarks);
                f
            })
            .collect()
    };
    let full_input = |cache| {
        let mut input = input(10, faces(), cache);
        input.pipeline = Arc::new(PersonParsingPipeline::new(
            Some((Arc::new(FaceSkinModel), "fixture-multiclass@1".to_owned())),
            None,
        ));
        input
    };
    let cache = Arc::new(Cache::default());
    let summary = run(
        &session,
        MaskAiTask::FaceParts,
        &MaskAiOptions {
            classes: Some(vec!["face_skin".to_owned(), "lips".to_owned()]),
            face_ref: Some(FaceRef {
                face_id: "0000000000000003".to_owned(),
                bbox_norm: [second.x, second.y, second.w, second.h],
            }),
        },
        full_input(cache.clone()),
    )
    .unwrap();
    assert_eq!(summary["kind"], "ai.mask");
    assert_eq!(summary["capability"], "full");
    assert_eq!(
        summary["classes"],
        json!(["face_skin", "lip_upper", "lip_lower"])
    );
    assert_eq!(session.history_list().entries.len(), 1);
    writer.flush(&image, Duration::from_secs(5)).unwrap();
    drop(session);
    sessions.close("s1");
    let (_reopened, session) = open(&image, &writer);
    let masks = session.params().params.0["masks"].clone();
    assert_eq!(masks[0]["face_ref"]["faceId"], "0000000000000002");
    assert_eq!(masks[0]["ai"]["capability"], "full");
    assert_ai_owner(&masks[0]);
    let saved: Mask = serde_json::from_value(masks[0].clone()).unwrap();
    let stored_bytes = cache.0.lock().unwrap().values().next().unwrap().clone();
    let stored = MaskSet::from_bytes(&stored_bytes).unwrap();
    let (restored, rebound) = resolve_reference(
        &session,
        &saved.base,
        &full_input(Arc::new(Cache::default())),
        &CancellationToken::new(),
    )
    .unwrap();
    assert_eq!(rebound, Some(FaceId(2)));
    assert_eq!(restored.to_bytes(), stored.to_bytes());
    let plane = restored
        .plane(MaskClass::FaceSkin, rebound.as_ref())
        .unwrap();
    assert!(plane.data.iter().any(|&alpha| alpha >= 128));
    assert_ne!(
        plane.data,
        restored
            .plane(MaskClass::FaceSkin, Some(&FaceId(1)))
            .unwrap()
            .data
    );
    let before = m01_alpha(stored, &saved);
    let after = m01_alpha(restored, &saved);
    assert!(before.iter().any(|&value| value >= 0.5));
    assert_eq!(after, before);
}

// TC-INT-PARSE-007
#[test]
#[allow(clippy::too_many_lines)] // parent proxy + child privacy assertion in one test
fn twenty_local_jobs_send_no_proxy_traffic() {
    const CHILD: &str = "LITERAW_PARSING_PRIVACY_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("literaw-20270101-1.jsonl");
        let crash = dir.path().join("20270101-panic.json");
        let image = dir.path().join("private.RAF");
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .with_ansi(false)
            .with_writer(Mutex::new(std::fs::File::create(&log).unwrap()))
            .try_init()
            .unwrap();
        std::fs::write(crash, r#"{"message":"simulated panic"}"#).unwrap();
        let writer = Arc::new(SidecarWriter::start());
        let (_sessions, session) = open(&image, &writer);
        let cache = Arc::new(Cache::default());
        for seed in 0..20 {
            let faces = vec![face(
                42,
                RectN {
                    x: 0.314_159,
                    y: 0.271_828,
                    w: 0.3,
                    h: 0.4,
                },
            )];
            run(
                &session,
                MaskAiTask::Person,
                &MaskAiOptions::default(),
                input(seed, faces, cache.clone()),
            )
            .unwrap();
        }
        assert_eq!(cache.0.lock().unwrap().len(), 20);
        let logs = std::fs::read_to_string(log).unwrap();
        assert_eq!(logs.matches("id=\"A03\"").count(), 20, "{logs}");
        let assert_private = |text: &str| {
            assert!(!text.contains(image.to_str().unwrap()));
            for secret in [
                "private.RAF",
                "0.314159",
                "0.271828",
                "landmarks",
                "skin_mean",
            ] {
                assert!(!text.contains(secret), "{secret} in {text}");
            }
        };
        assert_private(&logs);
        let bundle = preview(
            &BundleInput {
                logs_dir: dir.path().to_owned(),
                crash_dir: dir.path().to_owned(),
                app_version: "test".to_owned(),
                system: json!({}),
                settings: json!({}),
                redactor: Redactor::new([0; 16], None),
                include_minidump: false,
            },
            SystemTime::now(),
        )
        .unwrap();
        assert!(bundle.iter().any(|item| item.kind == BundleKind::Log));
        assert!(
            bundle
                .iter()
                .any(|item| item.kind == BundleKind::PanicReport)
        );
        for item in bundle {
            assert_private(&item.text_preview.unwrap());
        }
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "twenty_local_jobs_send_no_proxy_traffic",
            "--nocapture",
        ])
        .env(CHILD, "1");
    for var in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        child.env(var, &proxy).env(var.to_ascii_lowercase(), &proxy);
    }
    let output = child
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
