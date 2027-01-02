#![allow(
    clippy::expect_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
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
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::develop::FeatureAnalysis;
use literaw_core::mask::{coord::RenderRegion, stroke::GuideSource};
use literaw_core::params::{DevelopParams, Geometry, mask::MaskError};
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, load, sidecar_path};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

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

fn layer(kind: &str, id: &str, face: &str, params: Value) -> Value {
    json!({
        "type": kind, "id": id, "enabled": true, "auto": kind != "lip_color",
        "face_ref": {"faceId": face, "bboxNorm": [0.1, 0.1, 0.4, 0.4]}, "params": params
    })
}

fn write_layers(path: &Path, layers: &[Value], context: &str, ev: f32) {
    let sidecar = json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {"filename": path.file_name().and_then(|s| s.to_str()).expect("name"), "kind": "raw", "size": 7, "fast_hash": "fixture"},
        "meta": {"context_id": context},
        "params": {"exposure": {"ev": ev}}, "retouch": {"layers": layers}
    });
    std::fs::write(sidecar_path(path), sidecar.to_string()).expect("sidecar");
}

fn params(path: &Path) -> DevelopParams {
    load(&sidecar_path(path), "fixture", 7)
        .expect("load")
        .expect("sidecar")
        .doc
        .params
}

struct Fixture {
    _tmp: tempfile::TempDir,
    webview: tauri::WebviewWindow<tauri::test::MockRuntime>,
    rx: mpsc::Receiver<JobEvent>,
    source: (String, PathBuf),
    target: (String, PathBuf),
    empty: (String, PathBuf),
}

impl Fixture {
    fn new(with_faces: bool) -> Self {
        let tmp = tempfile::tempdir().expect("tmp");
        let (tx, rx) = mpsc::channel();
        let sink = Arc::new(Sink(tx));
        let library = Library::open(tmp.path().join("index.db"), sink.clone()).expect("library");
        let image = |name| {
            let path = tmp.path().join(name);
            std::fs::write(&path, b"fixture").expect("image");
            let opened = library.open_path(&path).expect("open");
            ((opened.image_id.expect("id"), path), opened.folder_id)
        };
        let (source, folder) = image("source.ARW");
        let (target, _) = image("target.ARW");
        let (empty, _) = image("empty.ARW");
        let jobs = JobRegistry::with_sink(sink);
        library.run_scan(jobs.start(JobKind::Scan), &folder, false);
        while rx.try_recv().is_ok() {}
        let app = mock_builder()
            .manage(library)
            .manage(jobs)
            .manage(Arc::new(SettingsStore::load(
                tmp.path().join("settings.json"),
            )))
            .manage(SessionRegistry::default())
            .manage(Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO))))
            .invoke_handler(tauri::generate_handler![
                batch::batch_sync,
                batch::batch_copy,
                batch::batch_paste,
                batch::batch_undo
            ])
            .build(mock_context(noop_assets()))
            .expect("mock app");
        let store = retouch_analysis_store(app.handle());
        app.manage(BatchState::with_retouch_analysis(store.clone()));
        if with_faces {
            let analysis = analysis_fixture();
            store.set(
                &source.0,
                face_set(vec![
                    mock_face(1, [0.7, 0.7, 0.15, 0.15], false),
                    mock_face(2, [0.1, 0.1, 0.5, 0.5], false),
                ]),
                analysis.clone(),
            );
            store.set(
                &target.0,
                face_set(vec![
                    mock_face(3, [0.1, 0.1, 0.35, 0.35], false),
                    mock_face(4, [0.55, 0.15, 0.25, 0.25], false),
                    mock_face(5, [0.85, 0.85, 0.05, 0.05], true),
                ]),
                analysis.clone(),
            );
            store.set(&empty.0, face_set(vec![]), analysis);
        }
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .expect("webview");
        Self {
            _tmp: tmp,
            webview,
            rx,
            source,
            target,
            empty,
        }
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        get_ipc_response(
            &self.webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: if cfg!(windows) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .expect("url"),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize::<Value>().expect("JSON"))
    }

    fn report(&self, started: Value) -> SyncReport {
        loop {
            match self
                .rx
                .recv_timeout(Duration::from_secs(10))
                .expect("job event")
            {
                JobEvent::Done(done) => {
                    assert_eq!(done.job_id.0, started["jobId"]);
                    return serde_json::from_value(done.summary).expect("report");
                }
                JobEvent::Failed(failed) => panic!("{failed:?}"),
                _ => {}
            }
        }
    }
}

