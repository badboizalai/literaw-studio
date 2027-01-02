//! SPEC-P12 job integration through F04 events, IPC commands and the file encoders.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use literaw_app::export::develop::mount_export;
use literaw_app::export::job::{
    DecodedExport, ExportImage, ExportPause, ExportRenderer, ExportRunner, start,
    start_with_settings,
};
use literaw_app::export::pause::ExportPrompts;
use literaw_app::export::pipeline::DeferredEncoder;
use literaw_app::ipc::commands;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobPauseReason, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::profiles::commands::ProfilesDir;
use literaw_app::session::edit_session::EditSession;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use literaw_core::settings::SettingsStore;
use literaw_io::export::ExportSettings;
use literaw_io::export::encode::png::PngEncoder;
use literaw_io::export::encode::{Encoder, RowInfo, RowSink};
use literaw_io::export::metadata::{EncodedMetadata, SourceMeta};
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SourceInfo, sidecar_path};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(5);
const LOW_RAM: u64 = 2_000_000_000;
const HIGH_RAM: u64 = 4_000_000_000;

struct Events(Sender<(Instant, JobEvent)>);

impl JobEventSink for Events {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send((Instant::now(), event));
    }
}

impl LibrarySink for Events {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

fn jobs() -> (JobRegistry, Receiver<(Instant, JobEvent)>) {
    let (tx, rx) = channel();
    (JobRegistry::with_sink(Arc::new(Events(tx))), rx)
}

fn images(total: u32) -> Vec<ExportImage> {
    (0..total)
        .map(|i| ExportImage::new(i.to_string(), DevelopParams::defaults_for(SourceKind::Raw)))
        .collect()
}

fn png_rows(
    dir: &Path,
    id: &str,
    value: u8,
    height: u32,
    cancel: &CancellationToken,
) -> DeferredEncoder<PngEncoder> {
    let settings: ExportSettings = serde_json::from_value(json!({
        "format": {"kind": "png", "bits": "8"},
        "colorSpace": "srgb",
        "destination": {"kind": "sameAsSource"}
    }))
    .unwrap();
    let enc = PngEncoder::new_temp(
        dir,
        &format!("{id}.png"),
        &settings,
        &[],
        &EncodedMetadata::default(),
    )
    .unwrap();
    let mut sink = DeferredEncoder::new(enc, cancel.clone());
    sink.begin(RowInfo {
        width: 1,
        height,
        channels: 3,
        bits: 8,
    })
    .unwrap();
    sink.push_band(0, 1, &[value; 3]).unwrap();
    sink.finish().unwrap();
    sink
}

fn pixels(dir: &Path, id: &str) -> [u8; 3] {
    let file = File::open(dir.join(format!("{id}.png"))).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut rgb = [0; 3];
    reader.next_frame(&mut rgb).unwrap();
    rgb
}

fn first_pixel(dir: &Path, id: &str) -> [u8; 3] {
    let file = File::open(dir.join(format!("{id}.png"))).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert!(info.buffer_size() >= 3);
    [buf[0], buf[1], buf[2]]
}

fn done(events: &Receiver<(Instant, JobEvent)>) -> serde_json::Value {
    loop {
        match events.recv_timeout(WAIT).unwrap().1 {
            JobEvent::Done(done) => return done.summary,
            JobEvent::Failed(failed) => panic!("unexpected terminal event {failed:?}"),
            JobEvent::Cancelled(_) => panic!("unexpected cancellation"),
            _ => {}
        }
    }
}

// TC-INT-EXP-001
#[test]
fn batch_uses_captured_session_and_sidecar_params_after_edits() {
    let (registry, events) = jobs();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().to_owned();
    let session = EditSession::new(
        "session",
        "4",
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            Roi {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            },
            1,
        ),
        channel().0,
        |_| {},
    );
    let mut input = images(10);
    session
        .set_params(&json!({"vibrance": 12}), None, None)
        .unwrap();
    input[4] = ExportImage::from_session(&session);
    let path = dir.path().join("closed.raw");
    let source: SourceInfo = serde_json::from_value(json!({
        "filename": "closed.raw", "size": 1, "fast_hash": "source", "kind": "raw"
    }))
    .unwrap();
    let write_sidecar = |vibrance| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": source,
            "params": {"vibrance": vibrance}
        });
        fs::write(sidecar_path(&path), doc.to_string()).unwrap();
    };
    write_sidecar(12);
    input[5] = ExportImage::from_sidecar("5".into(), &path, &source).unwrap();
    let (release, wait) = channel();
    let started = start(
        &registry,
        input,
        HIGH_RAM,
        |_, _| Ok(()),
        move |image, (), cancel| {
            if image.image_id() == "4" {
                wait.recv_timeout(WAIT).unwrap();
            }
            let value = if image.params().vibrance == 12 {
                120
            } else {
                0
            };
            Ok(Some(
                png_rows(&dest, image.image_id(), value, 1, cancel).pending(),
            ))
        },
    )
    .unwrap();
    assert_eq!(started.total, 10);
    session
        .set_params(&json!({"vibrance": 24}), None, None)
        .unwrap();
    write_sidecar(24);
    release.send(()).unwrap();

    let mut previous = None;
    let summary = loop {
        let (now, event) = events.recv_timeout(WAIT).unwrap();
        match event {
            JobEvent::Progress(progress) => {
                assert_eq!(progress.kind, JobKind::ExportBatch);
                assert_eq!(progress.job_id, started.job_id);
                assert_eq!(progress.total, 10);
                assert!(progress.current.is_some());
                if let Some(last) = previous {
                    assert!(now - last >= Duration::from_millis(100));
                }
                previous = Some(now);
            }
            JobEvent::Done(done) => break done.summary,
            JobEvent::Failed(failed) => panic!("unexpected terminal event {failed:?}"),
            _ => {}
        }
    };
    assert!(previous.is_some());
    assert_eq!(summary["ok"], 10);
    assert_eq!(pixels(dir.path(), "4"), [120; 3]);
    assert_eq!(pixels(dir.path(), "5"), [120; 3]);
}

// TC-INT-EXP-006
#[test]
fn decode_and_encoder_errors_keep_other_outputs_and_clean_up_temps() {
    let (registry, events) = jobs();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().to_owned();
    start(
        &registry,
        images(20),
        HIGH_RAM,
        |image, _| match image.image_id() {
            "2" | "5" => Err(ErrorCode::DecodeCorrupt),
            _ => Ok(()),
        },
        move |image, (), cancel| {
            let height = if image.image_id() == "11" { 2 } else { 1 };
            Ok(Some(
                png_rows(&dest, image.image_id(), 65, height, cancel).pending(),
            ))
        },
    )
    .unwrap();
    let summary = done(&events);
    assert_eq!(summary["ok"], 17);
    assert_eq!(summary["skipped"], json!([]));
    assert_eq!(
        summary["failed"],
        json!([
            {"imageId": "2", "code": "E_DECODE_CORRUPT"},
            {"imageId": "5", "code": "E_DECODE_CORRUPT"},
            {"imageId": "11", "code": "E_UNKNOWN"}
        ])
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 17);
    for i in (0..20).filter(|i| ![2, 5, 11].contains(i)) {
        assert_eq!(pixels(dir.path(), &i.to_string()), [65; 3]);
    }
}

// TC-INT-EXP-008
#[test]
fn cancel_discards_the_in_flight_file_and_keeps_committed_outputs() {
    let (registry, events) = jobs();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().to_owned();
    let (entered, active) = channel();
    let response = start(
        &registry,
        images(50),
        LOW_RAM,
        |_, _| Ok(()),
        move |image, (), cancel| {
            let pending = png_rows(&dest, image.image_id(), 79, 1, cancel).pending();
            if image.image_id() == "6" {
                entered.send(()).unwrap();
                wait_for_cancel(cancel);
            }
            Ok(Some(pending))
        },
    )
    .unwrap();
    active.recv_timeout(WAIT).unwrap();
    assert!(dir.path().join(".6.png.literaw-tmp").is_file());
    let before = Instant::now();
    registry.cancel(&response.job_id).unwrap();
    loop {
        match events.recv_timeout(Duration::from_secs(2)).unwrap().1 {
            JobEvent::Cancelled(cancelled) => {
                assert_eq!(cancelled.job_id, response.job_id);
                break;
            }
            JobEvent::Failed(_) | JobEvent::Done(_) => panic!("expected cancellation"),
            _ => {}
        }
    }
    assert!(before.elapsed() <= Duration::from_secs(2));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 6);
    for i in 0..6 {
        assert_eq!(pixels(dir.path(), &i.to_string()), [79; 3]);
    }
}

fn wait_for_cancel(cancel: &CancellationToken) {
    tauri::async_runtime::block_on(async {
        tokio::time::timeout(WAIT, cancel.cancelled())
            .await
            .unwrap();
    });
}

struct MockExportApp {
    app: tauri::App<tauri::test::MockRuntime>,
    webview: tauri::WebviewWindow<tauri::test::MockRuntime>,
    events: Receiver<(Instant, JobEvent)>,
    jobs: JobRegistry,
    sessions: SessionRegistry,
    library: Library,
}

impl MockExportApp {
    fn new(tmp: &Path, runner: ExportRunner) -> Self {
        Self::mounted(tmp, |app| {
            app.manage(runner);
        })
    }

