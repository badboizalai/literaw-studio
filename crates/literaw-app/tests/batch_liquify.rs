#![allow(
    clippy::expect_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::cast_possible_truncation
)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use literaw_ai::face::{
    AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT,
    Landmarks478, Point3N, PointN, Pose, RectN,
};
use literaw_ai::parsing::{Capability, MaskSet};
use literaw_ai::runtime::{Precision, ProviderClass};
use literaw_app::batch::SyncReport;
use literaw_app::commands::batch::{self, BatchState};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::retouch_faces::{RetouchAnalysisStore, retouch_analysis_store};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::develop::FeatureAnalysis;
use literaw_core::mask::{coord::RenderRegion, stroke::GuideSource};
use literaw_core::params::{DevelopParams, Geometry, mask::MaskError};
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, load, sidecar_path};
use literaw_retouch::liquify::{DecodedLiquifyLayer, validate_layer};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

#[allow(dead_code, clippy::many_single_char_names)]
#[path = "../../literaw-testkit/tests/fixtures/syn_face/faces.rs"]
mod syn_face;

const IMG_W: u32 = 1024;
const IMG_H: u32 = 1024;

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

fn syn_landmarks_normalized(variant_idx: u64) -> Landmarks478 {
    let syn = syn_face::variant(variant_idx, 0.0);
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

fn mock_face(id: u64, bbox: [f32; 4], quality: FaceQuality, with_landmarks: bool) -> Face {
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
        landmarks: with_landmarks.then(|| syn_landmarks_normalized(id % 3)),
        iod_px: if quality.too_small { 8.0 } else { 140.0 },
        face_w_px: if quality.too_small { 24.0 } else { 420.0 },
        face_h_px: if quality.too_small { 30.0 } else { 512.0 },
        pose: Pose {
            roll_deg: 0.0,
            yaw_deg: if quality.profile { 60.0 } else { 0.0 },
            pitch_deg: 0.0,
        },
        quality,
        roi_passes: 1,
    }
}

fn valid_face(id: u64, bbox: [f32; 4]) -> Face {
    mock_face(id, bbox, FaceQuality::default(), true)
}

