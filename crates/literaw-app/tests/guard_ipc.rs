//! T-R06-07: guard commands, `dev://guard-*` payloads, the limit report and the batch G-10.
#![allow(clippy::unwrap_used, clippy::too_many_lines)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use literaw_ai::face::{
    AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6, PointN, Pose, RectN,
};
use literaw_ai::parsing::{Capability, MaskSet};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_app::batch::SyncReport;
use literaw_app::commands::batch::{self, BatchState};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::retouch_faces::retouch_analysis_store;
use literaw_app::ipc::retouch_guardrails::{self, GuardEvent, GuardRule};
use literaw_app::ipc::retouch_skin::SkinLevel;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::skin::{SkinBackend, SkinPlane};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::develop::FeatureAnalysis;
use literaw_core::guard::resolve;
use literaw_core::mask::{coord::RenderRegion, stroke::GuideSource};
use literaw_core::params::{DevelopParams, Geometry, ParamStore, SourceKind, mask::MaskError};
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, sidecar_path};
use literaw_retouch::skin::metrics::SkinMetrics;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

const FACE: &str = "0000000000000001";
const WAIT: Duration = Duration::from_secs(5);

type Events = Arc<Mutex<Vec<GuardEvent>>>;

fn registry() -> (SessionRegistry, Events) {
    let sessions = SessionRegistry::default();
    let events = Events::default();
    let sink = Arc::clone(&events);
    sessions.bind_guard_events(Arc::new(move |e| sink.lock().unwrap().push(e)));
    (sessions, events)
}

struct NoGuide;

impl GuideSource for NoGuide {
    fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok(Vec::new())
    }
}

fn mock_face(id: u64, bbox: [f32; 4], too_small: bool) -> Face {
    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: bbox[0],
            y: bbox[1],
            w: bbox[2],
            h: bbox[3],
        },
        score: 0.99,
        presence: Some(0.99),
        keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
        landmarks: None,
        iod_px: if too_small { 8.0 } else { 120.0 },
        face_w_px: if too_small { 24.0 } else { 320.0 },
        face_h_px: if too_small { 30.0 } else { 380.0 },
        pose: Pose {
            roll_deg: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        quality: FaceQuality {
            too_small,
            ..FaceQuality::default()
        },
        roi_passes: 1,
    }
}

fn face() -> Face {
    mock_face(1, [0.1, 0.1, 0.5, 0.5], false)
}

/// Skin reads as heavily smoothed whenever a smoothing layer is on.
struct Plastic;

impl SkinBackend for Plastic {
    fn face_skin(&self, _face: &Face) -> Option<SkinPlane> {
        Some(SkinPlane {
            low_confidence: false,
            ai: json!({"task": "face_parts", "classes": ["face_skin"], "model": "m03@1", "capability": "cpu"}),
        })
    }

    fn measure(&self, params: &DevelopParams) -> Vec<SkinMetrics> {
        let amount = params
            .retouch
            .layers
            .iter()
            .find(|l| l["type"] == "skin_smooth")
            .and_then(|l| l["params"]["amount"].as_u64());
        amount.map_or_else(Vec::new, |amount| {
            vec![SkinMetrics {
                face_id: FACE.into(),
                trs: 0.2,
                trs_reliable: true,
                entropy_ratio: 0.6,
                chroma_var_ratio: 0.5,
                smoothing_pct: u8::try_from(amount).unwrap(),
                level_effective: 3,
                ..Default::default()
            }]
        })
    }
}

fn open(sessions: &SessionRegistry) -> Arc<EditSession> {
    sessions.open(EditSession::new(
        "s1",
        "portrait",
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            literaw_core::graph::Roi {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
            },
            1,
        ),
        mpsc::channel().0,
        |_| {},
    ));
    let session = sessions.get("s1").unwrap();
    session.set_skin_backend(Arc::new(Plastic));
    session
}