    fn mounted(
        tmp: &Path,
        mount: impl FnOnce(&tauri::AppHandle<tauri::test::MockRuntime>),
    ) -> Self {
        let (tx, events) = channel();
        let sink = Arc::new(Events(tx));
        let library = Library::open(tmp.join("index.db"), sink.clone()).unwrap();
        let jobs = JobRegistry::with_sink(sink);
        let sessions = SessionRegistry::default();
        let app = mock_builder()
            .manage(sessions.clone())
            .manage(library.clone())
            .manage(jobs.clone())
            .invoke_handler(tauri::generate_handler![
                commands::exp_start,
                commands::exp_cancel,
                commands::exp_resume_after_error
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        mount(app.handle());
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        Self {
            app,
            webview,
            events,
            jobs,
            sessions,
            library,
        }
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        let response = get_ipc_response(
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
                .unwrap(),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::new(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        );
        match response {
            Ok(tauri::ipc::InvokeResponseBody::Json(raw)) => {
                Ok(serde_json::from_str(&raw).unwrap_or(Value::Null))
            }
            Ok(tauri::ipc::InvokeResponseBody::Raw(_)) => Ok(Value::Null),
            Err(body) => Err(body),
        }
    }

    fn seed_image(&self, folder: &Path, name: &str) -> (String, PathBuf) {
        let path = folder.join(name);
        fs::write(&path, b"fixture-raw").unwrap();
        (self.index_image(&path), path)
    }

    fn index_image(&self, path: &Path) -> String {
        let opened = self.library.open_path(path).unwrap();
        self.library
            .run_scan(self.jobs.start(JobKind::Scan), &opened.folder_id, false);
        while self.events.try_recv().is_ok() {}
        opened.image_id.unwrap()
    }
}

struct TestRenderer {
    pause_on: Option<(String, Sender<()>, std::sync::Mutex<Receiver<()>>)>,
    fail_decode_ids: Vec<String>,
    fail_render_ids: Vec<String>,
}

impl TestRenderer {
    fn plain() -> Arc<Self> {
        Arc::new(Self {
            pause_on: None,
            fail_decode_ids: Vec::new(),
            fail_render_ids: Vec::new(),
        })
    }
}

impl ExportRenderer for TestRenderer {
    fn decode(
        &self,
        image: &ExportImage,
        cancel: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode> {
        if cancel.is_cancelled() {
            return Err(ErrorCode::Cancelled);
        }
        if self.fail_decode_ids.iter().any(|id| id == image.image_id()) {
            return Err(ErrorCode::DecodeCorrupt);
        }
        Ok(DecodedExport {
            src_size: (4, 4),
            meta: SourceMeta::default(),
            payload: Box::new(i32::from(image.params().vibrance)),
        })
    }

    fn render(
        &self,
        image: &ExportImage,
        decoded: DecodedExport,
        out_size: (u32, u32),
        settings: &ExportSettings,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
    ) -> Result<(), ErrorCode> {
        if let Some((target_id, entered, gate)) = &self.pause_on
            && image.image_id() == target_id
        {
            let _ = entered.send(());
            let _ = gate.lock().unwrap().recv_timeout(WAIT);
        }
        if cancel.is_cancelled() {
            return Err(ErrorCode::Cancelled);
        }
        if self.fail_render_ids.iter().any(|id| id == image.image_id()) {
            return Err(ErrorCode::GpuDeviceLost);
        }
        let vibrance = *decoded.payload.downcast::<i32>().unwrap();
        let val = u8::try_from((vibrance * 5).clamp(0, 255)).unwrap();
        let (w, h) = out_size;
        let bits = match settings.format {
            literaw_io::export::Format::Png {
                bits: literaw_io::export::Bits::B16,
            }
            | literaw_io::export::Format::Tiff {
                bits: literaw_io::export::Bits::B16,
                ..
            } => 16,
            _ => 8,
        };
        sink.begin(RowInfo {
            width: w,
            height: h,
            channels: 3,
            bits,
        })
        .map_err(|_| ErrorCode::Unknown)?;
        let row = if bits == 16 {
            let v16 = u16::from(val) * 257;
            vec![v16.to_le_bytes(); (w as usize) * 3]
                .into_iter()
                .flatten()
                .collect::<Vec<u8>>()
        } else {
            vec![val; (w as usize) * 3]
        };
        for y in 0..h {
            if cancel.is_cancelled() {
                return Err(ErrorCode::Cancelled);
            }
            sink.push_band(y, 1, &row).map_err(|_| ErrorCode::Unknown)?;
        }
        sink.finish().map_err(|_| ErrorCode::Unknown)?;
        Ok(())
    }
}

// TC-INT-EXP-010
#[test]
fn exp_start_rejects_missing_and_invalid_saved_params_before_registering_a_job() {
    let tmp = tempfile::tempdir().unwrap();
    let app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(TestRenderer::plain()),
    );
    let (id, _) = app.seed_image(tmp.path(), "IMAGE.ARW");
    let mut args = json!({
        "imageIds": [id],
        "settings": {
            "format": {"kind": "png", "bits": "8"},
            "colorSpace": "srgb",
            "destination": {"kind": "sameAsSource"}
        }
    });
    for (snapshot, suffix) in [
        (json!({}), ""),
        (json!({id.clone(): {"vibrance": 101}}), "/vibrance"),
    ] {
        args["paramsSnapshot"] = snapshot;
        let err = app.invoke("exp_start", args.clone()).unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG");
        assert_eq!(
            err["params"]["path"],
            format!("/paramsSnapshot/{id}{suffix}")
        );
        assert!(app.jobs.list().is_empty());
        assert!(app.events.try_recv().is_err());
    }
}

// TC-INT-EXP-010
#[test]
fn crash_replay_uses_saved_params_after_sidecars_change() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("src");
    let out = tmp.path().join("out");
    fs::create_dir(&src).unwrap();
    let runner = ExportRunner::with_renderer(TestRenderer::plain()).with_ram(LOW_RAM);
    let app = MockExportApp::new(tmp.path(), runner);
    let mut ids = Vec::new();
    let mut paths = Vec::new();
    let mut snapshot = serde_json::Map::new();
    for i in 0..20 {
        let (id, path) = app.seed_image(&src, &format!("IMG_{i}.ARW"));
        snapshot.insert(id.clone(), json!({"vibrance": 12}));
        ids.push(id);
        paths.push(path);
    }
    let mut request = json!({
        "imageIds": ids,
        "paramsSnapshot": snapshot,
        "settings": {
            "format": {"kind": "png", "bits": "8"},
            "colorSpace": "srgb",
            "destination": {"kind": "folder", "path": out}
        }
    });
    fs::write(tmp.path().join("pending.json"), request.to_string()).unwrap();
    drop(app);
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "export_crash_child"])
        .env("LITERAW_TEST_EXPORT_CRASH_ROOT", tmp.path())
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(42), "{child:?}");
    let committed = fs::read(out.join("IMG_0.png")).unwrap();
    assert!(out.join(".IMG_1.png.literaw-tmp").is_file());
    for path in &paths[1..4] {
        fs::write(
            sidecar_path(path),
            json!({
                "schema_version": SIDECAR_SCHEMA_VERSION,
                "source": {
                    "filename": path.file_name().unwrap().to_str().unwrap(),
                    "size": 11,
                    "fast_hash": "edited",
                    "kind": "raw"
                },
                "params": {"vibrance": 24}
            })
            .to_string(),
        )
        .unwrap();
    }
    request["imageIds"] = json!(&ids[1..]);
    let app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(TestRenderer::plain()),
    );
    // Also open an edit session for IMG_4 with different live params to prove paramsSnapshot
    // overrides both open sessions and edited sidecars (REQ-P12-29).
    let session = EditSession::new(
        "s-live",
        ids[4].clone(),
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            Roi {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
            1,
        ),
        channel().0,
        |_| {},
    )
    .bind_sidecar(paths[4].clone(), None);
    session
        .set_params(&json!({"vibrance": 30}), None, None)
        .unwrap();
    app.sessions.open(session);
    app.invoke("exp_start", request).unwrap();
    assert_eq!(done(&app.events)["ok"], 19);
    assert_eq!(fs::read(out.join("IMG_0.png")).unwrap(), committed);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 20);
    for i in 0..20 {
        assert_eq!(first_pixel(&out, &format!("IMG_{i}")), [60; 3]);
    }
}