fn face_set(faces: Vec<Face>) -> Arc<FaceSet> {
    Arc::new(FaceSet {
        faces,
        space: AnalysisSpace {
            width_px_full: IMG_W,
            height_px_full: IMG_H,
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
        source_size_l0: [IMG_W, IMG_H],
        coords: Arc::new(GeomMap::of_image(
            &Geometry::default(),
            &SourceFrame {
                size: (IMG_W, IMG_H),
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

fn liquify_face_layer(id: &str, face: &str, params: Value) -> Value {
    json!({
        "type": "liquify_face",
        "id": id,
        "enabled": true,
        "auto": false,
        "face_ref": {"faceId": face, "bboxNorm": [0.25, 0.25, 0.5, 0.5]},
        "params": params
    })
}

fn manual_liquify_layer(id: &str) -> Value {
    json!({
        "type": "liquify_manual",
        "id": id,
        "enabled": true,
        "auto": false,
        "params": {
            "grid_w": 8,
            "grid_h": 8,
            "codec": "f16q64+zstd+base64url",
            "data": "AAAA"
        }
    })
}

fn write_sidecar(path: &Path, layers: &[Value], context: &str, ev: f32) {
    let sidecar = json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {
            "filename": path.file_name().and_then(|s| s.to_str()).expect("name"),
            "kind": "raw",
            "size": 7,
            "fast_hash": "fixture"
        },
        "meta": {"context_id": context},
        "params": {"exposure": {"ev": ev}},
        "retouch": {"layers": layers}
    });
    std::fs::write(sidecar_path(path), sidecar.to_string()).expect("sidecar");
}

fn read_params(path: &Path) -> DevelopParams {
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
    store: RetouchAnalysisStore,
    images: Vec<(String, PathBuf)>,
}

impl Fixture {
    fn new(names: &[&str]) -> Self {
        let tmp = tempfile::tempdir().expect("tmp");
        let (tx, rx) = mpsc::channel();
        let sink = Arc::new(Sink(tx));
        let library = Library::open(tmp.path().join("index.db"), sink.clone()).expect("library");
        let mut images = Vec::new();
        let mut folder = String::new();
        for name in names {
            let path = tmp.path().join(name);
            std::fs::write(&path, b"fixture").expect("image");
            let opened = library.open_path(&path).expect("open");
            folder = opened.folder_id;
            images.push((opened.image_id.expect("id"), path));
        }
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
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .expect("webview");
        Self {
            _tmp: tmp,
            webview,
            rx,
            store,
            images,
        }
    }

    fn set_faces(&self, image_id: &str, faces: Vec<Face>) {
        self.store
            .set(image_id, face_set(faces), analysis_fixture());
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

// TC-INT-BAT-005
#[test]
fn sync_counts_targets_requires_confirmation_and_applies_only_single_face() {
    let fixture = Fixture::new(&[
        "source.ARW",
        "one_1.ARW",
        "one_2.ARW",
        "one_3.ARW",
        "one_4.ARW",
        "zero.ARW",
        "three.ARW",
    ]);
    let source = &fixture.images[0];
    let one_targets = &fixture.images[1..=4];
    let zero_target = &fixture.images[5];
    let three_target = &fixture.images[6];

    fixture.set_faces(&source.0, vec![valid_face(10, [0.2, 0.2, 0.4, 0.4])]);
    for (idx, (id, _)) in one_targets.iter().enumerate() {
        let fid = 21 + idx as u64;
        fixture.set_faces(id, vec![valid_face(fid, [0.15, 0.2, 0.4, 0.4])]);
    }
    fixture.set_faces(&zero_target.0, vec![]);
    fixture.set_faces(
        &three_target.0,
        vec![
            valid_face(31, [0.05, 0.2, 0.25, 0.25]),
            valid_face(32, [0.35, 0.2, 0.25, 0.25]),
            valid_face(33, [0.65, 0.2, 0.25, 0.25]),
        ],
    );

    write_sidecar(
        &source.1,
        &[
            liquify_face_layer(
                "src-liq",
                "000000000000000a",
                json!({
                    "eye_size": 12,
                    "face_width": -15,
                    "jaw_vline": 10,
                    "protect_lines": true
                }),
            ),
            manual_liquify_layer("src-manual"),
        ],
        "wedding",
        1.25,
    );
    for (_, path) in &fixture.images[1..] {
        write_sidecar(path, &[], "wedding", 0.0);
    }

    let target_ids: Vec<String> = fixture.images[1..]
        .iter()
        .map(|(id, _)| id.clone())
        .collect();

    // Unconfirmed sync must fail with E_INVALID_ARG{path: "groups"} and pre-counted 4 images / 4 faces.
    let err = fixture
        .invoke(
            "batch_sync",
            json!({"request": {
                "source": source.0,
                "targets": target_ids,
                "groups": ["tone", "liquify"],
                "liquifyConfirmed": false
            }}),
        )
        .expect_err("unconfirmed liquify must be rejected");
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["params"]["path"], "groups");
    assert_eq!(err["params"]["images"], 4.0);
    assert_eq!(err["params"]["faces"], 4.0);
    assert_eq!(err["params"]["level"], 15.0);

    // Nothing was modified when confirmation was not granted.
    for (_, path) in &fixture.images[1..] {
        let p = read_params(path);
        assert!(p.exposure.ev.abs() < f32::EPSILON);
        assert!(p.retouch.layers.is_empty());
    }

    // Confirmed sync applies tone to all 6, liquify_face only to the 4 single-face targets.
    let report = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": source.0,
                    "targets": target_ids,
                    "groups": ["tone", "liquify"],
                    "liquifyConfirmed": true
                }}),
            )
            .expect("confirmed sync"),
    );
    assert_eq!(report.ok, 6);
    assert_eq!(report.failed_count, 0);
    assert_eq!(report.skipped_count, 2);
    let skipped = serde_json::to_value(&report.skipped).expect("json");
    let skipped = skipped.as_array().expect("list");
    assert!(
        skipped
            .contains(&json!({"imageId": zero_target.0, "reason": "no_face", "group": "liquify"}))
    );
    assert!(skipped.contains(
        &json!({"imageId": three_target.0, "reason": "ambiguous_face", "group": "liquify"})
    ));

    for (idx, (_, path)) in one_targets.iter().enumerate() {
        let p = read_params(path);
        assert!((p.exposure.ev - 1.25).abs() < f32::EPSILON);
        assert_eq!(p.retouch.layers.len(), 1);
        let layer = &p.retouch.layers[0];
        assert_eq!(layer["type"], "liquify_face");
        assert_eq!(
            layer["face_ref"]["faceId"],
            format!("{:016x}", 21 + idx as u64)
        );
        let decoded = validate_layer(layer).expect("valid liquify_face layer");
        assert!(matches!(decoded, DecodedLiquifyLayer::Face(_)));
    }
    for (_, path) in [zero_target, three_target] {
        let p = read_params(path);
        assert!((p.exposure.ev - 1.25).abs() < f32::EPSILON);
        assert!(p.retouch.layers.is_empty());
    }

    // Re-syncing is a no-op (no duplicate History entry).
    let before_history = load(&sidecar_path(&one_targets[0].1), "fixture", 7)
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
                    "source": source.0,
                    "targets": target_ids,
                    "groups": ["tone", "liquify"],
                    "liquifyConfirmed": true
                }}),
            )
            .expect("resync"),
    );
    assert_eq!(again.ok, 6);
    assert_eq!(
        load(&sidecar_path(&one_targets[0].1), "fixture", 7)
            .expect("load")
            .expect("sidecar")
            .doc
            .history
            .len(),
        before_history
    );

    // Batch undo restores all 6 targets cleanly.
    let undone = fixture.report(
        fixture
            .invoke("batch_undo", json!({"batchId": report.batch_id}))
            .expect("undo"),
    );
    assert_eq!(undone.ok, 6);
    for (_, path) in &fixture.images[1..] {
        let p = read_params(path);
        assert!(p.exposure.ev.abs() < f32::EPSILON);
        assert!(p.retouch.layers.is_empty());
    }
}

