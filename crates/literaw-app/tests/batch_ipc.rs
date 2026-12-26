#![allow(clippy::expect_used, clippy::too_many_lines)]

use std::fmt::Write as _;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use literaw_app::commands::batch::{self, BatchState};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_core::settings::SettingsStore;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, load, sidecar_path};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

struct Sink(mpsc::Sender<JobEvent>);
impl JobEventSink for Sink {
    fn emit(&self, event: JobEvent) {
        self.0.send(event).expect("open event channel");
    }
}
impl LibrarySink for Sink {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);
impl Write for Log {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("log").extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// TC-INT-BAT-013
#[test]
fn batch_ipc_round_trip_keeps_unicode_paths_out_of_logs() {
    let log = Log::default();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .with_writer({
                let log = log.clone();
                move || log.clone()
            })
            .finish(),
    )
    .expect("log subscriber");

    let tmp = tempfile::tempdir().expect("tmp");
    let folder = tmp.path().join("Ảnh riêng");
    std::fs::create_dir(&folder).expect("folder");
    let image = |name| {
        let path = folder.join(name);
        std::fs::write(&path, b"fixture").expect("image");
        path
    };
    let src = image("Nguồn bí mật.ARW");
    let dst = image("Đích bí mật.ARW");
    let (tx, rx) = mpsc::channel();
    let sink = Arc::new(Sink(tx));
    let library = Library::open(tmp.path().join("index.db"), sink.clone()).expect("library");
    let source = library.open_path(&src).expect("source");
    let target = library
        .open_path(&dst)
        .expect("target")
        .image_id
        .expect("id");
    let jobs = JobRegistry::with_sink(sink);
    library.run_scan(jobs.start(JobKind::Scan), &source.folder_id, false);
    let source = source.image_id.expect("id");
    while rx.try_recv().is_ok() {}

    let write_source = |ev| {
        let sidecar = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {"filename": src.file_name().and_then(std::ffi::OsStr::to_str).expect("name"), "kind": "raw", "size": 7, "fast_hash": "fixture"},
            "params": {"exposure": {"ev": ev}}
        });
        std::fs::write(sidecar_path(&src), sidecar.to_string()).expect("source sidecar");
    };
    write_source(1.5);

    let settings_path = tmp.path().join("settings.json");
    let app = mock_builder()
        .manage(BatchState::default())
        .manage(library)
        .manage(jobs)
        .manage(Arc::new(SettingsStore::load(&settings_path)))
        .manage(SessionRegistry::default())
        .manage(Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO))))
        .invoke_handler(tauri::generate_handler![
            batch::batch_copy,
            batch::batch_paste,
            batch::batch_sync,
            batch::batch_undo
        ])
        .build(mock_context(noop_assets()))
        .expect("mock app");
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .expect("webview");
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
                .expect("url"),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize::<Value>().expect("JSON"))
    };

    let paste = |targets| json!({"request": {"targets": targets, "liquifyConfirmed": false}});
    let empty = invoke("batch_paste", paste(vec![target.clone()])).expect_err("empty clipboard");
    assert_eq!(empty["code"], "E_INVALID_ARG");
    let undo = invoke("batch_undo", json!({"batchId": "unknown"})).expect_err("unknown batch");
    assert_eq!(undo["code"], "E_NOT_FOUND");
    let oversized = invoke("batch_paste", paste(vec![target.clone(); 1501])).expect_err("limit");
    assert_eq!(oversized["params"]["path"], "targets");

    let copied =
        invoke("batch_copy", json!({"imageId": source, "groups": ["tone"]})).expect("copy");
    assert_eq!(copied["groups"], json!(["tone"]));
    assert!(copied["paths"].as_u64().expect("path count") > 0);
    assert_eq!(
        SettingsStore::load(settings_path).get().batch["copy_groups_last"],
        json!(["tone"])
    );

    // Paste keeps the clipboard snapshot, while sync reads the source again.
    write_source(2.0);
    let mut events = String::new();
    let mut wait_done = |job: Value, batch: &Value| {
        assert_eq!(job["jobId"], job["batchId"]);
        loop {
            let event = rx.recv_timeout(Duration::from_secs(10)).expect("job event");
            write!(events, "{event:?}").expect("event text");
            match event {
                JobEvent::Progress(progress) => assert_eq!(progress.kind, JobKind::BatchSync),
                JobEvent::Done(done) => {
                    assert_eq!(done.job_id.0, job["jobId"]);
                    assert_eq!(&done.summary["batchId"], batch);
                    assert_eq!(done.summary["ok"], 1);
                    return;
                }
                JobEvent::Failed(failed) => panic!("{failed:?}"),
                _ => {}
            }
        }
    };
    for (command, args, expected_ev) in [
        ("batch_paste", paste(vec![target.clone()]), 1.5),
        (
            "batch_sync",
            json!({"request": {"source": source, "targets": [target], "groups": ["tone"], "liquifyConfirmed": false}}),
            2.0,
        ),
    ] {
        let started = invoke(command, args).expect("start");
        let batch = started["batchId"].clone();
        wait_done(started, &batch);
        let read_target = || {
            load(&sidecar_path(&dst), "fixture", 7)
                .expect("load")
                .expect("sidecar")
                .doc
        };
        assert!((read_target().params.exposure.ev - expected_ev).abs() < f32::EPSILON);
        assert_eq!(read_target().meta.last_batch_id.as_deref(), batch.as_str());
        let undo = invoke("batch_undo", json!({"batchId": batch})).expect("undo");
        wait_done(undo, &batch);
        assert!(read_target().params.exposure.ev.abs() < f32::EPSILON);
    }
    assert_eq!(std::fs::read(dst).expect("original"), b"fixture");
    let logs = log.0.lock().expect("log");
    let logs = String::from_utf8_lossy(&logs);
    assert!(logs.contains("job_id="));
    for private in [
        "Ảnh riêng",
        "Nguồn bí mật",
        "Đích bí mật",
        &*tmp.path().to_string_lossy(),
        &source,
        &target,
    ] {
        assert!(!logs.contains(private), "log leaked {private}");
        if ![source.as_str(), target.as_str()].contains(&private) {
            assert!(!events.contains(private), "event leaked {private}");
        }
    }
}