#[test]
fn export_crash_child() {
    let Some(root) = std::env::var_os("LITERAW_TEST_EXPORT_CRASH_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    let request: Value =
        serde_json::from_slice(&fs::read(root.join("pending.json")).unwrap()).unwrap();
    let (entered, active) = channel();
    let (_release, wait) = channel();
    let renderer = Arc::new(TestRenderer {
        pause_on: Some((
            request["imageIds"][1].as_str().unwrap().to_owned(),
            entered,
            std::sync::Mutex::new(wait),
        )),
        fail_decode_ids: vec![],
        fail_render_ids: vec![],
    });
    let app = MockExportApp::new(
        &root,
        ExportRunner::with_renderer(renderer).with_ram(LOW_RAM),
    );
    app.invoke("exp_start", request).unwrap();
    active.recv_timeout(WAIT).unwrap();
    // Exit while the encoder owns its temp file, without running Rust destructors.
    std::process::exit(42);
}

struct PauseRenderer {
    sequence: std::sync::Mutex<Vec<String>>,
    decode_waiting: (Sender<()>, std::sync::Mutex<Receiver<()>>),
    render_waiting: Option<Sender<()>>,
}

impl ExportRenderer for PauseRenderer {
    fn decode(
        &self,
        image: &ExportImage,
        cancel: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode> {
        let id = image
            .path()
            .unwrap()
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let mut sequence = self.sequence.lock().unwrap();
        let first = !sequence.contains(&id);
        sequence.push(id.clone());
        drop(sequence);
        if id == "IMG_2" && first {
            self.decode_waiting.0.send(()).unwrap();
            wait_for_cancel(cancel);
        }
        TestRenderer::plain().decode(image, cancel)
    }

    fn render(
        &self,
        image: &ExportImage,
        decoded: DecodedExport,
        out_size: (u32, u32),
        settings: &ExportSettings,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
    ) -> Result<(), ErrorCode> {
        TestRenderer::plain().render(image, decoded, out_size, settings, sink, cancel)?;
        if image.path().unwrap().ends_with("IMG_1.ARW")
            && self
                .sequence
                .lock()
                .unwrap()
                .iter()
                .filter(|id| *id == "IMG_1")
                .count()
                == 1
        {
            self.decode_waiting
                .1
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .unwrap();
            if let Some(rendering) = &self.render_waiting {
                rendering.send(()).unwrap();
                wait_for_cancel(cancel);
                return Err(ErrorCode::Cancelled);
            }
            return Err(ErrorCode::ExportDisk);
        }
        Ok(())
    }
}

fn check_paused(
    events: &Receiver<(Instant, JobEvent)>,
    deadline: Instant,
    job_id: &str,
    reason: JobPauseReason,
) {
    loop {
        match events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
        {
            (at, JobEvent::Paused(paused)) => {
                assert!(at <= deadline);
                assert_eq!(paused.job_id.0, job_id);
                assert_eq!(paused.reason, reason);
                break;
            }
            (_, JobEvent::Done(_) | JobEvent::Failed(_) | JobEvent::Cancelled(_)) => {
                panic!("expected pause");
            }
            _ => {}
        }
    }
}

// TC-INT-EXP-011
#[test]
fn pause_drains_lookahead_and_temp_before_retrying_from_decode() {
    let tmp = tempfile::tempdir().unwrap();
    let (signal, waiting) = channel();
    let renderer = Arc::new(PauseRenderer {
        sequence: std::sync::Mutex::default(),
        decode_waiting: (signal, std::sync::Mutex::new(waiting)),
        render_waiting: None,
    });
    let app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(renderer.clone()).with_ram(LOW_RAM),
    );
    let ids: Vec<_> = (0..4)
        .map(|i| app.seed_image(tmp.path(), &format!("IMG_{i}.ARW")).0)
        .collect();
    let out = tmp.path().join("out");
    let started = app
        .invoke(
            "exp_start",
            json!({
                "imageIds": ids,
                "settings": {
                    "format": {"kind": "png", "bits": "8"},
                    "colorSpace": "srgb",
                    "destination": {"kind": "folder", "path": out}
                }
            }),
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    check_paused(
        &app.events,
        deadline,
        started["jobId"].as_str().unwrap(),
        JobPauseReason::Disk,
    );
    let committed = fs::read(out.join("IMG_0.png")).unwrap();
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    assert_eq!(
        *renderer.sequence.lock().unwrap(),
        ["IMG_0", "IMG_1", "IMG_2"]
    );
    app.invoke(
        "exp_resume_after_error",
        json!({
            "jobId": started["jobId"], "action": "retry"
        }),
    )
    .unwrap();
    assert_eq!(done(&app.events)["ok"], 4);
    assert_eq!(fs::read(out.join("IMG_0.png")).unwrap(), committed);
    assert_eq!(
        *renderer.sequence.lock().unwrap(),
        ["IMG_0", "IMG_1", "IMG_2", "IMG_1", "IMG_2", "IMG_3"]
    );
}

// TC-INT-EXP-011
#[test]
fn user_pause_stops_current_render_and_lookahead_then_restarts_both() {
    for ram in [LOW_RAM, HIGH_RAM] {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let (registry, events) = jobs();
        let (signal, waiting) = channel();
        let (rendering, active) = channel();
        let renderer = Arc::new(PauseRenderer {
            sequence: std::sync::Mutex::default(),
            decode_waiting: (signal, std::sync::Mutex::new(waiting)),
            render_waiting: Some(rendering),
        });
        let images = (0..4)
            .map(|i| {
                ExportImage::new(i.to_string(), DevelopParams::defaults_for(SourceKind::Raw))
                    .with_path(tmp.path().join(format!("IMG_{i}.ARW")))
            })
            .collect();
        let settings = serde_json::from_value(json!({
            "format": {"kind": "png", "bits": "8"},
            "colorSpace": "srgb",
            "destination": {"kind": "folder", "path": out}
        }))
        .unwrap();
        let pause = Arc::new(ExportPause::default());
        let started = start_with_settings(
            &registry,
            images,
            settings,
            ram,
            renderer.clone(),
            ExportPrompts::default(),
            pause.clone(),
        )
        .unwrap();
        active.recv_timeout(WAIT).unwrap();
        assert!(out.join(".IMG_1.png.literaw-tmp").is_file());
        let deadline = Instant::now() + Duration::from_secs(2);
        pause.pause();
        check_paused(&events, deadline, &started.job_id.0, JobPauseReason::User);
        let has_temps = fs::read_dir(&out).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".literaw-tmp")
        });
        assert!(!has_temps, "temp file left after pause (ram={ram})");
        let committed = (ram == LOW_RAM).then(|| {
            assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
            assert_eq!(
                *renderer.sequence.lock().unwrap(),
                ["IMG_0", "IMG_1", "IMG_2"]
            );
            fs::read(out.join("IMG_0.png")).unwrap()
        });
        pause.resume();
        assert_eq!(done(&events)["ok"], 4);
        if let Some(committed) = committed {
            assert_eq!(fs::read(out.join("IMG_0.png")).unwrap(), committed);
            assert_eq!(
                *renderer.sequence.lock().unwrap(),
                ["IMG_0", "IMG_1", "IMG_2", "IMG_1", "IMG_2", "IMG_3"]
            );
        }
        assert_eq!(fs::read_dir(&out).unwrap().count(), 4);
    }
}

// TC-INT-EXP-008: cancelling a user-paused job terminates cleanly <= 2 s without touching done files.
#[test]
fn cancel_while_user_paused_ends_job_within_two_seconds() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let (registry, events) = jobs();
    let (signal, waiting) = channel();
    let (rendering, active) = channel();
    let renderer = Arc::new(PauseRenderer {
        sequence: std::sync::Mutex::default(),
        decode_waiting: (signal, std::sync::Mutex::new(waiting)),
        render_waiting: Some(rendering),
    });
    let images = (0..4)
        .map(|i| {
            ExportImage::new(i.to_string(), DevelopParams::defaults_for(SourceKind::Raw))
                .with_path(tmp.path().join(format!("IMG_{i}.ARW")))
        })
        .collect();
    let settings = serde_json::from_value(json!({
        "format": {"kind": "png", "bits": "8"},
        "colorSpace": "srgb",
        "destination": {"kind": "folder", "path": out}
    }))
    .unwrap();
    let pause = Arc::new(ExportPause::default());
    let started = start_with_settings(
        &registry,
        images,
        settings,
        LOW_RAM,
        renderer,
        ExportPrompts::default(),
        pause.clone(),
    )
    .unwrap();
    active.recv_timeout(WAIT).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    pause.pause();
    check_paused(&events, deadline, &started.job_id.0, JobPauseReason::User);

    let before = Instant::now();
    registry.cancel(&started.job_id).unwrap();
    loop {
        match events.recv_timeout(Duration::from_secs(2)).unwrap().1 {
            JobEvent::Cancelled(cancelled) => {
                assert_eq!(cancelled.job_id, started.job_id);
                break;
            }
            JobEvent::Done(_) | JobEvent::Failed(_) => panic!("expected cancellation"),
            _ => {}
        }
    }
    assert!(before.elapsed() <= Duration::from_secs(2));
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    assert!(out.join("IMG_0.png").is_file());
}

// TC-UNIT-EXP-001 (AC-P12-01): exp_start rejects invalid settings/selection without creating a job.
#[test]
fn exp_start_rejects_invalid_settings_without_creating_job() {
    let tmp = tempfile::tempdir().unwrap();
    let app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(TestRenderer::plain()),
    );
    let folder = tmp.path().join("src");
    fs::create_dir(&folder).unwrap();
    let (img_id, _) = app.seed_image(&folder, "IMG_0001.ARW");

    let cases: Vec<(Value, &str)> = vec![
        (
            json!({
                "imageIds": [img_id],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 0},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"}
                }
            }),
            "/format/quality",
        ),
        (
            json!({
                "imageIds": [img_id],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 101},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"}
                }
            }),
            "/format/quality",
        ),
        (
            json!({
                "imageIds": [img_id],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 90},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"},
                    "filenameTemplate": "{foo}"
                }
            }),
            "/filenameTemplate",
        ),
        (
            json!({
                "imageIds": [img_id],
                "settings": {
                    "format": {"kind": "avif", "quality": 80, "bits": "8"},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"}
                }
            }),
            "/format/kind",
        ),
        (
            json!({
                "imageIds": [img_id],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 90},
                    "colorSpace": "srgb",
                    "destination": {"kind": "folder", "path": "relative/path"}
                }
            }),
            "/destination/path",
        ),
        (
            json!({
                "imageIds": [],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 90},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"}
                }
            }),
            "/imageIds",
        ),
        (
            json!({
                "imageIds": [img_id],
                "sessionIds": ["s1"],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 90},
                    "colorSpace": "srgb",
                    "destination": {"kind": "sameAsSource"}
                }
            }),
            "/sessionIds",
        ),
    ];

    for (payload, expected_path) in cases {
        let err = app.invoke("exp_start", payload).unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG", "err={err:?}");
        assert_eq!(err["params"]["path"], expected_path, "err={err:?}");
    }
    assert!(app.jobs.list().is_empty());
    assert!(app.events.try_recv().is_err());
}

// TC-INT-EXP-001 (IPC): exp_start returns <= 100 ms, snapshots session & sidecar, exports JPEG/PNG/TIFF.
#[test]
fn exp_start_ipc_snapshots_session_and_sidecar_and_exports_formats() {
    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("Ảnh khách VIP");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&out_dir).unwrap();

    let (entered_tx, entered_rx) = channel();
    let (release_tx, release_rx) = channel();
    let (id_open_holder, id_closed_holder);

    let setup = MockExportApp::new(tmp.path(), ExportRunner::default());
    let (id1, path1) = setup.seed_image(&src_dir, "A.ARW");
    let (id2, path2) = setup.seed_image(&src_dir, "B.ARW");
    id_open_holder = id1.clone();
    id_closed_holder = id2.clone();

    let renderer = Arc::new(TestRenderer {
        pause_on: Some((
            id_open_holder.clone(),
            entered_tx,
            std::sync::Mutex::new(release_rx),
        )),
        fail_decode_ids: Vec::new(),
        fail_render_ids: Vec::new(),
    });
    let app = MockExportApp::new(tmp.path(), ExportRunner::with_renderer(renderer));
    let session = EditSession::new(
        "s-open",
        id_open_holder.clone(),
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            Roi {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
            1,
        ),
        channel().0,
        |_| {},
    )
    .bind_sidecar(path1.clone(), None);
    session
        .set_params(&json!({"vibrance": 20}), None, None)
        .unwrap();
    app.sessions.open(session);

    let write_sidecar = |path: &Path, vibrance: i32| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": path.file_name().unwrap().to_str().unwrap(),
                "size": 11,
                "fast_hash": "fixture",
                "kind": "raw"
            },
            "params": {"vibrance": vibrance}
        });
        fs::write(sidecar_path(path), doc.to_string()).unwrap();
    };
    write_sidecar(&path2, 30);

    // Plant an orphaned temp file to confirm sweep_temp cleans it (REQ-P12-03).
    let orphan = out_dir.join(".stale.png.literaw-tmp");
    fs::write(&orphan, b"orphan").unwrap();

    let t0 = Instant::now();
    let started = app
        .invoke(
            "exp_start",
            json!({
                "imageIds": [id_open_holder, id_closed_holder],
                "settings": {
                    "format": {"kind": "png", "bits": "8"},
                    "colorSpace": "srgb",
                    "embedIcc": true,
                    "destination": {"kind": "folder", "path": out_dir},
                    "filenameTemplate": "{original}_{seq:000}"
                }
            }),
        )
        .unwrap();
    assert!(
        t0.elapsed() <= Duration::from_millis(100),
        "exp_start took {:?}",
        t0.elapsed()
    );
    assert_eq!(started["total"], 2);
    let job_id = started["jobId"].as_str().unwrap().to_owned();

    // Wait until worker is inside render of image 1, then mutate both session and sidecar.
    entered_rx.recv_timeout(WAIT).unwrap();
    app.sessions
        .get("s-open")
        .unwrap()
        .set_params(&json!({"vibrance": 50}), None, None)
        .unwrap();
    write_sidecar(&path2, 50);
    release_tx.send(()).unwrap();

    let mut saw_batch = false;
    let summary = loop {
        let (_, event) = app.events.recv_timeout(WAIT).unwrap();
        // REQ-P12-28: events must never leak filesystem paths or secret folder names.
        let debug_text = format!("{event:?}");
        assert!(
            !debug_text.contains("Ảnh khách VIP"),
            "path leaked: {debug_text}"
        );
        match event {
            JobEvent::Progress(p) if p.job_id.0 == job_id => {
                assert_eq!(p.kind, JobKind::ExportBatch);
                saw_batch = true;
            }
            JobEvent::Done(d) if d.job_id.0 == job_id => break d.summary,
            JobEvent::Failed(f) if f.job_id.0 == job_id => panic!("unexpected failure: {f:?}"),
            _ => {}
        }
    };
    assert!(saw_batch);
    assert_eq!(summary["ok"], 2);
    assert_eq!(summary["skipped"], json!([]));
    assert_eq!(summary["failed"], json!([]));
    assert!(!orphan.exists(), "orphan temp file must be swept");
    assert_eq!(first_pixel(&out_dir, "A_001"), [100; 3]);
    assert_eq!(first_pixel(&out_dir, "B_002"), [150; 3]);

    // Single-image export via sessionIds uses JobKind::ExportSingle and produces real JPEG with ICC.
    let single_app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(TestRenderer::plain()),
    );
    let s2 = EditSession::new(
        "s-single",
        id_open_holder.clone(),
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            Roi {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            },
            1,
        ),
        channel().0,
        |_| {},
    )
    .bind_sidecar(path1, None);
    single_app.sessions.open(s2);
    let single = single_app
        .invoke(
            "exp_start",
            json!({
                "sessionIds": ["s-single"],
                "settings": {
                    "format": {"kind": "jpeg", "quality": 92},
                    "colorSpace": "srgb",
                    "embedIcc": true,
                    "destination": {"kind": "folder", "path": out_dir},
                    "filenameTemplate": "single_{original}"
                }
            }),
        )
        .unwrap();
    assert_eq!(single["total"], 1);
    let single_id = single["jobId"].as_str().unwrap().to_owned();
    let mut saw_single = false;
    loop {
        match single_app.events.recv_timeout(WAIT).unwrap().1 {
            JobEvent::Progress(p) if p.job_id.0 == single_id => {
                assert_eq!(p.kind, JobKind::ExportSingle);
                saw_single = true;
            }
            JobEvent::Done(d) if d.job_id.0 == single_id => {
                assert_eq!(d.summary["ok"], 1);
                break;
            }
            JobEvent::Failed(f) if f.job_id.0 == single_id => panic!("failed: {f:?}"),
            _ => {}
        }
    }
    assert!(saw_single);
    let jpg = fs::read(out_dir.join("single_A.jpg")).unwrap();
    assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
    assert!(jpg.windows(12).any(|w| w == b"ICC_PROFILE\0"));
}