// TC-INT-BAT-004
#[test]
fn sync_limits_primary_face_layers_using_destination_context_and_preserves_lip_color() {
    let fixture = Fixture::new(true);
    let skin = |id, face, amount| {
        let mut skin = layer(
            "skin_smooth",
            id,
            face,
            json!({"mode":"highpass","amount":amount,"texture":70,"dnb":0}),
        );
        skin["ai"] = json!({"task":"face_parts","classes":["face_skin"],"model":"face-test","maskset_hash":"source-only"});
        skin
    };
    let source_lips = layer(
        "lip_color",
        "source-lip",
        "0000000000000002",
        json!({"saturation":5,"hue":0,"gloss":5}),
    );
    let target_lips = layer(
        "lip_color",
        "target-lip",
        "0000000000000003",
        json!({"saturation":18,"hue":0,"gloss":5}),
    );
    write_layers(
        &fixture.source.1,
        &[
            skin("small", "0000000000000001", 1),
            skin("large", "0000000000000002", 60),
            source_lips,
        ],
        "wedding",
        0.0,
    );
    write_layers(
        &fixture.target.1,
        std::slice::from_ref(&target_lips),
        "graduation",
        0.0,
    );
    let result = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": fixture.source.0, "targets": [fixture.target.0],
                    "groups": ["retouch"], "liquifyConfirmed": false
                }}),
            )
            .expect("sync"),
    );
    assert_eq!(result.failed_count, 0);
    assert_eq!(result.limited_count, 1);
    assert_eq!(result.limited, std::slice::from_ref(&fixture.target.0));
    let actual = params(&fixture.target.1).retouch.layers;
    assert_eq!(actual[0], target_lips);
    assert_eq!(actual.len(), 3);
    for (layer, dest) in actual[1..]
        .iter()
        .zip(["0000000000000003", "0000000000000004"])
    {
        assert_eq!(layer["type"], "skin_smooth");
        assert_eq!(layer["face_ref"]["faceId"], dest);
        assert_eq!(layer["params"]["amount"], 20);
        assert!(layer["ai"]["maskset_hash"].is_null());
    }
    // Re-syncing identical source/context is a no-op with no extra History entry.
    let before_history = load(&sidecar_path(&fixture.target.1), "fixture", 7)
        .expect("load")
        .expect("sidecar")
        .doc
        .history
        .len();
    let again = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": fixture.source.0, "targets": [fixture.target.0],
                    "groups": ["retouch"], "liquifyConfirmed": false
                }}),
            )
            .expect("resync"),
    );
    assert_eq!(again.ok, 1);
    assert_eq!(
        load(&sidecar_path(&fixture.target.1), "fixture", 7)
            .expect("load")
            .expect("sidecar")
            .doc
            .history
            .len(),
        before_history
    );
    let undone = fixture.report(
        fixture
            .invoke("batch_undo", json!({"batchId": result.batch_id}))
            .expect("undo"),
    );
    assert_eq!(undone.ok, 1);
    assert_eq!(params(&fixture.target.1).retouch.layers, [target_lips]);
}

