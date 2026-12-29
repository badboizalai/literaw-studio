//! SPEC-U08 `batch_match` over IPC: decode, solve, write, undo and private logs.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::too_many_lines)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use literaw_app::commands::batch::{self, BatchState};
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_color::primaries::REC2020;
use literaw_io::sidecar::{SidecarWriter, load, sidecar_path};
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

/// A 64×48 neutral scene at `gain`; `gain = None` blows out every photosite.
fn raw(gain: Option<f32>) -> Vec<u8> {
    let matrix = REC2020.xyz_to_rgb().unwrap();
    let cm = matrix
        .as_flattened()
        .iter()
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect::<Vec<u8>>();
    let mut dng = fixture::dng_tagged(1, &[], vec![(50721, 10, 9, cm)]);
    let count = u16::from_le_bytes([dng[8], dng[9]]);
    let strip = dng[10..]
        .chunks_exact(12)
        .take(usize::from(count))
        .find(|field| u16::from_le_bytes([field[0], field[1]]) == 273)
        .map(|field| u32::from_le_bytes([field[8], field[9], field[10], field[11]]) as usize)
        .expect("strip offset");
    for (i, pixel) in dng[strip..strip + 64 * 48 * 2]
        .chunks_exact_mut(2)
        .enumerate()
    {
        let (x, y) = (i % 64 / 2, i / 64 / 2);
        #[allow(clippy::cast_precision_loss)]
        let level = (4000 + (x * 13 + y * 17) % 8000) as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let value = gain.map_or(u16::MAX, |gain| (level * gain) as u16);
        pixel.copy_from_slice(&value.to_le_bytes());
    }
    dng
}

// TC-INT-BAT-013
#[test]
fn batch_match_ipc_writes_undoable_values_and_keeps_paths_out_of_logs() {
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
    let image = |name: &str, bytes: Vec<u8>| {
        let path = folder.join(name);
        std::fs::write(&path, bytes).expect("image");
        path
    };
    let paths: [PathBuf; 3] = [
        image("Tham chiếu bí mật.DNG", raw(Some(1.0))),
        image("Tối bí mật.DNG", raw(Some(0.5))),
        image("Cháy bí mật.DNG", raw(None)),
    ];
    let (tx, rx) = mpsc::channel();
    let sink = Arc::new(Sink(tx));
    let library = Library::open(tmp.path().join("index.db"), sink.clone()).expect("library");
    let folder_id = library.open_path(&paths[0]).expect("folder").folder_id;
    let [reference, dark, burnt] = paths
        .each_ref()
        .map(|p| library.open_path(p).expect("image").image_id.expect("id"));
    let jobs = JobRegistry::with_sink(sink);
    library.run_scan(jobs.start(JobKind::Scan), &folder_id, false);
    while rx.try_recv().is_ok() {}

    let app = mock_builder()
        .manage(BatchState::default())
        .manage(library)
        .manage(jobs)
        .manage(SessionRegistry::default())
        .manage(Arc::new(SidecarWriter::new(Arc::new(|| Duration::ZERO))))
        .invoke_handler(tauri::generate_handler![
            batch::batch_match,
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
    let request = |reference: &str, targets: Vec<String>, exposure: bool, wb: bool| {
        json!({"request": {
            "reference": reference, "targets": targets, "exposure": exposure, "wb": wb
        }})
    };

    for (args, path) in [
        (
            request(&reference, vec![dark.clone()], false, false),
            "exposure",
        ),
        (
            request(&reference, vec![dark.clone(); 1501], true, true),
            "targets",
        ),
        (
            request(&reference, vec![reference.clone()], true, true),
            "targets",
        ),
        (request("..", vec![dark.clone()], true, true), "reference"),
    ] {
        let error = invoke("batch_match", args).expect_err("invalid request");
        assert_eq!(error["code"], "E_INVALID_ARG");
        assert_eq!(error["params"]["path"], path);
    }

    let events = Mutex::new(String::new());
    let finish = |job: &Value| loop {
        let event = rx.recv_timeout(Duration::from_secs(20)).expect("job event");
        write!(events.lock().expect("events"), "{event:?}").expect("event text");
        match event {
            JobEvent::Done(done) => {
                assert_eq!(done.job_id.0, job["jobId"]);
                return Ok(done.summary);
            }
            JobEvent::Failed(failed) => return Err(format!("{failed:?}")),
            _ => {}
        }
    };
    let untouched = |path: &Path| !sidecar_path(path).exists();

    // A burnt reference fails the job before any image is written.
    let job = invoke(
        "batch_match",
        request(&burnt, vec![dark.clone()], true, true),
    )
    .expect("start");
    let failed = finish(&job).expect_err("burnt reference");
    assert!(failed.contains("InvalidArg"), "{failed}");
    assert!(paths.iter().all(|path| untouched(path)));

    let job = invoke(
        "batch_match",
        request(&reference, vec![dark.clone(), burnt.clone()], true, true),
    )
    .expect("start");
    assert_eq!(job["jobId"], job["batchId"]);
    let report = finish(&job).expect("match");
    assert_eq!(report["ok"], 1, "{report}");
    assert_eq!(
        report["skipped"],
        json!([{"imageId": burnt, "reason": "clipped", "group": null}])
    );
    assert!(untouched(&paths[0]) && untouched(&paths[2]));
    let size = std::fs::metadata(&paths[1]).expect("target").len();
    let read = || {
        let hash = literaw_core::raw::fast_hash_file(&paths[1]).expect("hash");
        load(&sidecar_path(&paths[1]), &hash.0, size)
            .expect("load")
            .expect("sidecar")
            .doc
    };
    let matched = read();
    assert!(
        (matched.params.exposure.ev - 1.0).abs() < 0.1,
        "{}",
        matched.params.exposure.ev
    );
    assert_eq!(
        matched.meta.last_batch_id.as_deref(),
        job["batchId"].as_str()
    );
    assert_eq!(std::fs::read(&paths[1]).expect("original"), raw(Some(0.5)));

    let undo = invoke("batch_undo", json!({"batchId": job["batchId"]})).expect("undo");
    assert_eq!(finish(&undo).expect("undo")["ok"], 1);
    assert!(read().params.exposure.ev.abs() < f32::EPSILON);

    let logs = log.0.lock().expect("log");
    let logs = String::from_utf8_lossy(&logs);
    let events = events.lock().expect("events");
    assert!(logs.contains("batch match") && logs.contains("job_id="));
    for private in ["Ảnh riêng", "bí mật", &*tmp.path().to_string_lossy()] {
        assert!(!logs.contains(private), "log leaked {private}");
        assert!(!events.contains(private), "event leaked {private}");
    }
    for id in [&reference, &dark, &burnt] {
        assert!(!logs.contains(id.as_str()), "log leaked an image id");
    }
}
