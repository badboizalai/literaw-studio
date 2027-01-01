#![allow(clippy::unwrap_used, clippy::too_many_lines)]

use std::fs;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use literaw_app::commands::batch::{self, BatchState};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::open::{OpenRequest, open_session};
use literaw_core::graph::Roi;
use literaw_core::params::{ResetScope, SourceKind};
use literaw_core::raw::fast_hash_file;
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::{SidecarWriter, SourceInfo, load, sidecar_path};
use serde_json::{Value, json};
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

/// A hang guard, not a latency check: the 49 fsynced sidecars take seconds on a busy disk and
/// send no job event meanwhile.
const EVENT_LIMIT: Duration = Duration::from_mins(1);

// TC-INT-BAT-006
#[test]
fn debounces_only_changed_paths_into_one_batch_and_cancels_pending_work() {
    scenario(None);
}

// TC-INT-BAT-006
#[test]
#[ignore = "timing; run on an idle machine with --release -- --ignored --nocapture"]
fn batch_reaches_49_sidecars_within_3s_of_last_edit() {
    scenario(Some(Duration::from_secs(3)));
}

fn scenario(latency_limit: Option<Duration>) {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("images");
    fs::create_dir(&folder).unwrap();
    let (tx, rx) = mpsc::channel();
    let sink = Arc::new(Sink(tx));
    let library = Library::open(tmp.path().join("index.db"), sink.clone()).unwrap();
    let jobs = JobRegistry::with_sink(sink);
    let file = |index| {
        let path = folder.join(format!("{index}.ARW"));
        fs::write(&path, format!("fixture-{index}")).unwrap();
        path
    };
    let primary = file(0);
    let source = library.open_path(&primary).unwrap();
    let files: Vec<_> = (1..50).map(file).collect();
    library.run_scan(jobs.start(JobKind::Scan), &source.folder_id, false);
    let ids: Vec<_> = files
        .iter()
        .map(|f| library.open_path(f).unwrap().image_id.unwrap())
        .collect();
    let primary_id = source.image_id.unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO)));
    let settings = Arc::new(SettingsStore::load(tmp.path().join("settings.json")));
    settings
        .apply_patch(&json!({"batch": {"copy_groups_last": ["tone", "crop", "masks"]}}))
        .unwrap();

    let app = mock_builder()
        .manage(BatchState::default())
        .manage(library)
        .manage(jobs.clone())
        .manage(sessions.clone())
        .manage(writer.clone())
        .manage(settings)
        .invoke_handler(tauri::generate_handler![
            batch::batch_auto_sync_set,
            batch::batch_auto_sync_get
        ])
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let invoke = |cmd: &str, args: Value| {
        get_ipc_response(
            &webview,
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
                .unwrap(),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize::<Value>().unwrap())
    };
    let set = |args| invoke("batch_auto_sync_set", args);
    let get = || invoke("batch_auto_sync_get", json!({})).unwrap();
    let enable = || set(json!({"enabled": true, "primary": primary_id, "targets": ids})).unwrap();
    assert_eq!(get()["enabled"], false);
    assert_eq!(
        set(json!({"enabled": true, "primary": primary_id, "targets": ids, "groups": ["liquify"]}))
            .unwrap_err()["code"],
        "E_INVALID_ARG"
    );
    assert_eq!(
        enable(),
        json!({"enabled": true, "primary": primary_id, "targets": 49, "groups": ["tone"]})
    );

    let open = |session_id: &str, image: &std::path::Path, image_id: &str| {
        let source = SourceInfo {
            filename: image.file_name().unwrap().to_string_lossy().into_owned(),
            size: fs::metadata(image).unwrap().len(),
            fast_hash: fast_hash_file(image).unwrap().0,
            kind: SourceKind::Raw,
            camera: None,
            orientation: None,
            extra: serde_json::Map::default(),
        };
        open_session(
            &sessions,
            &writer,
            OpenRequest {
                session_id: session_id.into(),
                image_id: image_id.into(),
                image,
                source,
                view: (
                    Roi {
                        x: 0,
                        y: 0,
                        w: 8,
                        h: 8,
                    },
                    0,
                ),
                stamp: "20261228T000000",
            },
            |_| {},
            |_| {},
            |_| {},
        )
        .unwrap();
        sessions.get(session_id).unwrap()
    };
    let other = open("other", &files[0], &ids[0]);
    let session = open("primary", &primary, &primary_id);
    let change = |patch: Value| session.set_params(&patch, None, None).unwrap();

    let mask = |id| json!({"id": id, "type": "radial", "c": [0.5, 0.5], "rx": 0.3, "ry": 0.2, "angle_deg": 0, "edge": 0});
    let target_mask = mask("target");
    other
        .set_params(
            &json!({"geometry": {"crop": {"angle": 3.0}}, "tone": {"contrast": 9}, "masks": [target_mask]}),
            None,
            None,
        )
        .unwrap();
    while rx.try_recv().is_ok() {}
    change(
        json!({"exposure": {"ev": 0.5}, "geometry": {"crop": {"angle": 6.0}}, "vibrance": 15, "masks": [mask("primary")]}),
    );
    change(json!({"tone": {"shadows": 12}}));
    assert!(rx.recv_timeout(Duration::from_millis(160)).is_err());
    let last_edit = Instant::now();
    change(json!({"exposure": {"ev": 1.5}}));
    assert!(rx.recv_timeout(Duration::from_millis(160)).is_err());
    let busy = sessions.gate().interacting();
    assert!(rx.recv_timeout(Duration::from_millis(220)).is_err());
    drop(busy);
    let wait_done = || loop {
        match rx.recv_timeout(EVENT_LIMIT).unwrap() {
            JobEvent::Progress(progress) => assert_eq!(progress.kind, JobKind::BatchAutosync),
            JobEvent::QueueChanged(queue) => assert!(
                queue
                    .0
                    .jobs
                    .iter()
                    .all(|j| j.kind != JobKind::BatchAutosync)
            ),
            JobEvent::Done(done) => {
                assert_eq!(done.summary["ok"], 49);
                // `JobHandle::finish` always sends one queue update after the terminal event.
                let trailing = rx.recv_timeout(EVENT_LIMIT).unwrap();
                assert!(matches!(trailing, JobEvent::QueueChanged(_)));
                break done.job_id.0;
            }
            JobEvent::Failed(failed) => panic!("{failed:?}"),
            _ => {}
        }
    };
    let batch_id = wait_done();
    let elapsed = last_edit.elapsed();
    println!(
        "TC-INT-BAT-006: 49 sidecars in {} ms from last edit",
        elapsed.as_millis()
    );
    assert!(
        latency_limit.is_none_or(|limit| elapsed < limit),
        "{elapsed:?}"
    );
    let read_doc = |path: &std::path::Path| {
        load(
            &sidecar_path(path),
            &fast_hash_file(path).unwrap().0,
            fs::metadata(path).unwrap().len(),
        )
        .unwrap()
        .unwrap()
        .doc
    };
    for path in &files {
        let doc = read_doc(path);
        let params = doc.params.to_sparse_json(SourceKind::Raw);
        assert_eq!(params["exposure"]["ev"], json!(1.5));
        assert_eq!(params["tone"]["shadows"], json!(12));
        assert!(params.get("vibrance").is_none());
        assert_eq!(
            doc.params.masks,
            if path == &files[0] {
                vec![target_mask.clone()]
            } else {
                vec![]
            }
        );
        assert_eq!(
            params.pointer("/geometry/crop/angle"),
            (path == &files[0]).then_some(&json!(3.0))
        );
        assert_eq!(doc.meta.last_batch_id.as_deref(), Some(batch_id.as_str()));
        assert_eq!(
            doc.history
                .entries
                .iter()
                .filter(|entry| entry.batch_id.is_some())
                .count(),
            1
        );
    }
    assert_eq!(other.params().params.0["tone"]["contrast"], json!(9));

    session.undo().unwrap();
    session.redo().unwrap();
    change(json!({"geometry": {"crop": {"angle": 7.0}}}));
    while let Ok(event) = rx.recv_timeout(Duration::from_millis(450)) {
        assert!(matches!(event, JobEvent::QueueChanged(_)));
    }
    assert_eq!(get()["targets"], 49);
    session
        .reset_params(&ResetScope::Path("/exposure/ev".into()))
        .unwrap();
    wait_done();
    assert!(read_doc(&files[1]).params.exposure.ev.abs() < f32::EPSILON);
    while rx.try_recv().is_ok() {}
    let saved = fs::read(sidecar_path(&files[1])).unwrap();
    change(json!({"exposure": {"ev": 2.0}}));
    assert_eq!(
        set(json!({"enabled": true, "primary": primary_id, "targets": [primary_id]})).unwrap()["enabled"],
        false
    );
    assert!(rx.recv_timeout(Duration::from_millis(450)).is_err());
    assert_eq!(fs::read(sidecar_path(&files[1])).unwrap(), saved);
    assert_eq!(get()["enabled"], false);
}