// TC-INT-BAT-010
#[test]
fn amount_round_trips_through_sync_and_paste_and_reports_partial_retouch() {
    let fixture = Fixture::new(true);
    let blemish = |id, face, x, src| {
        layer(
            "blemish",
            id,
            face,
            json!({
                "amount": 40,
                "spots": [{"id": "0123456789ab", "x": x, "y": 0.2, "r": 0.01, "kind": "acne", "src": {"x": src, "y": 0.3}, "selected": true}]
            }),
        )
    };
    let src_blemish = blemish("src-spot", "0000000000000002", 0.3123, 0.4567);
    let dst_blemish = blemish("dst-spot", "0000000000000003", 0.6, 0.7);
    let dst_teeth = layer(
        "teeth_whiten",
        "dst-teeth",
        "0000000000000003",
        json!({"amount": 17}),
    );
    write_layers(
        &fixture.source.1,
        &[
            layer(
                "eye_enhance",
                "eyes",
                "0000000000000002",
                json!({"brighten":10,"vessel":4,"detail":0}),
            ),
            src_blemish,
        ],
        "wedding",
        1.5,
    );
    write_layers(
        &fixture.target.1,
        &[dst_blemish.clone(), dst_teeth.clone()],
        "wedding",
        0.0,
    );
    write_layers(&fixture.empty.1, &[], "wedding", 0.0);
    assert_eq!(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": fixture.source.0, "targets": [fixture.target.0], "groups": ["retouch"],
                    "liquifyConfirmed": false, "retouchScale": 1.51
                }})
            )
            .expect_err("invalid Amount")["params"]["path"],
        "retouchScale"
    );
    assert_eq!(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": fixture.source.0, "targets": [fixture.target.0], "groups": ["retouch"],
                    "liquifyConfirmed": false, "retouchScale": -0.1
                }})
            )
            .expect_err("negative Amount")["params"]["path"],
        "retouchScale"
    );
    let copied = fixture
        .invoke(
            "batch_copy",
            json!({"imageId": fixture.source.0, "groups": ["retouch"]}),
        )
        .expect("copy");
    assert_eq!(copied["groups"], json!(["retouch"]));
    for (command, scale, expected) in [
        ("batch_sync", 0.8, 8),
        ("batch_paste", 1.0, 10),
        ("batch_sync", 1.2, 12),
        ("batch_paste", 0.0, 0),
        ("batch_sync", 1.5, 15),
    ] {
        let request = if command == "batch_sync" {
            json!({"request": {
                "source": fixture.source.0, "targets": [fixture.target.0, fixture.empty.0],
                "groups": ["retouch", "tone"], "liquifyConfirmed": false, "retouchScale": scale
            }})
        } else {
            json!({"request": {
                "targets": [fixture.target.0, fixture.empty.0],
                "groups": ["retouch"], "liquifyConfirmed": false, "retouchScale": scale
            }})
        };
        let started = fixture.invoke(command, request).expect("start");
        let report = fixture.report(started);
        assert_eq!(report.ok, 2);
        assert_eq!(report.failed_count, 0);
        assert_eq!(report.skipped_count, 2);
        let skipped: Vec<_> = serde_json::to_value(report.skipped)
            .expect("JSON")
            .as_array()
            .expect("list")
            .clone();
        assert!(
            skipped
                .contains(&json!({"imageId":fixture.empty.0,"reason":"no_face","group":"retouch"}))
        );
        assert!(skipped.contains(
            &json!({"imageId":fixture.target.0,"reason":"blemish_unsupported","group":"retouch"})
        ));
        let raw_target = std::fs::read_to_string(sidecar_path(&fixture.target.1)).expect("read");
        assert!(!raw_target.contains("0.3123"));
        assert!(!raw_target.contains("0.4567"));
        let actual = params(&fixture.target.1).retouch.layers;
        assert_eq!(actual[0], dst_blemish);
        assert_eq!(actual[1], dst_teeth);
        assert_eq!(actual.len(), 4);
        for eyes in &actual[2..] {
            assert_eq!(eyes["type"], "eye_enhance");
            assert_eq!(eyes["params"]["brighten"], expected);
        }
        let empty = params(&fixture.empty.1);
        assert!(empty.retouch.layers.is_empty());
        assert!((empty.exposure.ev - 1.5).abs() < f32::EPSILON);
    }
}