// TC-INT-BAT-005
#[test]
fn paste_enforces_r05_r06_caps_preserves_manual_order_and_handles_ineligible_faces() {
    let fixture = Fixture::new(&[
        "source.ARW",
        "grad_capped.ARW",
        "profile_face.ARW",
        "no_analysis.ARW",
    ]);
    let source = &fixture.images[0];
    let capped = &fixture.images[1];
    let profile = &fixture.images[2];
    let missing = &fixture.images[3];

    fixture.set_faces(&source.0, vec![valid_face(1, [0.2, 0.2, 0.4, 0.4])]);
    fixture.set_faces(
        &capped.0,
        vec![
            valid_face(2, [0.2, 0.2, 0.4, 0.4]),
            mock_face(
                4,
                [0.65, 0.2, 0.25, 0.25],
                FaceQuality {
                    profile: true,
                    ..FaceQuality::default()
                },
                true,
            ),
        ],
    );
    fixture.set_faces(
        &profile.0,
        vec![mock_face(
            3,
            [0.2, 0.2, 0.4, 0.4],
            FaceQuality {
                profile: true,
                ..FaceQuality::default()
            },
            true,
        )],
    );

    write_sidecar(
        &source.1,
        &[liquify_face_layer(
            "strong",
            "0000000000000001",
            json!({
                "eye_size": 100,
                "face_width": -100,
                "jaw_vline": 80,
                "protect_lines": true
            }),
        )],
        "wedding",
        0.0,
    );
    let target_manual = manual_liquify_layer("dst-manual");
    write_sidecar(
        &capped.1,
        std::slice::from_ref(&target_manual),
        "graduation",
        0.0,
    );
    write_sidecar(&profile.1, &[], "wedding", 0.0);
    write_sidecar(&missing.1, &[], "wedding", 0.0);

    let copied = fixture
        .invoke(
            "batch_copy",
            json!({"imageId": source.0, "groups": ["liquify"]}),
        )
        .expect("copy liquify");
    assert_eq!(copied["groups"], json!(["liquify"]));

    let targets = vec![capped.0.clone(), profile.0.clone(), missing.0.clone()];
    let err = fixture
        .invoke(
            "batch_paste",
            json!({"request": {
                "targets": targets,
                "liquifyConfirmed": false
            }}),
        )
        .expect_err("unconfirmed paste must fail");
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["params"]["path"], "groups");
    assert_eq!(err["params"]["images"], 1.0);
    assert_eq!(err["params"]["faces"], 1.0);
    assert_eq!(err["params"]["level"], 100.0);

    let report = fixture.report(
        fixture
            .invoke(
                "batch_paste",
                json!({"request": {
                    "targets": targets,
                    "liquifyConfirmed": true
                }}),
            )
            .expect("confirmed paste"),
    );
    assert_eq!(report.ok, 3);
    assert_eq!(report.limited_count, 1);
    assert_eq!(report.limited, vec![capped.0.clone()]);
    let skipped = serde_json::to_value(&report.skipped).expect("json");
    let skipped = skipped.as_array().expect("list");
    assert!(
        skipped.contains(&json!({"imageId": profile.0, "reason": "no_face", "group": "liquify"}))
    );
    assert!(skipped.contains(
        &json!({"imageId": missing.0, "reason": "face_analysis_unavailable", "group": "liquify"})
    ));

    // Destination liquify_face is clamped by graduation context caps and placed before liquify_manual (DEC-074/117).
    let layers = read_params(&capped.1).retouch.layers;
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0]["type"], "liquify_face");
    assert_eq!(layers[1], target_manual);
    let DecodedLiquifyLayer::Face(clamped) =
        validate_layer(&layers[0]).expect("valid clamped layer")
    else {
        panic!("expected liquify_face");
    };
    assert!(clamped.eye_size < 100);
    assert!(clamped.face_width > -100);
    assert!(clamped.jaw_vline < 80);
}