// TC-INT-EXP-008 (IPC): exp_cancel stops an in-flight job within <= 2 s and removes temp files.
#[test]
fn exp_cancel_ipc_stops_job_and_removes_temp_files() {
    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("src");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&out_dir).unwrap();

    let (entered_tx, entered_rx) = channel();
    let (release_tx, release_rx) = channel();

    // Seed images first in index.db, then construct app with pause renderer on image 2.
    let setup = MockExportApp::new(tmp.path(), ExportRunner::default());
    let (id1, _) = setup.seed_image(&src_dir, "IMG_1.ARW");
    let (id2, _) = setup.seed_image(&src_dir, "IMG_2.ARW");
    let (id3, _) = setup.seed_image(&src_dir, "IMG_3.ARW");
    drop(setup);

    let renderer = Arc::new(TestRenderer {
        pause_on: Some((id2.clone(), entered_tx, std::sync::Mutex::new(release_rx))),
        fail_decode_ids: Vec::new(),
        fail_render_ids: Vec::new(),
    });
    let app = MockExportApp::new(
        tmp.path(),
        ExportRunner::with_renderer(renderer).with_ram(LOW_RAM),
    );
    let started = app
        .invoke(
            "exp_start",
            json!({
                "imageIds": [id1, id2, id3],
                "settings": {
                    "format": {"kind": "png", "bits": "8"},
                    "colorSpace": "srgb",
                    "destination": {"kind": "folder", "path": out_dir}
                }
            }),
        )
        .unwrap();
    let job_id = started["jobId"].as_str().unwrap().to_owned();
    entered_rx.recv_timeout(WAIT).unwrap();
    assert!(out_dir.join(".IMG_2.png.literaw-tmp").is_file());

    let before = Instant::now();
    app.invoke("exp_cancel", json!({ "jobId": job_id }))
        .unwrap();
    release_tx.send(()).unwrap();
    loop {
        match app.events.recv_timeout(Duration::from_secs(2)).unwrap().1 {
            JobEvent::Cancelled(c) if c.job_id.0 == job_id => break,
            JobEvent::Done(d) if d.job_id.0 == job_id => panic!("expected cancelled"),
            JobEvent::Failed(f) if f.job_id.0 == job_id => panic!("expected cancelled: {f:?}"),
            _ => {}
        }
    }
    assert!(before.elapsed() <= Duration::from_secs(2));
    assert!(out_dir.join("IMG_1.png").is_file());
    assert!(!out_dir.join(".IMG_2.png.literaw-tmp").exists());
    assert!(!out_dir.join("IMG_2.png").exists());
    assert!(!out_dir.join("IMG_3.png").exists());
}

// REQ-P12-20: render is strictly sequential; encoder concurrency is capped at 2 (>= 3 GB) or 1 (< 3 GB).
#[test]
fn pipeline_respects_sequential_render_and_ram_encoder_cap() {
    for (ram, max_expected_encoders) in [(HIGH_RAM, 2usize), (LOW_RAM, 1usize)] {
        let (registry, events) = jobs();
        let active_renders = Arc::new(AtomicUsize::new(0));
        let max_renders = Arc::new(AtomicUsize::new(0));
        let active_encoders = Arc::new(AtomicUsize::new(0));
        let max_encoders = Arc::new(AtomicUsize::new(0));

        let ar = Arc::clone(&active_renders);
        let mr = Arc::clone(&max_renders);
        let ae = Arc::clone(&active_encoders);
        let me = Arc::clone(&max_encoders);

        start(
            &registry,
            images(6),
            ram,
            |_, _| Ok(()),
            move |_, (), _| {
                let r = ar.fetch_add(1, Ordering::SeqCst) + 1;
                mr.fetch_max(r, Ordering::SeqCst);
                let e = ae.fetch_add(1, Ordering::SeqCst) + 1;
                me.fetch_max(e, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(15));
                ar.fetch_sub(1, Ordering::SeqCst);

                let ae_fin = Arc::clone(&ae);
                Ok(Some(literaw_app::export::pipeline::PendingOutput::from_fn(
                    move || {
                        std::thread::sleep(Duration::from_millis(25));
                        ae_fin.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    },
                )))
            },
        )
        .unwrap();
        let summary = done(&events);
        assert_eq!(summary["ok"], 6);
        assert_eq!(max_renders.load(Ordering::SeqCst), 1);
        assert_eq!(
            max_encoders.load(Ordering::SeqCst),
            max_expected_encoders,
            "ram={ram}"
        );
    }
}

// TC-INT-EXP-006 (IPC): per-image decode/render errors + Overwrite::Skip + TIFF 16-bit, zero path leaks.
#[test]
fn exp_start_ipc_isolates_failures_handles_skip_and_writes_tiff16() {
    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("Thư mục riêng");
    let out_dir = tmp.path().join("out");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&out_dir).unwrap();

    let setup = MockExportApp::new(tmp.path(), ExportRunner::default());
    let (id_ok, _) = setup.seed_image(&src_dir, "GOOD.ARW");
    let (id_skip, _) = setup.seed_image(&src_dir, "SKIP.ARW");
    let (id_bad_dec, _) = setup.seed_image(&src_dir, "BAD_DEC.ARW");
    let (id_bad_ren, _) = setup.seed_image(&src_dir, "BAD_REN.ARW");
    drop(setup);

    // Pre-create SKIP.tif so Overwrite::Skip skips it.
    fs::write(out_dir.join("SKIP.tif"), b"existing").unwrap();

    let renderer = Arc::new(TestRenderer {
        pause_on: None,
        fail_decode_ids: vec![id_bad_dec.clone()],
        fail_render_ids: vec![id_bad_ren.clone()],
    });
    let app = MockExportApp::new(tmp.path(), ExportRunner::with_renderer(renderer));
    let started = app
        .invoke(
            "exp_start",
            json!({
                "imageIds": [id_ok, id_skip, id_bad_dec, id_bad_ren],
                "settings": {
                    "format": {"kind": "tiff", "bits": "16", "compression": "lzw"},
                    "colorSpace": "srgb",
                    "embedIcc": true,
                    "overwrite": "skip",
                    "destination": {"kind": "folder", "path": out_dir}
                }
            }),
        )
        .unwrap();
    let job_id = started["jobId"].as_str().unwrap().to_owned();
    let summary = loop {
        let (_, event) = app.events.recv_timeout(WAIT).unwrap();
        let text = format!("{event:?}");
        assert!(!text.contains("Thư mục riêng"), "path leaked: {text}");
        assert!(!text.contains("GOOD.ARW"), "filename leaked: {text}");
        match event {
            JobEvent::Done(d) if d.job_id.0 == job_id => break d.summary,
            JobEvent::Failed(f) if f.job_id.0 == job_id => panic!("unexpected fail: {f:?}"),
            _ => {}
        }
    };
    assert_eq!(summary["ok"], 1);
    assert_eq!(summary["skipped"], json!([id_skip]));
    assert_eq!(
        summary["failed"],
        json!([
            {"imageId": id_bad_dec, "code": "E_DECODE_CORRUPT"},
            {"imageId": id_bad_ren, "code": "E_GPU_DEVICE_LOST"}
        ])
    );
    assert!(out_dir.join("GOOD.tif").is_file());
    assert_eq!(fs::read(out_dir.join("SKIP.tif")).unwrap(), b"existing");
    assert_eq!(
        fs::read_dir(&out_dir)
            .unwrap()
            .filter(|e| e
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".literaw-tmp"))
            .count(),
        0
    );
}

