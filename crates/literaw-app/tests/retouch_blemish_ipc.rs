//! T-R02-07: `ret_blemish_detect`/`apply`, the R02 share of `ret_apply_auto` and its metrics,
//! on a synthetic face injected through `SkinBackend`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_ai::face::{Face, FaceId, FaceQuality, Keypoints6, PointN, Pose, RectN};
use literaw_app::ipc::error::{ErrorCode, IpcError, ParamValue};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobRegistry};
use literaw_app::ipc::retouch_blemish::{
    AllProposals, BlemishDetectResponse, BlemishDetection, BlemishKindDto, BlemishPlanes,
    DetectOptions, ProposalIds,
};
use literaw_app::ipc::retouch_skin::{LayerInput, SkinLevel, SkinSkipReason};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands::ParamsJson;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_app::session::skin::{SkinBackend, SkinPlane};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use literaw_retouch::blemish::source::FaceGrid;
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::{Value, json};

const SIDE: u32 = 512;
const FACE_W: f32 = 384.0;
const ACNE: [[u32; 2]; 3] = [[150, 150], [330, 180], [200, 340]];
const MOLE: [u32; 2] = [350, 330];

#[derive(Default)]
struct Backend {
    fair: bool,
    low_confidence: bool,
    /// Bumped to make earlier detections stale.
    input: AtomicU32,
    /// Blocks `blemish_planes` until a message arrives.
    gate: Option<Mutex<Receiver<()>>>,
}

fn planes(low_confidence: bool) -> BlemishPlanes {
    let n = (SIDE * SIDE) as usize;
    let (mut oklab, mut lab) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for y in 0..SIDE {
        for x in 0..SIDE {
            // Deterministic pore noise, so the local dispersion is not zero.
            let h = x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663);
            let noise = ((h >> 7) % 101) as f32 / 101.0 - 0.5;
            let inside = |c: [u32; 2]| {
                let (dx, dy) = (x.abs_diff(c[0]), y.abs_diff(c[1]));
                dx * dx + dy * dy <= 16
            };
            let (mut l, mut a, mut big_l) = (0.7 + 0.01 * noise, 15.0 + noise, 70.0 + noise);
            if ACNE.iter().any(|&c| inside(c)) {
                (l, a, big_l) = (l - 0.04, a + 10.0, big_l - 2.0);
            }
            if inside(MOLE) {
                (l, big_l) = (l - 0.25, big_l - 25.0);
            }
            oklab.push([l, 0.05, 0.05]);
            lab.push([f64::from(big_l), f64::from(a), 18.0]);
        }
    }
    BlemishPlanes {
        grid: FaceGrid {
            origin: [0, 0],
            size: [SIDE; 2],
            frame_size: [SIDE; 2],
            face_width: FACE_W,
        },
        owner_index: 0,
        oklab,
        lab,
        face_skin: vec![255; n],
        face_owner: vec![0; n],
        protect: vec![0; n],
        under_eye_l: vec![0; n],
        under_eye_r: vec![0; n],
        hair: None,
        low_confidence,
        model: "m@1.0.0".into(),
        capability: "full".into(),
    }
}

impl SkinBackend for Backend {
    fn face_skin(&self, _face: &Face) -> Option<SkinPlane> {
        Some(SkinPlane {
            low_confidence: self.low_confidence,
            ai: json!({"task": "face_parts", "classes": ["face_skin"],
                "model": "m@1.0.0", "capability": "full"}),
        })
    }

    fn measure(&self, _params: &DevelopParams) -> Vec<SkinMetrics> {
        vec![SkinMetrics {
            face_id: id(1),
            dark_circle_dl: 0.01,
            ..SkinMetrics::default()
        }]
    }

    fn blemish_key(&self, _params: &DevelopParams) -> Option<[u8; 32]> {
        Some([self.input.load(Ordering::SeqCst) as u8; 32])
    }

    fn blemish_planes(&self, _params: &DevelopParams, _face: &Face) -> Option<BlemishPlanes> {
        if let Some(gate) = &self.gate {
            let _ = gate.lock().unwrap().recv_timeout(Duration::from_mins(1));
        }
        Some(planes(self.low_confidence))
    }