// TC-INT-BAT-005
#[test]
fn ambiguous_source_with_two_liquify_faces_skips_liquify_only() {
    let fixture = Fixture::new(&["source.ARW", "target.ARW"]);
    let source = &fixture.images[0];
    let target = &fixture.images[1];

    fixture.set_faces(
        &source.0,
        vec![
            valid_face(1, [0.1, 0.2, 0.3, 0.3]),
            valid_face(2, [0.5, 0.2, 0.3, 0.3]),
        ],
    );
    fixture.set_faces(&target.0, vec![valid_face(3, [0.2, 0.2, 0.4, 0.4])]);
    write_sidecar(
        &source.1,
        &[
            liquify_face_layer("f1", "0000000000000001", json!({"eye_size": 20})),
            liquify_face_layer("f2", "0000000000000002", json!({"face_width": -20})),
        ],
        "wedding",
        0.75,
    );
    write_sidecar(&target.1, &[], "wedding", 0.0);

    let err = fixture
        .invoke(
            "batch_sync",
            json!({"request": {
                "source": source.0,
                "targets": [target.0],
                "groups": ["tone", "liquify"],
                "liquifyConfirmed": false
            }}),
        )
        .expect_err("unconfirmed");
    assert_eq!(err["code"], "E_INVALID_ARG");
    assert_eq!(err["params"]["images"], 0.0);
    assert_eq!(err["params"]["faces"], 0.0);

    let report = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": source.0,
                    "targets": [target.0],
                    "groups": ["tone", "liquify"],
                    "liquifyConfirmed": true
                }}),
            )
            .expect("confirmed"),
    );
    assert_eq!(report.ok, 1);
    assert_eq!(report.skipped_count, 1);
    assert_eq!(
        serde_json::to_value(&report.skipped).expect("json"),
        json!([{"imageId": target.0, "reason": "ambiguous_face", "group": "liquify"}])
    );
    let dst = read_params(&target.1);
    assert!((dst.exposure.ev - 0.75).abs() < f32::EPSILON);
    assert!(dst.retouch.layers.is_empty());
}

// TC-INT-BAT-005
#[test]
fn source_without_face_liquify_reports_no_face_and_keeps_other_groups() {
    let fixture = Fixture::new(&["source.ARW", "target.ARW"]);
    let source = &fixture.images[0];
    let target = &fixture.images[1];
    fixture.set_faces(&target.0, vec![valid_face(2, [0.2, 0.2, 0.4, 0.4])]);
    write_sidecar(&source.1, &[manual_liquify_layer("brush")], "wedding", 0.75);
    write_sidecar(&target.1, &[], "wedding", 0.0);

    let report = fixture.report(
        fixture
            .invoke(
                "batch_sync",
                json!({"request": {
                    "source": source.0,
                    "targets": [target.0],
                    "groups": ["tone", "liquify"],
                    "liquifyConfirmed": true
                }}),
            )
            .expect("confirmed"),
    );
    assert_eq!(report.ok, 1);
    assert_eq!(
        serde_json::to_value(&report.skipped).expect("json"),
        json!([{"imageId": target.0, "reason": "no_face", "group": "liquify"}])
    );
    let dst = read_params(&target.1);
    assert!((dst.exposure.ev - 0.75).abs() < f32::EPSILON);
    assert!(dst.retouch.layers.is_empty());
}