fn write_dng(path: &Path, (width, height): (u32, u32)) {
    let cm: Vec<u8> = literaw_color::primaries::REC2020
        .xyz_to_rgb()
        .unwrap()
        .as_flattened()
        .iter()
        .flat_map(|value| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (value * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    let mut dng = fixture::dng_tagged(1, &[], vec![(50721, 10, 9, cm)]);
    let count = usize::from(u16::from_le_bytes(dng[8..10].try_into().unwrap()));
    let mut strip = 0;
    for field in dng[10..].chunks_exact_mut(12).take(count) {
        let value = match u16::from_le_bytes(field[..2].try_into().unwrap()) {
            256 => width,
            257 | 278 => height,
            279 => width * height * 2,
            273 => {
                strip = u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize;
                continue;
            }
            _ => continue,
        };
        field[8..12].copy_from_slice(&value.to_le_bytes());
    }
    dng.truncate(strip);
    for y in 0..height {
        for x in 0..width {
            let sample = 4000 + u16::try_from((x / 2 * 13 + y / 2 * 17) % 8000).unwrap();
            dng.extend_from_slice(&sample.to_le_bytes());
        }
    }
    fs::write(path, dng).unwrap();
}

fn production_app(dir: &Path) -> MockExportApp {
    MockExportApp::mounted(dir, |app| {
        app.manage(LensDbHandle::start(Vec::new()));
        app.manage(Arc::new(SettingsStore::load(dir.join("settings.json"))));
        app.manage(ProfilesDir(dir.join("profiles")));
        mount_export(app);
    })
}

fn export_png(app: &MockExportApp, ids: &Value, out: &Path) -> Value {
    let started = app
        .invoke(
            "exp_start",
            json!({
                "imageIds": ids,
                "settings": {
                    "format": {"kind": "png", "bits": "8"},
                    "colorSpace": "srgb",
                    "destination": {"kind": "folder", "path": out}
                }
            }),
        )
        .unwrap();
    assert_eq!(started["total"], ids.as_array().unwrap().len());
    loop {
        match app.events.recv_timeout(Duration::from_mins(10)).unwrap().1 {
            JobEvent::Done(event) if event.job_id.0 == started["jobId"] => return event.summary,
            JobEvent::Failed(event) => panic!("unexpected terminal event {event:?}"),
            JobEvent::Cancelled(_) => panic!("unexpected cancellation"),
            _ => {}
        }
    }
}

fn png_mean(path: &Path, (w, h): (u32, u32)) -> u64 {
    let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (w, h));
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgb, png::BitDepth::Eight)
    );
    pixels.iter().copied().map(u64::from).sum::<u64>() / u64::try_from(pixels.len()).unwrap()
}

// TC-INT-EXP-001
#[test]
fn exp_start_production_renders_sidecar_and_open_session_exposure() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    fs::create_dir(&src).unwrap();
    let raw = src.join("photo.DNG");
    // `LITERAW_EXPORT_TEST_SIZE=6000x4000` measures the RAM of a camera-sized image.
    let large = std::env::var("LITERAW_EXPORT_TEST_SIZE").ok();
    let dims = large.as_deref().map_or((64, 48), |size| {
        let (w, h) = size.split_once('x').unwrap();
        (w.parse().unwrap(), h.parse().unwrap())
    });
    write_dng(&raw, dims);
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);
    let sidecar = sidecar_path(&raw);
    let doc = json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {
            "filename": "photo.DNG", "size": fs::metadata(&raw).unwrap().len(),
            "fast_hash": "fixture", "kind": "raw"
        },
        "params": {"exposure": {"ev": 0.75}}
    });
    fs::write(&sidecar, doc.to_string()).unwrap();

    let out = tmp.path().join("sidecar");
    let summary = export_png(&app, &json!([id]), &out);
    assert_eq!(summary["ok"], 1, "{summary}");
    let sidecar_mean = png_mean(&out.join("photo.png"), dims);

    let session = EditSession::new(
        "edit",
        id.clone(),
        ParamStore::new(
            DevelopParams::defaults_for(SourceKind::Raw),
            SourceKind::Raw,
        ),
        (
            Roi {
                x: 0,
                y: 0,
                w: dims.0,
                h: dims.1,
            },
            0,
        ),
        channel().0,
        |_| {},
    )
    .bind_sidecar(raw, None);
    app.sessions.open(session);
    let out = tmp.path().join("original");
    let summary = export_png(&app, &json!([id]), &out);
    assert_eq!(summary["ok"], 1, "{summary}");
    let original_mean = png_mean(&out.join("photo.png"), dims);
    assert!(
        sidecar_mean > original_mean + 10,
        "{sidecar_mean} vs {original_mean}"
    );

    app.sessions
        .get("edit")
        .unwrap()
        .set_params(&json!({"exposure": {"ev": 1.5}}), None, None)
        .unwrap();
    let out = tmp.path().join("session");
    let summary = export_png(&app, &json!([id]), &out);
    assert_eq!(summary["ok"], 1, "{summary}");
    let edited_mean = png_mean(&out.join("photo.png"), dims);
    assert!(
        edited_mean > sidecar_mean + 10,
        "{edited_mean} vs {sidecar_mean}"
    );
    assert_eq!(fs::read_to_string(sidecar).unwrap(), doc.to_string());
    if large.is_some() && cfg!(target_os = "linux") {
        let status = fs::read_to_string("/proc/self/status").unwrap();
        eprintln!(
            "{dims:?} {}",
            status.lines().find(|l| l.starts_with("VmHWM")).unwrap()
        );
    }
}

// TC-INT-EXP-006
#[test]
fn exp_start_production_reports_missing_source_and_unsupported_edit_per_image() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("source");
    fs::create_dir(&src).unwrap();
    let app = production_app(tmp.path());
    let image = |name: &str| {
        let raw = src.join(name);
        write_dng(&raw, (64, 48));
        (app.index_image(&raw), raw)
    };
    let (missing, missing_path) = image("missing.DNG");
    let (unsupported, unsupported_path) = image("unsupported.DNG");
    let (broken, broken_path) = image("broken.DNG");
    let (good, _) = image("good.DNG");
    fs::write(broken_path, b"II*\0broken").unwrap();
    fs::remove_file(missing_path).unwrap();
    fs::write(sidecar_path(&unsupported_path), json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {
            "filename": "unsupported.DNG", "size": fs::metadata(&unsupported_path).unwrap().len(),
            "fast_hash": "fixture", "kind": "raw"
        },
        "params": {"effects": {"grain": {"amount": 50}}}
    }).to_string()).unwrap();

    let out = tmp.path().join("out");
    let summary = export_png(&app, &json!([missing, broken, unsupported, good]), &out);
    assert_eq!(summary["ok"], 1, "{summary}");
    assert_eq!(
        summary["failed"],
        json!([
            {"imageId": missing, "code": "E_NOT_FOUND"},
            {"imageId": broken, "code": "E_DECODE_CORRUPT"},
            {"imageId": unsupported, "code": "E_INVALID_ARG"}
        ])
    );
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    assert!(out.join("good.png").is_file());
}

// TC-INT-HEAL-004: the production renderer must load ordered patches from a closed sidecar.
#[test]
fn exp_start_production_renders_cross_tile_heal_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo.DNG");
    let dims = (1152, 160);
    write_dng(&raw, dims);
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);
    let op = |id: &str, mode: &str, x: f64, source_x: f64| {
        json!({
            "id": id, "mode": mode, "enabled": true, "feather": 0, "opacity": 1,
            "shape": {"kind": "spot", "c": [x / 1152.0, 0.5], "r": 20.0 / 1152.0},
            "source": {"offset": [(source_x - x) / 1152.0, 0.0], "picked": "manual"}
        })
    };
    let ops = [
        op("01J00000000000000000000001", "clone", 920.5, 140.5),
        op("01J00000000000000000000002", "clone", 518.5, 920.5),
        op("01J00000000000000000000003", "clone", 506.5, 518.5),
        op("01J00000000000000000000004", "heal", 763.5, 900.5),
    ];
    let doc = json!({
        "schema_version": SIDECAR_SCHEMA_VERSION,
        "source": {
            "filename": "photo.DNG", "size": fs::metadata(&raw).unwrap().len(),
            "fast_hash": "fixture", "kind": "raw"
        },
        "params": {"denoise": {"chroma": 0}, "sharpen": {"amount": 0}},
        "heal": {"ops": ops}
    });
    let mut neutral = doc.clone();
    neutral["heal"]["ops"] = json!([]);
    fs::write(sidecar_path(&raw), neutral.to_string()).unwrap();
    let baseline = tmp.path().join("baseline");
    assert_eq!(export_png(&app, &json!([id]), &baseline)["ok"], 1);

    fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
    let out = tmp.path().join("patched");
    let summary = export_png(&app, &json!([id]), &out);
    assert_eq!(summary["ok"], 1, "{summary}");

    let read_png = |dir: &Path| {
        let mut reader =
            png::Decoder::new(BufReader::new(File::open(dir.join("photo.png")).unwrap()))
                .read_info()
                .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), dims);
        pixels
    };
    let before = read_png(&baseline);
    let after = read_png(&out);
    let rgb = |pixels: &[u8], x: usize, y: usize| -> [u8; 3] {
        let i = (y * 1152 + x) * 3;
        pixels[i..i + 3].try_into().unwrap()
    };
    for x in [506, 518, 920] {
        let expected = rgb(&after, 140, 80);
        let actual = rgb(&after, x, 80);
        assert_ne!(rgb(&before, x, 80), actual, "clone at x={x}");
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(&a, b)| a.abs_diff(b) <= 1),
            "ordered clone at x={x}: {actual:?} vs {expected:?}"
        );
    }
    assert!(
        (72..88).any(|y| (755..771).any(|x| {
            let a = rgb(&after, x, y);
            let b = rgb(&before, x, y);
            a[0].abs_diff(b[0]) > 3
        })),
        "Poisson patch must affect the destination"
    );
}
// TC-INT-MASK-003, TC-GOLD-MASK-007: masks of a closed sidecar are exported across tiles; a mask
// whose AI plane nobody can provide is refused instead of being dropped from the file.
#[test]
fn exp_start_production_renders_mask_sidecar_across_tiles() {
    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo.DNG");
    let dims = (1152, 160);
    write_dng(&raw, dims);
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);
    let export = |name: &str, masks: Value| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "photo.DNG", "size": fs::metadata(&raw).unwrap().len(),
                "fast_hash": "fixture", "kind": "raw"
            },
            "params": {"denoise": {"chroma": 0}, "sharpen": {"amount": 0}},
            "masks": masks
        });
        fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
        let out = tmp.path().join(name);
        (export_png(&app, &json!([id]), &out), out.join("photo.png"))
    };
    let pixels = |path: &Path| {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };
    let (summary, path) = export("baseline", json!([]));
    assert_eq!(summary["ok"], 1, "{summary}");
    let before = pixels(&path);
    let (summary, path) = export(
        "masked",
        json!([{
            "id": "m1", "type": "radial", "c": [0.45, 0.5], "rx": 0.2, "ry": 0.2,
            "angle_deg": 0.0, "edge": 0.5, "feather": 60,
            "adjust": {"exposure": 1.0, "clarity": 30, "noise": 30}
        }]),
    );
    assert_eq!(summary["ok"], 1, "{summary}");
    let after = pixels(&path);
    let green = |pixels: &[u8], x: usize| pixels[(80 * 1152 + x) * 3 + 1];
    for x in [500, 512, 524] {
        assert!(green(&after, x) > green(&before, x) + 10, "x={x}");
    }
    for x in [40, 1100] {
        assert_eq!(green(&after, x), green(&before, x), "x={x}");
    }

    let (summary, _) = export(
        "ai",
        json!([{
            "id": "m1", "type": "ai", "adjust": {"exposure": 1.0},
            "ai": {
                "task": "person", "classes": ["person"], "model": "classic@1",
                "capability": "lite", "maskset_hash": "blake3:0a1b2c3d"
            }
        }]),
    );
    assert_eq!(
        summary["failed"],
        json!([{"imageId": id, "code": "E_INVALID_ARG"}]),
        "{summary}"
    );
}