fn wait_for<T>(events: &Events, find: impl Fn(&GuardEvent) -> Option<T>) -> T {
    let end = std::time::Instant::now() + WAIT;
    loop {
        if let Some(found) = events.lock().unwrap().iter().find_map(&find) {
            return found;
        }
        assert!(std::time::Instant::now() < end, "guard event not sent");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn webview(sessions: SessionRegistry) -> tauri::WebviewWindow<tauri::test::MockRuntime> {
    let app = mock_builder()
        .manage(sessions)
        .invoke_handler(tauri::generate_handler![
            retouch_guardrails::guard_list,
            retouch_guardrails::guard_action,
            retouch_guardrails::guard_dismiss,
            retouch_guardrails::guard_apply_full
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .unwrap()
}

fn invoke(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    args: Value,
) -> Result<Value, Value> {
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| match body {
        InvokeResponseBody::Json(s) => serde_json::from_str(&s).unwrap(),
        InvokeResponseBody::Raw(_) => Value::Null,
    })
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// TC-INT-GRD-005
#[test]
fn commands_report_limits_reject_stale_state_and_keep_logs_clean() {
    let logs = Logs::default();
    let writer = logs.clone();
    // Global: the events come from the measure thread.
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish(),
    )
    .unwrap();

    let (sessions, events) = registry();
    let session = open(&sessions);
    let webview = webview(sessions);
    let list = |cmd: &str, args| invoke(&webview, cmd, args);

    // A missing session, and an empty list before anything is measured.
    let missing = list("guard_list", json!({"sessionId": "nope"})).unwrap_err();
    assert_eq!(missing["code"], "E_NOT_FOUND");
    let empty = list("guard_list", json!({"sessionId": "s1"})).unwrap();
    assert_eq!(empty["warnings"], json!([]));
    assert_eq!(empty["context"]["id"], "none");

    // Studio on a wedding caps the smoothing at the profile's values and reports it.
    let wedding = resolve(
        "wedding",
        Some(&json!({"retouch_level_default": 2, "default_smoothing_pct": 30})),
        None,
    )
    .context;
    session
        .retouch_apply_auto(&[face()], SkinLevel::Studio, None, None, &wedding)
        .unwrap();
    let skin = |s: &EditSession| {
        let params = s.params().params.0;
        params["retouch"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["type"] == "skin_smooth")
            .unwrap()["params"]["amount"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(skin(&session), 30);
    let (report_id, report) = wait_for(&events, |e| match e {
        GuardEvent::Limit(e) => Some((e.report_id.clone(), e.report.clone())),
        _ => None,
    });
    let item = report
        .items
        .iter()
        .find(|i| i.path.ends_with("/params/amount") && i.applied == 30)
        .unwrap();
    assert_eq!(item.requested, 50);
    assert!(item.reason_key.starts_with("common.guard.limit.reason_"));

    // The measured version raises warnings and bars.
    let changed = wait_for(&events, |e| match e {
        GuardEvent::Changed(e) => Some(e.clone()),
        _ => None,
    });
    assert_eq!(changed.params_version, session.version());
    wait_for(&events, |e| match e {
        GuardEvent::Meter(e) => (e.face_id == FACE).then_some(()),
        _ => None,
    });
    let listed = list("guard_list", json!({"sessionId": "s1"})).unwrap();
    let warnings = listed["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
    assert!(listed["meter"][0]["bars"]["skin"].is_number());
    let metrics = session.skin_metrics();
    assert_eq!(metrics.level, 3);
    assert!((metrics.plastic - (0.4 + 0.1 + 0.125)).abs() < 1e-6);

    // Apply in full writes the requested value once, as one step.
    let before = session.version();
    let applied = list(
        "guard_apply_full",
        json!({"sessionId": "s1", "reportId": report_id}),
    )
    .unwrap();
    assert_eq!(applied["paramsVersion"], before + 1);
    assert_eq!(skin(&session), 50);
    let again = list(
        "guard_apply_full",
        json!({"sessionId": "s1", "reportId": report_id}),
    )
    .unwrap_err();
    assert_eq!(again["code"], "E_INVALID_STATE");

    // Preview, then a commit of that version; a commit without one is refused.
    // The measure thread catches up with the new version; unchanged warnings send no event.
    let end = std::time::Instant::now() + WAIT;
    let g01 = loop {
        let listed = list("guard_list", json!({"sessionId": "s1"})).unwrap();
        let found = listed["warnings"].as_array().unwrap().iter().find(|w| {
            (w["rule"] == "G01" || w["rule"] == "G02")
                && w["actions"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("restore_texture"))
        });
        if let Some(found) = found {
            break found.clone();
        }
        assert!(std::time::Instant::now() < end, "no smoothing warning");
        std::thread::sleep(Duration::from_millis(10));
    };
    let args = |preview: bool, version: Option<u32>| {
        json!({"sessionId": "s1", "rule": g01["rule"], "faceId": g01["faceId"],
               "action": "restore_texture", "preview": preview, "expectedParamsVersion": version})
    };
    let preview = list("guard_action", args(true, None)).unwrap();
    assert!(!preview["diff"].as_array().unwrap().is_empty());
    let version = u32::try_from(preview["paramsVersion"].as_u64().unwrap()).unwrap();
    assert_eq!(version, session.version());
    let unversioned = list("guard_action", args(false, None)).unwrap_err();
    assert_eq!(unversioned["code"], "E_INVALID_ARG");
    let stale = list("guard_action", args(false, Some(version - 1))).unwrap_err();
    assert_eq!(stale["code"], "E_INVALID_STATE");
    let done = list("guard_action", args(false, Some(version))).unwrap();
    assert_eq!(done["paramsVersion"], version + 1);
    assert_eq!(done["diff"], preview["diff"]);

    // A dismissal of a warning that is not there.
    let gone = list(
        "guard_dismiss",
        json!({"sessionId": "s1", "rule": "G13", "faceId": FACE}),
    )
    .unwrap_err();
    assert_eq!(gone["code"], "E_INVALID_STATE");

    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("parameters limited"));
    for secret in [FACE, "bboxNorm", "portrait"] {
        assert!(!text.contains(secret), "log holds {secret}");
    }
}

struct Sink(mpsc::Sender<JobEvent>);

impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

impl LibrarySink for Sink {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

fn write_layers(path: &Path, layers: &[Value], context: &str) {
    let sidecar = json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {"filename": path.file_name().and_then(|s| s.to_str()).unwrap(), "kind": "raw", "size": 7, "fast_hash": "fixture"},
        "meta": {"context_id": context},
        "params": {}, "retouch": {"layers": layers}
    });
    std::fs::write(sidecar_path(path), sidecar.to_string()).unwrap();
}

fn face_set(faces: Vec<Face>) -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces,
        space: AnalysisSpace {
            width_px_full: 2000,
            height_px_full: 1500,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["mock@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    })
}

fn analysis_fixture() -> Arc<FeatureAnalysis> {
    Arc::new(FeatureAnalysis {
        key: [0; 32],
        source_size_l0: [2000, 1500],
        coords: Arc::new(GeomMap::of_image(
            &Geometry::default(),
            &SourceFrame {
                size: (2000, 1500),
                exif: 1,
                focal_35mm: None,
            },
            None,
        )),
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [0; 32],
            mask_w: 1,
            mask_h: 1,
            faces: Vec::new(),
            face_owner: None,
            global: std::collections::BTreeMap::default(),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    })
}

/// Syncs a confirmed amount 50 onto `targets` images of `context`; `manual` adds a hand-made
/// level 2 layer each target keeps. Returns the report and the G-10 events.
fn sync(targets: usize, context: &str, manual: bool) -> (SyncReport, Events, String) {
    let tmp = tempfile::tempdir().unwrap();
    let (tx, rx) = mpsc::channel();
    let sink = Arc::new(Sink(tx));
    let library = Library::open(tmp.path().join("index.db"), sink.clone()).unwrap();
    let paths: Vec<PathBuf> = (0..=targets)
        .map(|i| {
            let path = tmp.path().join(format!("{i:02}.ARW"));
            std::fs::write(&path, b"fixture").unwrap();
            path
        })
        .collect();
    let opened: Vec<_> = paths
        .iter()
        .map(|p| library.open_path(p).unwrap())
        .collect();
    let ids: Vec<String> = opened.iter().map(|o| o.image_id.clone().unwrap()).collect();
    let jobs = JobRegistry::with_sink(sink);
    library.run_scan(jobs.start(JobKind::Scan), &opened[0].folder_id, false);
    while rx.try_recv().is_ok() {}

    let (sessions, events) = registry();
    let app = mock_builder()
        .manage(library)
        .manage(jobs)
        .manage(Arc::new(SettingsStore::load(
            tmp.path().join("settings.json"),
        )))
        .manage(sessions)
        .manage(Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO))))
        .invoke_handler(tauri::generate_handler![batch::batch_sync])
        .build(mock_context(noop_assets()))
        .unwrap();
    let store = retouch_analysis_store(app.handle());
    app.manage(BatchState::with_retouch_analysis(store.clone()));
    for id in &ids {
        store.set(id, face_set(vec![face()]), analysis_fixture());
    }
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .unwrap();

    let layer = |amount: u8, auto: bool| {
        json!({
            "type": "skin_smooth", "id": format!("skin-{auto}"), "enabled": true, "auto": auto,
            "face_ref": {"faceId": FACE, "bboxNorm": [0.1, 0.1, 0.4, 0.4]},
            "ai": {"task": "face_parts", "classes": ["face_skin"], "model": "face-test"},
            "params": {"mode": "highpass", "amount": amount, "texture": 70, "dnb": 0}
        })
    };
    write_layers(&paths[0], &[layer(50, true)], "graduation");
    for path in &paths[1..] {
        // A layer of another face is retouch the sync keeps.
        let mut kept = layer(35, false);
        kept["face_ref"]["faceId"] = json!("0000000000000009");
        let layers = if manual { vec![kept] } else { Vec::new() };
        write_layers(path, &layers, context);
    }
    let started = invoke(
        &webview,
        "batch_sync",
        json!({"request": {
            "source": ids[0], "targets": ids[1..], "groups": ["retouch"], "liquifyConfirmed": false
        }}),
    )
    .unwrap();
    let job = started["jobId"].as_str().unwrap().to_owned();
    let report = loop {
        if let JobEvent::Done(done) = rx.recv_timeout(WAIT).unwrap()
            && done.job_id.0 == job
        {
            break serde_json::from_value(done.summary).unwrap();
        }
    };
    (report, events, job)
}

fn batches(events: &Events) -> Vec<(String, GuardRule, f32)> {
    events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            GuardEvent::Batch(e) => Some((e.batch_id.clone(), e.warning.rule, e.warning.value)),
            _ => None,
        })
        .collect()
}

// TC-INT-GRD-001
#[test]
fn g10_counts_only_graduation_images_that_end_at_level_2() {
    // The synced face is clamped to 20 (level 1), so only the kept manual layer reaches level 2.
    let (report, events, job) = sync(12, "graduation", true);
    assert_eq!(report.ok, 12);
    assert_eq!(batches(&events), [(job, GuardRule::G10, 12.0)]);

    assert!(batches(&sync(9, "graduation", true).1).is_empty());
    assert!(batches(&sync(12, "graduation", false).1).is_empty());
    assert!(batches(&sync(12, "wedding", true).1).is_empty());
}