// TC-INT-BAT-004
// TC-INT-BAT-010
#[test]
fn reports_unavailable_face_analysis_and_preserves_manual_and_mask_layers() {
    let unavailable = Fixture::new(false);
    let target_lip = layer(
        "lip_color",
        "keep-lip",
        "0000000000000003",
        json!({"saturation": 10, "hue": 0, "gloss": 10}),
    );
    write_layers(
        &unavailable.source.1,
        &[layer(
            "teeth_whiten",
            "teeth",
            "0000000000000002",
            json!({"amount": 20}),
        )],
        "wedding",
        1.25,
    );
    write_layers(
        &unavailable.target.1,
        std::slice::from_ref(&target_lip),
        "wedding",
        0.0,
    );
    let report = unavailable.report(
        unavailable
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": unavailable.source.0, "targets": [unavailable.target.0],
                    "groups": ["tone", "retouch"], "liquifyConfirmed": false
                }}),
            )
            .expect("sync"),
    );
    assert_eq!(report.ok, 1);
    assert_eq!(report.failed_count, 0);
    assert_eq!(report.skipped_count, 1);
    assert_eq!(
        serde_json::to_value(&report.skipped).expect("JSON"),
        json!([{"imageId": unavailable.target.0, "reason": "face_analysis_unavailable", "group": "retouch"}])
    );
    let dst = params(&unavailable.target.1);
    assert!((dst.exposure.ev - 1.25).abs() < f32::EPSILON);
    assert_eq!(dst.retouch.layers, [target_lip]);

    // All R01-R04 non-blemish face-linked types transfer and respect corporate caps, while
    // mask-only skin_smooth and dnb_manual stay untouched.
    let fixture = Fixture::new(true);
    let mask_skin = json!({
        "type": "skin_smooth", "id": "mask-skin", "enabled": true, "auto": false,
        "mask": {"ref": "m1"},
        "params": {"mode": "highpass", "amount": 55, "texture": 70, "dnb": 0}
    });
    let dnb_manual = json!({
        "type": "dnb_manual", "id": "manual-dnb", "enabled": true, "auto": false,
        "params": {"skin_only": true, "strokes": []}
    });
    let mut dark_circle = layer(
        "dark_circle",
        "dc",
        "0000000000000002",
        json!({"amount": 50}),
    );
    dark_circle["ai"] = json!({"task":"face_parts","classes":["under_eye_l","under_eye_r"],"model":"m@1","capability":"cpu"});
    let mut skin_even = layer(
        "skin_even",
        "even",
        "0000000000000002",
        json!({"amount": 50, "keep_flush": 40, "body_match": 20}),
    );
    skin_even["ai"] =
        json!({"task":"face_parts","classes":["face_skin"],"model":"m@1","capability":"cpu"});
    let mut skin_redness = layer(
        "skin_redness",
        "red",
        "0000000000000002",
        json!({"amount": 50, "keep_flush": 40}),
    );
    skin_redness["ai"] =
        json!({"task":"face_parts","classes":["face_skin"],"model":"m@1","capability":"cpu"});
    let mut skin_tone = layer(
        "skin_tone",
        "tone",
        "0000000000000002",
        json!({"preset": "cream", "amount": 50, "apply_to": "all_skin"}),
    );
    skin_tone["ai"] =
        json!({"task":"face_parts","classes":["face_skin"],"model":"m@1","capability":"cpu"});
    let teeth = layer(
        "teeth_whiten",
        "teeth",
        "0000000000000002",
        json!({"amount": 40}),
    );
    write_layers(
        &fixture.source.1,
        &[
            mask_skin.clone(),
            dnb_manual.clone(),
            dark_circle,
            skin_even,
            skin_redness,
            skin_tone,
            teeth,
        ],
        "wedding",
        0.0,
    );
    write_layers(
        &fixture.target.1,
        &[mask_skin.clone(), dnb_manual.clone()],
        "corporate",
        0.0,
    );
    let limited = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": fixture.source.0, "targets": [fixture.target.0],
                    "groups": ["retouch"], "liquifyConfirmed": false, "retouchScale": 1.0
                }}),
            )
            .expect("sync"),
    );
    assert_eq!(limited.ok, 1);
    assert_eq!(limited.limited_count, 1);
    let layers = params(&fixture.target.1).retouch.layers;
    assert_eq!(layers[0], mask_skin);
    assert_eq!(layers[1], dnb_manual);
    // 2 valid faces x 5 eligible layers = 10 synced layers + 2 preserved = 12.
    assert_eq!(layers.len(), 12);
    assert!(
        layers[2..]
            .iter()
            .filter(|l| l["type"] == "teeth_whiten")
            .all(|l| l["params"]["amount"] == 25)
    );
    assert!(
        layers[2..]
            .iter()
            .all(|l| l["face_ref"]["faceId"] != "0000000000000005")
    );
}