// TC-INT-COLOR-002, TC-INT-PIPE-010: closed-sidecar export resolves DCP (intensity 0/100/200) and
// local LrProfile across tile boundaries, and refuses missing/corrupt profile IDs.
#[test]
fn exp_start_production_renders_dcp_and_lrprofile_sidecar_across_tiles() {
    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo.DNG");
    let dims = (1152, 64);
    write_dng(&raw, dims);
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);

    let (_, dcp_bytes) = dcp_gen::dcp_syn_valid()
        .into_iter()
        .find(|(name, _)| *name == "look_36x8x16_srgb.dcp")
        .unwrap();
    let hash = blake3::hash(&dcp_bytes).to_hex().to_string();
    let dcp_dir = tmp.path().join("profiles/dcp");
    fs::create_dir_all(&dcp_dir).unwrap();
    fs::write(dcp_dir.join(format!("{hash}.dcp")), &dcp_bytes).unwrap();
    let dcp_id = format!("dcp:{hash}");

    let lr_dir = tmp.path().join("profiles/lrprofile");
    fs::create_dir_all(&lr_dir).unwrap();
    fs::write(
        lr_dir.join("camera_ev_boost.lrprofile.json"),
        json!({
            "schema_version": 1,
            "id": "camera_ev_boost",
            "name_key": "edit.profile.name.camera_ev_boost",
            "source": "lrprofile",
            "camera_match": [],
            "base_ev_offset": 0.5,
            "license": "LicenseRef-LiteRAW-Project",
            "provenance": "Synthetic export test for T-P04-22"
        })
        .to_string(),
    )
    .unwrap();

    let export_profile = |name: &str, profile: Value| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "photo.DNG", "size": fs::metadata(&raw).unwrap().len(),
                "fast_hash": "fixture", "kind": "raw"
            },
            "params": {
                "denoise": {"chroma": 0},
                "sharpen": {"amount": 0},
                "profile": profile
            }
        });
        fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
        let out = tmp.path().join(name);
        (export_png(&app, &json!([id]), &out), out.join("photo.png"))
    };

    let (summary, base_path) =
        export_profile("base", json!({"id": "vn_neutral", "intensity": 100}));
    assert_eq!(summary["ok"], 1, "{summary}");
    let base_mean = png_mean(&base_path, dims);

    let (summary, dcp_path) = export_profile("dcp100", json!({"id": dcp_id, "intensity": 100}));
    assert_eq!(summary["ok"], 1, "{summary}");
    let dcp_mean = png_mean(&dcp_path, dims);
    assert!(
        dcp_mean > base_mean + 5,
        "DCP baseline EV offset must brighten: {dcp_mean} vs {base_mean}"
    );

    let (summary, lr_path) =
        export_profile("lr", json!({"id": "camera_ev_boost", "intensity": 100}));
    assert_eq!(summary["ok"], 1, "{summary}");
    let lr_mean = png_mean(&lr_path, dims);
    assert!(
        lr_mean > base_mean + 10,
        "LrProfile base_ev_offset must brighten: {lr_mean} vs {base_mean}"
    );

    // Uninstalled DCP ID must be refused with E_INVALID_ARG instead of silently exporting vn_neutral.
    let (summary, _) = export_profile(
        "missing",
        json!({"id": "dcp:0000000000000000000000000000000000000000000000000000000000000000", "intensity": 100}),
    );
    assert_eq!(
        summary["failed"],
        json!([{"imageId": id, "code": "E_INVALID_ARG"}]),
        "{summary}"
    );
}

// TC-INT-SKIN-004, TC-INT-SKIN-005 (T-R01-14): R01 skin_smooth + dnb_manual in a closed sidecar
// export across the 512 px tile boundary when RetouchAnalysisStore has analysis, and refuse with
// E_INVALID_ARG when analysis is absent or a non-R01 layer is present.
#[test]
fn exp_start_production_renders_skin_sidecar_across_tiles_and_refuses_missing_analysis() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            PointN, Pose, RectN,
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{
            coord::RenderRegion,
            stroke::GuideSource,
            stroke_codec::{StrokePoint, encode as encode_stroke},
        },
        params::{Geometry, mask::MaskError},
    };

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo.DNG");
    let dims = (1152_u32, 160_u32);
    write_dng(&raw, dims);
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);

    let make_face = |fid: u64, x0: f32, fw: f32| Face {
        face_id: FaceId(fid),
        bbox: RectN {
            x: x0 / 1152.0,
            y: 16.0 / 160.0,
            w: fw / 1152.0,
            h: 128.0 / 160.0,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: fw / 2.0,
        face_w_px: fw,
        face_h_px: 128.0,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    };
    let faces = Arc::new(FaceSet {
        faces: vec![make_face(1, 384.0, 256.0), make_face(2, 864.0, 200.0)],
        space: AnalysisSpace {
            width_px_full: 1152,
            height_px_full: 160,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            1152,
            160,
            Affine2 {
                m: [[1.0 / 1152.0, 0.0, 0.0], [0.0, 1.0 / 160.0, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1 = vec![0u8; 1152 * 160];
    let mut f2 = vec![0u8; 1152 * 160];
    let mut owner = vec![255u8; 1152 * 160];
    for y in 20..140 {
        for x in 400..624 {
            let i = y * 1152 + x;
            f1[i] = 255;
            owner[i] = 0;
        }
        for x in 880..1048 {
            let i = y * 1152 + x;
            f2[i] = 255;
            owner[i] = 1;
        }
    }
    let coords = Arc::new(GeomMap::of_image(
        &Geometry::default(),
        &SourceFrame {
            size: dims,
            exif: 1,
            focal_35mm: None,
        },
        None,
    ));
    let analysis = Arc::new(FeatureAnalysis {
        key: *blake3::hash(b"export-job-r01-14").as_bytes(),
        source_size_l0: [1152, 160],
        coords,
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [3; 32],
            mask_w: 1152,
            mask_h: 160,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [(MaskClass::FaceSkin, make_plane(f1))].into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [(MaskClass::FaceSkin, make_plane(f2))].into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    });
    app.app
        .state::<RetouchAnalysisStore>()
        .set(&id, faces, analysis);

    let export = |name: &str, layers: Value| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "photo.DNG", "size": fs::metadata(&raw).unwrap().len(),
                "fast_hash": "fixture", "kind": "raw"
            },
            "params": {"denoise": {"chroma": 0}, "sharpen": {"amount": 0}},
            "retouch": {"layers": layers}
        });
        fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
        let out = tmp.path().join(name);
        (export_png(&app, &json!([id]), &out), out.join("photo.png"))
    };
    let read_png = |path: &Path| {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };

    let (summary, base_path) = export("baseline", json!([]));
    assert_eq!(summary["ok"], 1, "{summary}");
    let before = read_png(&base_path);

    let pts = encode_stroke(
        &[
            StrokePoint {
                u: [470.0 / 1152.0, 0.5],
                pressure: 1.0,
            },
            StrokePoint {
                u: [554.0 / 1152.0, 0.5],
                pressure: 1.0,
            },
        ],
        false,
        (1152.0, 160.0),
    )
    .unwrap();
    let layers = json!([
        {
            "id": "r1",
            "type": "skin_smooth",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.3333, 0.1, 0.2222, 0.8]},
            "ai": {
                "task": "face_parts",
                "classes": ["face_skin"],
                "model": "fixture@1",
                "capability": "lite"
            },
            "params": {"mode": "freqsep", "amount": 80, "texture": 50, "dnb": 40}
        },
        {
            "id": "r2",
            "type": "dnb_manual",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.3333, 0.1, 0.2222, 0.8]},
            "params": {
                "skin_only": true,
                "strokes": [{"sign": "dodge", "flow_pct": 10.0, "radius": 0.04, "feather": 80, "pts": pts}]
            }
        }
    ]);
    let (summary, skin_path) = export("skin", layers.clone());
    assert_eq!(summary["ok"], 1, "{summary}");
    let after = read_png(&skin_path);

    // Face 1 crossing x = 512 changed; Face 2 (x = 950) stayed identical.
    let green = |pixels: &[u8], x: usize| pixels[(80 * 1152 + x) * 3 + 1];
    assert!(
        (480..544).any(|x| green(&after, x) != green(&before, x)),
        "Face 1 across tile seam must change"
    );
    for x in [900, 950, 1000] {
        assert_eq!(green(&after, x), green(&before, x), "Face 2 at x={x}");
    }

    // Removing analysis must refuse AI skin_smooth with E_INVALID_ARG.
    app.app.state::<RetouchAnalysisStore>().remove(&id);
    let (summary, _) = export("missing-analysis", layers.clone());
    assert_eq!(
        summary["failed"],
        json!([{"imageId": id, "code": "E_INVALID_ARG"}]),
        "{summary}"
    );

    let mut manual = layers[1].clone();
    manual.as_object_mut().unwrap().remove("face_ref");
    manual["params"]["skin_only"] = json!(false);
    let (summary, manual_path) = export("manual-without-analysis", json!([manual]));
    assert_eq!(summary["ok"], 1, "{summary}");
    let manual = read_png(&manual_path);
    assert!((480..544).any(|x| green(&manual, x) > green(&before, x)));
    assert_eq!(green(&manual, 950), green(&before, 950));
}