    fn fairness_passed(&self) -> bool {
        self.fair
    }

    fn skin_area(&self, _face_id: &str) -> Option<f32> {
        Some(0.8)
    }
}

struct Events(mpsc::Sender<JobEvent>);
impl JobEventSink for Events {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

fn jobs() -> (JobRegistry, Receiver<JobEvent>) {
    let (send, events) = mpsc::channel();
    (JobRegistry::with_sink(Arc::new(Events(send))), events)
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
            w: 0.7,
            h: 0.7,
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

fn temp_dir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("literaw-r02-07-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open_in(dir: &Path, backend: Backend) -> (Arc<EditSession>, Arc<Backend>, Arc<SidecarWriter>) {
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
    let backend = Arc::new(backend);
    session.set_skin_backend(backend.clone());
    (session, backend, writer)
}

fn open(backend: Backend) -> (Arc<EditSession>, Arc<Backend>) {
    let (session, backend, _) = open_in(&temp_dir(), backend);
    (session, backend)
}

const OPTIONS: DetectOptions = DetectOptions {
    sensitivity: 50,
    keep_moles: true,
    keep_freckles: true,
};

fn detect(session: &Arc<EditSession>) -> BlemishDetection {
    let (jobs, events) = jobs();
    let faces = [face(1, 400.0)];
    let response = session
        .blemish_detect(&jobs, &faces, OPTIONS, None)
        .unwrap();
    match response {
        BlemishDetectResponse::Ready(done) => done,
        BlemishDetectResponse::Job { .. } => {
            wait_done(&events);
            match session
                .blemish_detect(&jobs, &faces, OPTIONS, None)
                .unwrap()
            {
                BlemishDetectResponse::Ready(done) => done,
                BlemishDetectResponse::Job { .. } => panic!("not cached"),
            }
        }
    }
}

fn wait_done(events: &Receiver<JobEvent>) {
    loop {
        match events.recv_timeout(Duration::from_mins(2)).unwrap() {
            JobEvent::Done(_) => return,
            JobEvent::Failed(_) => panic!("detection failed"),
            _ => {}
        }
    }
}

fn acne(detection: &BlemishDetection) -> Vec<String> {
    detection
        .proposals
        .iter()
        .filter(|p| p.kind == BlemishKindDto::Acne)
        .map(|p| p.id.clone())
        .collect()
}

fn layers(s: &EditSession) -> Vec<Value> {
    s.params().params.0["retouch"]["layers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn of_type(s: &EditSession, kind: &str) -> Vec<Value> {
    layers(s)
        .into_iter()
        .filter(|l| l["type"] == kind)
        .collect()
}

fn spots(s: &EditSession) -> Vec<Value> {
    of_type(s, "blemish")[0]["params"]["spots"]
        .as_array()
        .unwrap()
        .clone()
}

fn all() -> ProposalIds {
    ProposalIds::All(AllProposals::All)
}

fn path_of(error: &IpcError) -> String {
    match error.params.as_ref().and_then(|p| p.get("path")) {
        Some(ParamValue::Str(path)) => path.clone(),
        other => panic!("no path: {other:?}"),
    }
}

// TC-INT-BLM-002
#[test]
fn applied_and_deselected_spots_survive_reopen_and_redetection() {
    let dir = temp_dir();
    let (session, _, writer) = open_in(&dir, Backend::default());
    let found = detect(&session);
    let ids = acne(&found);
    assert_eq!(ids.len(), 3, "{:?}", found.proposals);
    // Detection alone changes nothing, and nothing is preselected before the fairness gate.
    assert!(layers(&session).is_empty());
    assert!(found.proposals.iter().all(|p| !p.selected));

    let before = session.version();
    let done = session
        .blemish_apply(
            &found.detection_id,
            &ProposalIds::Ids(ids[..2].to_vec()),
            &ids[2..],
        )
        .unwrap();
    assert_eq!((done.applied, done.layer_ids.len()), (2, 1));
    assert!(done.skipped_spots.is_empty());
    assert_eq!(done.params_version, before + 1);
    let layer = of_type(&session, "blemish").remove(0);
    assert_eq!(layer["auto"], false);
    assert_eq!(layer["face_ref"]["faceId"], id(1));
    assert_eq!(layer["params"]["amount"], 100);
    let saved = spots(&session);
    assert_eq!(saved.len(), 3);
    assert_eq!(saved.iter().filter(|s| s["src"].is_object()).count(), 2);

    session.close_and_flush(&writer, &dir);
    let (session, _, _) = open_in(&dir, Backend::default());
    assert_eq!(spots(&session), saved);
    let again = detect(&session);
    for (i, want) in [true, true, false].into_iter().enumerate() {
        let p = again.proposals.iter().find(|p| p.id == ids[i]).unwrap();
        assert_eq!(p.selected, want, "spot {i}");
    }

    // Nothing new to do keeps the version; turning a spot off and on is one step each.
    let version = session.version();
    let same = session
        .blemish_apply(&again.detection_id, &all(), &[])
        .unwrap();
    assert_eq!((same.applied, same.params_version), (0, version));
    let off = session
        .blemish_apply(&again.detection_id, &ProposalIds::Ids(vec![]), &ids[..1])
        .unwrap();
    assert_eq!(off.params_version, version + 1);
    assert_eq!(
        spots(&session)
            .iter()
            .filter(|s| s["selected"] == true)
            .count(),
        1
    );
    let on = session
        .blemish_apply(
            &again.detection_id,
            &ProposalIds::Ids(ids[..1].to_vec()),
            &[],
        )
        .unwrap();
    assert_eq!((on.applied, on.params_version), (1, version + 2));
}

trait CloseAndFlush {
    fn close_and_flush(self, writer: &SidecarWriter, dir: &Path);
}

impl CloseAndFlush for Arc<EditSession> {
    fn close_and_flush(self, writer: &SidecarWriter, dir: &Path) {
        drop(self);
        writer
            .flush(&dir.join("IMG_0001.RAF"), Duration::from_secs(10))
            .unwrap();
    }
}

// TC-INT-BLM-003
#[test]
fn auto_apply_follows_level_and_gate_and_keeps_manual_layers() {
    let faces = [face(1, 400.0)];
    let fair = || Backend {
        fair: true,
        ..Backend::default()
    };

    // Before the fairness gate nothing R02 is automatic (REQ-R02-17).
    let (closed, _) = open(Backend::default());
    closed
        .skin_apply_auto(&faces, SkinLevel::Natural, None, None)
        .unwrap();
    assert!(of_type(&closed, "blemish").is_empty());
    assert!(of_type(&closed, "dark_circle").is_empty());

    for (level, dark) in [
        (SkinLevel::Light, None),
        (SkinLevel::Natural, Some(30)),
        (SkinLevel::Studio, Some(50)),
    ] {
        let (session, _) = open(fair());
        let version = session.version();
        let done = session.skin_apply_auto(&faces, level, None, None).unwrap();
        assert_eq!(done.params_version, version + 1, "one transaction");
        let layer = of_type(&session, "blemish").remove(0);
        assert_eq!(layer["auto"], true);
        assert!(done.layer_ids.iter().any(|i| layer["id"] == i.as_str()));
        let saved = spots(&session);
        assert_eq!(saved.len(), 3, "the mole is never automatic");
        assert!(saved.iter().all(|s| s["kind"] == "acne"));
        let circle = of_type(&session, "dark_circle");
        assert_eq!(
            circle.first().map(|l| l["params"]["amount"].clone()),
            dark.map(Value::from)
        );
        let order: Vec<_> = layers(&session)
            .iter()
            .map(|l| l["type"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(order[0], "blemish", "{order:?}");
        assert_eq!(order.last().unwrap(), "skin_smooth", "{order:?}");
    }

    // A manual blemish layer stays as it is, and no second one appears.
    let (session, _) = open(fair());
    let found = detect(&session);
    session
        .blemish_apply(
            &found.detection_id,
            &ProposalIds::Ids(acne(&found)[..1].to_vec()),
            &[],
        )
        .unwrap();
    let manual = of_type(&session, "blemish");
    session
        .skin_apply_auto(&faces, SkinLevel::Studio, None, None)
        .unwrap();
    assert_eq!(of_type(&session, "blemish"), manual);
    assert_eq!(of_type(&session, "dark_circle").len(), 1);
}

fn upsert(kind: &str, layer_id: Option<&str>, params: Value) -> LayerInput {
    LayerInput {
        id: layer_id.map(str::to_owned),
        kind: kind.into(),
        params: ParamsJson(params),
        face_ref: None,
        ai: None,
        mask_ref: None,
        opacity: None,
        enabled: None,
    }
}

// TC-INT-BLM-004
#[test]
#[allow(clippy::too_many_lines)] // one scenario per argument
fn skips_stale_cancelled_and_bad_arguments() {
    let (session, backend) = open(Backend {
        fair: true,
        ..Backend::default()
    });
    let (registry, _events) = jobs();
    let faces = [face(1, 400.0), face(2, 80.0)];
    let detect_with = |options: DetectOptions, ids: Option<&[String]>| {
        session.blemish_detect(&registry, &faces, options, ids)
    };
    let error = session
        .blemish_detect(&registry, &[], OPTIONS, None)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NoFace);
    let loud = DetectOptions {
        sensitivity: 101,
        ..OPTIONS
    };
    assert_eq!(
        path_of(&detect_with(loud, None).unwrap_err()),
        "/sensitivity"
    );
    let error = detect_with(OPTIONS, Some(&[id(9)])).unwrap_err();
    assert_eq!(path_of(&error), "/faceIds/0");

    // Small faces are skipped by both paths; profile and occluded only by auto.
    let found = detect(&session);
    let (jobs2, events) = jobs();
    let two = session
        .blemish_detect(&jobs2, &faces, OPTIONS, None)
        .unwrap();
    assert!(matches!(two, BlemishDetectResponse::Job { .. }));
    wait_done(&events);
    let BlemishDetectResponse::Ready(two) = session
        .blemish_detect(&jobs2, &faces, OPTIONS, None)
        .unwrap()
    else {
        panic!("not cached")
    };
    assert_eq!(two.skipped.len(), 1);
    assert_eq!(two.skipped[0].reason, SkinSkipReason::FaceTooSmall);
    // Only the latest detection is kept.
    let error = session
        .blemish_apply(&found.detection_id, &all(), &[])
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);

    let first = two.proposals[0].id.clone();
    let apply = |ids: ProposalIds, off: &[String]| {
        session
            .blemish_apply(&two.detection_id, &ids, off)
            .unwrap_err()
    };
    let unknown = ProposalIds::Ids(vec!["000000000000".into()]);
    assert_eq!(path_of(&apply(unknown, &[])), "/proposalIds/0");
    let error = apply(all(), &["nope".into()]);
    assert_eq!(path_of(&error), "/deselectedIds/0");
    let error = apply(
        ProposalIds::Ids(vec![first.clone()]),
        std::slice::from_ref(&first),
    );
    assert_eq!(path_of(&error), "/deselectedIds");
    backend.input.fetch_add(1, Ordering::SeqCst);
    assert_eq!(apply(all(), &[]).code, ErrorCode::InvalidState);
    assert!(layers(&session).is_empty());

    let mut profile = face(3, 400.0);
    profile.quality.profile = true;
    let done = session
        .skin_apply_auto(&[profile], SkinLevel::Natural, None, None)
        .unwrap();
    assert!(
        done.skipped
            .iter()
            .any(|s| s.reason == SkinSkipReason::AiLowConfidence)
    );
    assert!(of_type(&session, "blemish").is_empty());

    // Upsert owns amount and dark circles, never spots; wrinkle is not v1.
    let error = session
        .skin_layer_upsert(&upsert("wrinkle", None, json!({})))
        .unwrap_err();
    assert_eq!(path_of(&error), "/layer/type");
    let error = session
        .skin_layer_upsert(&upsert("blemish", None, json!({"amount": 50})))
        .unwrap_err();
    assert_eq!(path_of(&error), "/layer/id");
    let again = detect(&session);
    session
        .blemish_apply(&again.detection_id, &ProposalIds::Ids(acne(&again)), &[])
        .unwrap();
    let layer_id = of_type(&session, "blemish")[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let error = session
        .skin_layer_upsert(&upsert("blemish", Some(&layer_id), json!({"spots": []})))
        .unwrap_err();
    assert_eq!(path_of(&error), "/layer/params/spots");
    let error = session
        .skin_layer_upsert(&upsert("blemish", Some(&layer_id), json!({"amount": 101})))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArg);
    session
        .skin_layer_upsert(&upsert("blemish", Some(&layer_id), json!({"amount": 40})))
        .unwrap();
    assert_eq!(of_type(&session, "blemish")[0]["params"]["amount"], 40);
    assert_eq!(spots(&session).len(), 3);

    let mut circle = upsert("dark_circle", None, json!({"amount": 25}));
    circle.face_ref = Some(ParamsJson(
        json!({"faceId": id(1), "bboxNorm": [0.1, 0.1, 0.7, 0.7]}),
    ));
    circle.ai = Some(ParamsJson(json!({"task": "face_parts",
        "classes": ["under_eye_l", "under_eye_r"], "model": "m@1.0.0", "capability": "full"})));
    session.skin_layer_upsert(&circle).unwrap();
    assert_eq!(of_type(&session, "dark_circle")[0]["params"]["amount"], 25);
}

// TC-INT-BLM-004
#[test]
fn a_cancelled_detection_is_not_kept() {
    let (release, gate) = mpsc::channel();
    let (session, _) = open(Backend {
        gate: Some(Mutex::new(gate)),
        ..Backend::default()
    });
    let (registry, events) = jobs();
    let faces = [face(1, 400.0)];
    let BlemishDetectResponse::Job { job_id } = session
        .blemish_detect(&registry, &faces, OPTIONS, None)
        .unwrap()
    else {
        panic!("cache hit on the first call")
    };
    registry.cancel(&job_id).unwrap();
    release.send(()).unwrap();
    let start = Instant::now();
    loop {
        match events.recv_timeout(Duration::from_mins(2)).unwrap() {
            JobEvent::Done(_) => panic!("cancelled job finished"),
            JobEvent::Cancelled(_) => break,
            _ => assert!(start.elapsed() < Duration::from_mins(2)),
        }
    }
    release.send(()).unwrap();
    let again = session
        .blemish_detect(&registry, &faces, OPTIONS, None)
        .unwrap();
    assert!(matches!(again, BlemishDetectResponse::Job { .. }));
}

// TC-INT-BLM-005
#[test]
fn metrics_count_healed_spots_and_area() {
    let (session, _) = open(Backend::default());
    let found = detect(&session);
    session
        .blemish_apply(&found.detection_id, &ProposalIds::Ids(acne(&found)), &[])
        .unwrap();
    let radii: f32 = spots(&session)
        .iter()
        .map(|s| (1.6 * s["r"].as_f64().unwrap() as f32).powi(2))
        .sum();
    let want = 100.0 * std::f32::consts::PI * radii / 0.8;
    let start = Instant::now();
    let metrics = loop {
        let metrics = session.skin_metrics().faces;
        if !metrics.is_empty() {
            break metrics;
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(metrics[0].blemish_healed, 3);
    assert!((metrics[0].heal_area_pct - want).abs() < 1e-3);
    assert!(metrics[0].wrinkle_factor.abs() < f32::EPSILON);
    assert!((metrics[0].dark_circle_dl - 0.01).abs() < f32::EPSILON);
}

static LOG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct LogSink;
impl std::io::Write for LogSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        LOG.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// TC-INT-BLM-006
#[test]
fn logs_and_debug_output_carry_no_coordinates_or_paths() {
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(|| LogSink)
            .finish(),
    )
    .unwrap();
    let dir = temp_dir();
    let (session, _, _) = open_in(&dir, Backend::default());
    let found = detect(&session);
    session
        .blemish_apply(&found.detection_id, &ProposalIds::Ids(acne(&found)), &[])
        .unwrap();
    let log = String::from_utf8_lossy(&LOG.lock().unwrap()).into_owned();
    assert!(log.contains("ret_blemish_detect done"), "{log}");
    let shown = format!("{log}{found:?}");
    for p in &found.proposals {
        for secret in [p.x.to_string(), p.y.to_string()] {
            assert!(!shown.contains(&secret), "coordinate in output");
        }
    }
    assert!(!log.contains(dir.to_str().unwrap()), "path in log");
}