// TC-GOLD-BLM-002, TC-GOLD-SKIN-041, TC-INT-PIPE-010 (T-R02-15): R02 blemish + dark_circle
// in a closed sidecar export across the 512 px tile boundary when RetouchAnalysisStore has
// analysis, and refuse with E_INVALID_ARG when analysis is absent.
#[test]
#[allow(clippy::too_many_lines)]
fn exp_start_production_renders_r02_sidecar_across_tiles_and_refuses_missing_analysis() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{coord::RenderRegion, stroke::GuideSource},
        params::{Geometry, mask::MaskError},
    };

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo_r02.DNG");
    let dims = (1152_u32, 160_u32);
    write_dng(&raw, dims);
    // Inject a dark blemish spot across x = 512 and dark under-eye circles into the DNG strip.
    let mut dng_bytes = fs::read(&raw).unwrap();
    let count = usize::from(u16::from_le_bytes(dng_bytes[8..10].try_into().unwrap()));
    let strip = dng_bytes[10..]
        .chunks_exact(12)
        .take(count)
        .find(|f| f[..2] == 273u16.to_le_bytes())
        .map(|f| u32::from_le_bytes(f[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for y in 0..dims.1 {
        for x in 0..dims.0 {
            let fx = f64::from(x);
            let fy = f64::from(y);
            let mut v = 18_000.0 + 900.0 * (fx * 0.05).sin() * (fy * 0.05).cos();
            let ds = (fx - 512.0).hypot(fy - 80.0);
            v -= 7000.0 * (-0.5 * (ds / 4.0).powi(2)).exp();
            let ue_l = ((fx - 450.0) / 18.0).hypot((fy - 64.0) / 9.0);
            let ue_r = ((fx - 574.0) / 18.0).hypot((fy - 64.0) / 9.0);
            v -= 6000.0 * (-0.5 * ue_l.powi(2)).exp().max((-0.5 * ue_r.powi(2)).exp());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let code = v.round().clamp(1000.0, 60_000.0) as u16;
            let i = strip + ((y * dims.0 + x) as usize) * 2;
            dng_bytes[i..i + 2].copy_from_slice(&code.to_le_bytes());
        }
    }
    fs::write(&raw, &dng_bytes).unwrap();
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);

    let mut lm1 = Box::new(
        [Point3N {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; LANDMARK_COUNT],
    );
    let set_patch = |lm: &mut [Point3N; LANDMARK_COUNT], ids: &[u16], x0: f32, x1: f32| {
        let corners = [
            (x0 / 1152.0, 92.0 / 160.0),
            (x1 / 1152.0, 92.0 / 160.0),
            (x1 / 1152.0, 128.0 / 160.0),
            (x0 / 1152.0, 128.0 / 160.0),
        ];
        for (idx, &i) in ids.iter().enumerate() {
            let (x, y) = corners[idx.min(corners.len() - 1)];
            lm[usize::from(i)] = Point3N { x, y, z: 0.0 };
        }
    };
    set_patch(&mut lm1, SKIN_PATCH_LEFT, 420.0, 476.0);
    set_patch(&mut lm1, SKIN_PATCH_RIGHT, 548.0, 604.0);

    let make_face =
        |fid: u64, x0: f32, fw: f32, landmarks: Option<Box<[Point3N; LANDMARK_COUNT]>>| Face {
            face_id: FaceId(fid),
            bbox: RectN {
                x: x0 / 1152.0,
                y: 16.0 / 160.0,
                w: fw / 1152.0,
                h: 128.0 / 160.0,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks,
            iod_px: fw / 2.0,
            face_w_px: fw,
            face_h_px: 128.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        };
    let faces = Arc::new(FaceSet {
        faces: vec![
            make_face(1, 384.0, 256.0, Some(lm1)),
            make_face(2, 864.0, 200.0, None),
        ],
        space: AnalysisSpace {
            width_px_full: 1152,
            height_px_full: 160,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            1152,
            160,
            Affine2 {
                m: [[1.0 / 1152.0, 0.0, 0.0], [0.0, 1.0 / 160.0, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1 = vec![0u8; 1152 * 160];
    let mut f1_ue_l = vec![0u8; 1152 * 160];
    let mut f1_ue_r = vec![0u8; 1152 * 160];
    let mut f2 = vec![0u8; 1152 * 160];
    let mut owner = vec![255u8; 1152 * 160];
    for y in 20..140 {
        for x in 400..624 {
            let i = y * 1152 + x;
            f1[i] = 255;
            owner[i] = 0;
        }
        for x in 880..1048 {
            let i = y * 1152 + x;
            f2[i] = 255;
            owner[i] = 1;
        }
    }
    for y in 52..76 {
        for x in 424..476 {
            f1_ue_l[y * 1152 + x] = 255;
        }
        for x in 548..600 {
            f1_ue_r[y * 1152 + x] = 255;
        }
    }
    let coords = Arc::new(GeomMap::of_image(
        &Geometry::default(),
        &SourceFrame {
            size: dims,
            exif: 1,
            focal_35mm: None,
        },
        None,
    ));
    let analysis = Arc::new(FeatureAnalysis {
        key: *blake3::hash(b"export-job-r02-15").as_bytes(),
        source_size_l0: [1152, 160],
        coords,
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [17; 32],
            mask_w: 1152,
            mask_h: 160,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (MaskClass::FaceSkin, make_plane(f1)),
                        (MaskClass::UnderEyeL, make_plane(f1_ue_l)),
                        (MaskClass::UnderEyeR, make_plane(f1_ue_r)),
                    ]
                    .into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [(MaskClass::FaceSkin, make_plane(f2))].into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    });
    app.app
        .state::<RetouchAnalysisStore>()
        .set(&id, faces, analysis);

    let export = |name: &str, layers: Value| {
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "photo_r02.DNG", "size": fs::metadata(&raw).unwrap().len(),
                "fast_hash": "fixture", "kind": "raw"
            },
            "params": {"denoise": {"chroma": 0}, "sharpen": {"amount": 0}},
            "retouch": {"layers": layers}
        });
        fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
        let out = tmp.path().join(name);
        (
            export_png(&app, &json!([id]), &out),
            out.join("photo_r02.png"),
        )
    };
    let read_png = |path: &Path| {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };

    let (summary, base_path) = export("baseline", json!([]));
    assert_eq!(summary["ok"], 1, "{summary}");
    let before = read_png(&base_path);

    let layers = json!([
        {
            "id": "r_blem",
            "type": "blemish",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.3333, 0.1, 0.2222, 0.8]},
            "ai": {
                "task": "face_parts",
                "classes": ["face_skin", "protect"],
                "model": "fixture@1",
                "capability": "lite"
            },
            "params": {
                "amount": 100,
                "sensitivity": 50,
                "keep_moles": true,
                "keep_freckles": true,
                "spots": [
                    {
                        "id": "000000000001",
                        "x": 512.5 / 1152.0, "y": 80.5 / 160.0, "r": 0.025,
                        "kind": "acne", "selected": true,
                        "src": {"x": 560.5 / 1152.0, "y": 80.5 / 160.0}
                    },
                    {
                        "id": "000000000002",
                        "x": 440.5 / 1152.0, "y": 80.5 / 160.0, "r": 0.01,
                        "kind": "freckle_field", "selected": false
                    }
                ]
            }
        },
        {
            "id": "r_dc",
            "type": "dark_circle",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.3333, 0.1, 0.2222, 0.8]},
            "ai": {
                "task": "face_parts",
                "classes": ["under_eye_l", "under_eye_r"],
                "model": "fixture@1",
                "capability": "lite"
            },
            "params": {"amount": 80}
        }
    ]);
    let (summary, r02_path) = export("r02", layers.clone());
    assert_eq!(summary["ok"], 1, "{summary}");
    let after = read_png(&r02_path);

    let px = |pixels: &[u8], x: usize, y: usize| {
        let i = (y * 1152 + x) * 3;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    // Spot crossing x = 512 changed; under-eye (450, 64) brightened; unselected freckle and Face 2 unchanged.
    assert!(
        (506..519).any(|x| px(&after, x, 80) != px(&before, x, 80)),
        "blemish spot across x=512 tile seam must change"
    );
    assert!(
        px(&after, 450, 64)[1] > px(&before, 450, 64)[1],
        "under-eye dark circle must brighten"
    );
    for (c, (a, b)) in px(&after, 440, 80)
        .into_iter()
        .zip(px(&before, 440, 80))
        .enumerate()
    {
        assert!(
            a.abs_diff(b) <= 1,
            "unselected freckle channel {c} diff > 1 LSB: {a} vs {b}"
        );
    }
    for x in [900, 950, 1000] {
        for (c, (a, b)) in px(&after, x, 80)
            .into_iter()
            .zip(px(&before, x, 80))
            .enumerate()
        {
            assert!(
                a.abs_diff(b) <= 1,
                "Face 2 at x={x} channel {c} diff > 1 LSB: {a} vs {b}"
            );
        }
    }

    // Removing analysis must refuse R02 layers with E_INVALID_ARG.
    app.app.state::<RetouchAnalysisStore>().remove(&id);
    let (summary, _) = export("missing-analysis", layers);
    assert_eq!(
        summary["failed"],
        json!([{"imageId": id, "code": "E_INVALID_ARG"}]),
        "{summary}"
    );
}

// TC-INT-SKIN-072, TC-INT-SKIN-073, TC-INT-PIPE-010 (T-R03-13):
// Real DNG crossing the x = 512 tile seam: skin_redness, skin_even (with body_match) and
// skin_tone (all_skin) render across tiles, corporate context caps skin_tone from sidecar,
// missing body mask falls back to face_only, legacy layers export as identity without analysis,
// and missing analysis refuses active R03 layers with E_INVALID_ARG.
#[test]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn exp_start_production_renders_r03_sidecar_across_tiles_and_refuses_missing_analysis() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{
                CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, FACE_OVAL,
                SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
            },
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_color::oklab::OklabWork;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{coord::RenderRegion, stroke::GuideSource},
        params::{Geometry, mask::MaskError},
    };

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    const W: u32 = 1152;
    const H: u32 = 224;
    const WF: f32 = 1152.0;
    const HF: f32 = 224.0;

    let ok = OklabWork::new().unwrap();
    let in_face = |x: u32, y: u32| {
        let dx = (x as f32 + 0.5 - 512.0) / (0.48 * 144.0);
        let dy = (y as f32 + 0.5 - 88.0) / (0.52 * 144.0);
        dx * dx + dy * dy <= 1.0
    };
    let in_neck = |x: u32, y: u32| {
        !in_face(x, y) && (x as f32 - 512.0).abs() <= 36.0 && (158.0..=194.0).contains(&(y as f32))
    };
    let in_body =
        |x: u32, y: u32| in_neck(x, y) || ((440..584).contains(&x) && (184..216).contains(&y));

    let tmp = tempfile::tempdir().unwrap();
    let raw = tmp.path().join("photo_r03.DNG");
    write_dng(&raw, (W, H));
    let mut dng_bytes = fs::read(&raw).unwrap();
    let count = usize::from(u16::from_le_bytes(dng_bytes[8..10].try_into().unwrap()));
    let strip = dng_bytes[10..]
        .chunks_exact(12)
        .take(count)
        .find(|f| f[..2] == 273u16.to_le_bytes())
        .map(|f| u32::from_le_bytes(f[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for y in 0..H {
        for x in 0..W {
            let (fx, fy) = (x as f32, y as f32);
            let da = 0.010 * (fx * 0.06).sin() * (fy * 0.06).cos();
            let db = 0.010 * (fx * 0.05 + fy * 0.04).cos();
            let red = 0.042 * (-0.5 * ((fx - 512.0).hypot(fy - 88.0) / 10.0).powi(2)).exp();
            let lab = if in_body(x, y) {
                [0.75, 0.048 + 0.5 * da, 0.074 + 0.5 * db]
            } else {
                [0.85, 0.052 + da + red, 0.062 + db]
            };
            let rgb = ok.to_work(lab.map(f64::from));
            let c = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let code = (rgb[c] * 48_000.0).round().clamp(1000.0, 60_000.0) as u16;
            let i = strip + ((y * W + x) as usize) * 2;
            dng_bytes[i..i + 2].copy_from_slice(&code.to_le_bytes());
        }
    }
    fs::write(&raw, &dng_bytes).unwrap();
    let app = production_app(tmp.path());
    let id = app.index_image(&raw);

    let at = |u: f32, v: f32| Point3N {
        x: (512.0 + u * 144.0) / WF,
        y: (88.0 + v * 144.0) / HF,
        z: 0.0,
    };
    let mut points = Box::new([at(0.0, 0.0); LANDMARK_COUNT]);
    points[usize::from(CHEEK_LEFT)] = at(0.28, 0.22);
    points[usize::from(CHEEK_RIGHT)] = at(-0.28, 0.22);
    points[usize::from(EYE_CORNER_OUTER_LEFT)] = at(0.16, -0.08);
    points[usize::from(EYE_CORNER_OUTER_RIGHT)] = at(-0.16, -0.08);
    points[152] = at(0.0, 0.50);
    for (patch, [u, v]) in [
        (SKIN_PATCH_LEFT, [0.22, 0.08]),
        (SKIN_PATCH_RIGHT, [-0.22, 0.08]),
        (SKIN_PATCH_FOREHEAD, [0.0, -0.28]),
    ] {
        let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
        for (&idx, [du, dv]) in patch.iter().zip(ring) {
            points[usize::from(idx)] = at(u + du, v + dv);
        }
    }
    for (k, &idx) in FACE_OVAL.iter().enumerate() {
        let theta = std::f32::consts::TAU * k as f32 / FACE_OVAL.len() as f32;
        points[usize::from(idx)] = at(0.48 * theta.cos(), 0.52 * theta.sin());
    }
    let faces = Arc::new(FaceSet {
        faces: vec![Face {
            face_id: FaceId(1),
            bbox: RectN {
                x: (512.0 - 72.0) / WF,
                y: (88.0 - 79.2) / HF,
                w: 144.0 / WF,
                h: 158.4 / HF,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: Some(points),
            iod_px: 64.8,
            face_w_px: 144.0,
            face_h_px: 144.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        }],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let plane = |f: &dyn Fn(u32, u32) -> u8| {
        let data: Vec<u8> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y))
            .collect();
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / WF, 0.0, 0.0], [0.0, 1.0 / HF, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let make_analysis = |with_body: bool| {
        let coords = Arc::new(GeomMap::of_image(
            &Geometry::default(),
            &SourceFrame {
                size: (W, H),
                exif: 1,
                focal_35mm: None,
            },
            None,
        ));
        let mut global = BTreeMap::new();
        if with_body {
            global.insert(
                MaskClass::BodySkin,
                plane(&|x, y| u8::from(in_body(x, y)) * 255),
            );
        }
        Arc::new(FeatureAnalysis {
            key: *blake3::hash(&[b'r', b'0', b'3', u8::from(with_body)]).as_bytes(),
            source_size_l0: [W, H],
            coords,
            guide: Arc::new(NoGuide),
            masks: Arc::new(MaskSet {
                capability: Capability::Reduced,
                faceset_hash: [23; 32],
                mask_w: W,
                mask_h: H,
                global,
                faces: vec![FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (
                            MaskClass::FaceSkin,
                            plane(&|x, y| u8::from(in_face(x, y)) * 255),
                        ),
                        (
                            MaskClass::Neck,
                            plane(&|x, y| u8::from(in_neck(x, y)) * 255),
                        ),
                    ]
                    .into(),
                }],
                face_owner: Some(plane(&|x, y| if in_face(x, y) { 0 } else { 255 })),
                models: Vec::new(),
                impl_version: 1,
            }),
            faces: Vec::new(),
        })
    };
    app.app
        .state::<RetouchAnalysisStore>()
        .set(&id, Arc::clone(&faces), make_analysis(true));

    let export = |name: &str, layers: Value, ev: f32, context_id: Option<&str>| {
        let mut doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "photo_r03.DNG", "size": fs::metadata(&raw).unwrap().len(),
                "fast_hash": "fixture", "kind": "raw"
            },
            "params": {"exposure": {"ev": ev}, "denoise": {"chroma": 0}, "sharpen": {"amount": 0}},
            "retouch": {"layers": layers}
        });
        if let Some(ctx) = context_id {
            doc["meta"] = json!({"context_id": ctx});
        }
        fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
        let out = tmp.path().join(name);
        (
            export_png(&app, &json!([id]), &out),
            out.join("photo_r03.png"),
        )
    };
    let read_png = |path: &Path| {
        let mut reader = png::Decoder::new(BufReader::new(File::open(path).unwrap()))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };
    let px = |pixels: &[u8], x: usize, y: usize| {
        let i = (y * W as usize + x) * 3;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };

    let (summary, base_path) = export("baseline", json!([]), 0.0, None);
    assert_eq!(summary["ok"], 1, "{summary}");
    let before = read_png(&base_path);

    let f1_ref = json!({"faceId": "0000000000000001", "bboxNorm": [0.382, 0.039, 0.125, 0.707]});
    let ai = |classes: &[&str]| {
        json!({
            "task": "face_parts",
            "classes": classes,
            "model": "fixture@1",
            "capability": "lite"
        })
    };
    let layers = json!([
        {
            "id": "r_red",
            "type": "skin_redness",
            "enabled": true,
            "opacity": 100,
            "face_ref": f1_ref,
            "ai": ai(&["face_skin"]),
            "params": {"amount": 90}
        },
        {
            "id": "r_even",
            "type": "skin_even",
            "enabled": true,
            "opacity": 100,
            "face_ref": f1_ref,
            "ai": ai(&["face_skin", "neck", "body_skin"]),
            "params": {"amount": 80, "body_match": 80}
        },
        {
            "id": "r_tone",
            "type": "skin_tone",
            "enabled": true,
            "opacity": 100,
            "face_ref": f1_ref,
            "ai": ai(&["face_skin", "body_skin"]),
            "params": {"preset": "cool_white", "amount": 100, "apply_to": "all_skin"}
        }
    ]);
    let (summary, r03_path) = export("r03", layers.clone(), 0.0, None);
    assert_eq!(summary["ok"], 1, "{summary}");
    let after = read_png(&r03_path);

    // Face pixels crossing the x = 512 tile seam and body pixels changed; background unchanged.
    assert!(
        (506..519).any(|x| px(&after, x, 88) != px(&before, x, 88)),
        "R03 face edit across x=512 tile seam must change"
    );
    assert!(
        (480..540).any(|x| px(&after, x, 200) != px(&before, x, 200)),
        "single-face all_skin/body_match must affect body skin"
    );
    for x in [100, 200, 900] {
        for (c, (a, b)) in px(&after, x, 88)
            .into_iter()
            .zip(px(&before, x, 88))
            .enumerate()
        {
            assert!(
                a.abs_diff(b) <= 1,
                "background x={x} channel {c} diff > 1 LSB: {a} vs {b}"
            );
        }
    }

    // Corporate context (max_delta_L = 4) sidecar exports cleanly.
    let (summary, corp_path) = export("r03-corp", layers.clone(), 0.0, Some("corporate"));
    assert_eq!(summary["ok"], 1, "{summary}");
    let corp = read_png(&corp_path);
    assert!(
        (506..519).any(|x| px(&corp, x, 88) != px(&before, x, 88)),
        "corporate context R03 export must still apply skin edits"
    );

    // Missing BodySkin mask falls back to face_only, leaving body pixels unchanged.
    app.app
        .state::<RetouchAnalysisStore>()
        .set(&id, faces, make_analysis(false));
    let (summary, no_body_path) = export("r03-no-body", layers.clone(), 0.0, None);
    assert_eq!(summary["ok"], 1, "{summary}");
    let no_body = read_png(&no_body_path);
    for x in [480, 512, 540] {
        for (c, (a, b)) in px(&no_body, x, 200)
            .into_iter()
            .zip(px(&before, x, 200))
            .enumerate()
        {
            assert!(
                a.abs_diff(b) <= 1,
                "missing body mask fallback x={x} channel {c} diff > 1 LSB: {a} vs {b}"
            );
        }
    }

    // Without analysis: legacy R03 layers export as identity; active R03 layers return E_INVALID_ARG.
    app.app.state::<RetouchAnalysisStore>().remove(&id);
    let legacy = json!([{
        "id": "r_legacy",
        "type": "skin_even",
        "enabled": true,
        "opacity": 100
    }]);
    let (summary, legacy_path) = export("r03-legacy", legacy, 0.0, None);
    assert_eq!(summary["ok"], 1, "{summary}");
    let legacy_px = read_png(&legacy_path);
    assert!(
        (506..519).all(|x| px(&legacy_px, x, 88)
            .into_iter()
            .zip(px(&before, x, 88))
            .all(|(a, b)| a.abs_diff(b) <= 1)),
        "legacy R03 layer must render identity"
    );

    let (summary, _) = export("missing-analysis", layers, 0.0, None);
    assert_eq!(
        summary["failed"],
        json!([{"imageId": id, "code": "E_INVALID_ARG"}]),
        "{summary}"
    );
}
