//! T-P12-12: export jobs that stop for a full disk, a read-only folder or an existing file, and
//! go on after the answer (REQ-P12-16, REQ-P12-18), over real IPC and the real PNG encoder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use literaw_app::export::job::{DecodedExport, ExportImage, ExportRenderer, ExportRunner};
use literaw_app::export::pause::low_space;
use literaw_app::export::pipeline::DeferredEncoder;
use literaw_app::ipc::commands;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobPauseReason, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::edit_session::EditSession;
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use literaw_io::export::ExportSettings;
use literaw_io::export::encode::{Encoder, ExportError, RowInfo, RowSink, SinkErr};
use literaw_io::export::metadata::{EncodedMetadata, SourceMeta};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(10);
const LOW_RAM: u64 = 2_000_000_000;
const HIGH_RAM: u64 = 4_000_000_000;

struct Events(Sender<JobEvent>);

impl JobEventSink for Events {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

impl LibrarySink for Events {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

/// Writes 4 x 4 pixels; `full` makes it run out of space halfway through an image.
#[derive(Default)]
struct Renderer {
    full: AtomicBool,
    /// Images that still fit while `full`.
    room: usize,
    renders: AtomicUsize,
    /// Makes the destination read-only once the rows of the third image are written.
    lock_third: bool,
    unreadable: Option<String>,
}

impl ExportRenderer for Renderer {
    fn decode(
        &self,
        image: &ExportImage,
        _: &CancellationToken,
    ) -> Result<DecodedExport, ErrorCode> {
        if self.unreadable.as_deref() == Some(image.image_id()) {
            return Err(ErrorCode::Permission);
        }
        Ok(DecodedExport {
            src_size: (4, 4),
            meta: SourceMeta::default(),
            payload: Box::new(()),
        })
    }

    fn render(
        &self,
        _: &ExportImage,
        _: DecodedExport,
        (width, height): (u32, u32),
        settings: &ExportSettings,
        sink: &mut dyn RowSink,
        _: &CancellationToken,
    ) -> Result<(), ErrorCode> {
        let n = self.renders.fetch_add(1, Ordering::SeqCst) + 1;
        let failed = |_| ErrorCode::Unknown;
        sink.begin(RowInfo {
            width,
            height,
            channels: 3,
            bits: 8,
        })
        .map_err(failed)?;
        for y in 0..height {
            if y == height / 2 && self.full.load(Ordering::SeqCst) && n > self.room {
                return Err(ErrorCode::ExportDisk);
            }
            sink.push_band(y, 1, &vec![90; width as usize * 3])
                .map_err(failed)?;
        }
        if self.lock_third
            && n == 3
            && let literaw_io::export::Destination::Folder { path } = &settings.destination
        {
            read_only(Path::new(path), true);
        }
        sink.finish().map_err(failed)
    }
}

struct TestApp {
    _app: tauri::App<tauri::test::MockRuntime>,
    webview: tauri::WebviewWindow<tauri::test::MockRuntime>,
    events: Receiver<JobEvent>,
    sessions: SessionRegistry,
    tmp: tempfile::TempDir,
}

impl TestApp {
    fn new(renderer: Arc<Renderer>, ram: u64) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("out")).unwrap();
        fs::create_dir(tmp.path().join("other")).unwrap();
        let (tx, events) = channel();
        let sink = Arc::new(Events(tx));
        let sessions = SessionRegistry::default();
        let app = mock_builder()
            .manage(sessions.clone())
            .manage(Library::open(tmp.path().join("index.db"), sink.clone()).unwrap())
            .manage(JobRegistry::with_sink(sink))
            .manage(ExportRunner::with_renderer(renderer).with_ram(ram))
            .invoke_handler(tauri::generate_handler![
                commands::exp_start,
                commands::exp_cancel,
                commands::exp_pending_prompt,
                commands::exp_resolve_conflict,
                commands::exp_resume_after_error
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        Self {
            _app: app,
            webview,
            events,
            sessions,
            tmp,
        }
    }

    fn dir(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::new(),
            invoke_key: INVOKE_KEY.to_owned(),
        };
        match get_ipc_response(&self.webview, request)? {
            InvokeResponseBody::Json(raw) => Ok(serde_json::from_str(&raw).unwrap()),
            InvokeResponseBody::Raw(_) => panic!("raw response"),
        }
    }

    /// Exports `sources` (image `i{n}` each) as PNG to `out`; returns the job id.
    fn start(&self, sources: &[PathBuf], overwrite: &str) -> String {
        let ids: Vec<String> = (0..sources.len()).map(|n| format!("i{n}")).collect();
        for (id, path) in ids.iter().zip(sources) {
            let kind = SourceKind::Raw;
            let store = ParamStore::new(DevelopParams::defaults_for(kind), kind);
            let view = Roi {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            };
            let session = EditSession::new(id, id, store, (view, 1), channel().0, |_| {});
            self.sessions.open(session.bind_sidecar(path.clone(), None));
        }
        let settings = json!({
            "format": {"kind": "png", "bits": "8"},
            "colorSpace": "srgb",
            "destination": {"kind": "folder", "path": self.dir("out")},
            "overwrite": overwrite
        });
        let started = self
            .invoke(
                "exp_start",
                json!({"sessionIds": ids, "settings": settings}),
            )
            .unwrap();
        started["jobId"].as_str().unwrap().to_owned()
    }

    /// The next pause or terminal event. No event may name a file or a folder (REQ-P12-28).
    fn next(&self) -> JobEvent {
        loop {
            let event = self.events.recv_timeout(WAIT).unwrap();
            let text = format!("{event:?}");
            let tmp = self.tmp.path().to_string_lossy();
            assert!(!text.contains(&*tmp) && !text.contains(".png"), "{text}");
            assert!(!text.contains("Khách"), "{text}");
            if !matches!(event, JobEvent::Progress(_) | JobEvent::QueueChanged(_)) {
                return event;
            }
        }
    }

    fn paused(&self, job: &str, reason: JobPauseReason) -> Value {
        match self.next() {
            JobEvent::Paused(p) => assert_eq!((p.job_id.0.as_str(), p.reason), (job, reason)),
            other => panic!("expected a pause, got {other:?}"),
        }
        self.invoke("exp_pending_prompt", json!({"jobId": job}))
            .unwrap()
    }

    fn summary(&self) -> Value {
        match self.next() {
            JobEvent::Done(d) => d.summary,
            other => panic!("expected the end of the job, got {other:?}"),
        }
    }

    fn resume(&self, job: &str, action: &str, folder: Option<&Path>) -> Result<Value, Value> {
        self.invoke(
            "exp_resume_after_error",
            json!({"jobId": job, "action": action, "folder": folder}),
        )
    }

    fn resolve(&self, job: &str, choice: &str, all: bool) -> Result<Value, Value> {
        self.invoke(
            "exp_resolve_conflict",
            json!({"jobId": job, "choice": choice, "applyAll": all}),
        )
    }
}

fn sources(app: &TestApp, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|n| app.dir(&format!("Khách {n:02}.ARW")))
        .collect()
}

fn files(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn names(range: std::ops::Range<usize>) -> BTreeSet<String> {
    range.map(|n| format!("Khách {n:02}.png")).collect()
}

// TC-INT-IO-010
#[test]
fn full_disk_asks_once_and_goes_on_in_another_folder() {
    for ram in [LOW_RAM, HIGH_RAM] {
        let renderer = Arc::new(Renderer {
            full: true.into(),
            room: 5,
            ..Renderer::default()
        });
        let app = TestApp::new(renderer.clone(), ram);
        let job = app.start(&sources(&app, 30), "rename");

        let prompt = app.paused(&job, JobPauseReason::Disk);
        assert_eq!(
            prompt,
            json!({"imageId": "i5", "candidateName": null, "reason": "disk"})
        );
        // No temporary file is left.
        assert_eq!(files(&app.dir("out")), names(0..5));
        assert_eq!(renderer.renders.load(Ordering::SeqCst), 6);

        // Bad answers leave the job paused.
        let err = app.resolve(&job, "rename", false).unwrap_err();
        assert_eq!(err["code"], "E_INVALID_STATE");
        for folder in [None, Some(Path::new("relative"))] {
            let err = app.resume(&job, "changeFolder", folder).unwrap_err();
            assert_eq!(err["code"], "E_INVALID_ARG");
            assert_eq!(err["params"]["path"], "/folder");
        }

        renderer.full.store(false, Ordering::SeqCst);
        app.resume(&job, "changeFolder", Some(&app.dir("other")))
            .unwrap();
        let summary = app.summary();
        assert_eq!(summary["ok"], 30);
        assert_eq!(summary["failed"], json!([]));
        assert_eq!(files(&app.dir("out")), names(0..5));
        assert_eq!(files(&app.dir("other")), names(5..30));

        // The job is over, so nothing is left to answer.
        let err = app
            .invoke("exp_pending_prompt", json!({"jobId": job}))
            .unwrap_err();
        assert_eq!(err["code"], "E_NOT_FOUND");
    }
}

// TC-INT-IO-010
#[test]
fn full_disk_pauses_again_after_a_useless_retry_and_cancel_ends_the_job() {
    let renderer = Arc::new(Renderer {
        full: true.into(),
        room: 1,
        ..Renderer::default()
    });
    let app = TestApp::new(renderer, HIGH_RAM);
    let job = app.start(&sources(&app, 4), "rename");
    app.paused(&job, JobPauseReason::Disk);
    app.resume(&job, "retry", None).unwrap();
    app.paused(&job, JobPauseReason::Disk);
    app.resume(&job, "cancel", None).unwrap();
    assert!(matches!(app.next(), JobEvent::Cancelled(_)));
    assert_eq!(files(&app.dir("out")), names(0..1));
}

struct FullDisk;

impl RowSink for FullDisk {
    fn begin(&mut self, _: RowInfo) -> Result<(), SinkErr> {
        Ok(())
    }
    fn push_band(&mut self, _: u32, _: u32, _: &[u8]) -> Result<(), SinkErr> {
        Err(SinkErr::Disk)
    }
    fn restart(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SinkErr> {
        Ok(())
    }
    fn abort(&mut self) {}
}

impl Encoder for FullDisk {
    fn new_temp(
        _: &Path,
        _: &str,
        _: &ExportSettings,
        _: &[u8],
        _: &EncodedMetadata,
    ) -> Result<Self, ExportError> {
        Ok(Self)
    }
    fn commit(self, _: bool) -> Result<PathBuf, ExportError> {
        Err(ExportError::Disk)
    }
}

// TC-INT-IO-010: the cause survives a renderer that reports every sink error as unknown.
#[test]
fn deferred_encoder_remembers_the_disk_error() {
    let mut sink = DeferredEncoder::new(FullDisk, CancellationToken::new());
    assert_eq!(sink.write_error(), None);
    sink.push_band(0, 1, &[0; 3]).unwrap_err();
    assert_eq!(sink.write_error(), Some(ErrorCode::ExportDisk));
}

// TC-INT-EXP-007: warns below estimate x 1.2, also for a folder that does not exist yet.
#[test]
fn low_space_is_reported_before_the_job() {
    let tmp = tempfile::tempdir().unwrap();
    let new_folder = tmp.path().join("a/b");
    let free = |dir: &Path| {
        assert_eq!(dir, tmp.path());
        Ok(50_000_000)
    };
    let warning = low_space(&new_folder, 45e6, free).unwrap();
    assert!((warning.free_bytes - 50e6).abs() < 1.0);
    assert!((warning.need_bytes - 54e6).abs() < 1.0);
    assert!(low_space(&new_folder, 41e6, free).is_none());
    let unknown = |_: &Path| Err(io::ErrorKind::Unsupported.into());
    assert!(low_space(tmp.path(), 1e12, unknown).is_none());
}

#[cfg(unix)]
fn read_only(dir: &Path, on: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mode = if on { 0o555 } else { 0o755 };
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

/// The read-only attribute of a Windows folder does not stop new files.
#[cfg(not(unix))]
fn read_only(_: &Path, _: bool) {
    unimplemented!("needs an ACL");
}

// TC-INT-EXP-007
#[cfg(unix)]
#[test]
fn read_only_folder_asks_once_and_retry_exports_everything() {
    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let out = app.dir("out");
    read_only(&out, true);
    let job = app.start(&sources(&app, 30), "rename");
    let prompt = app.paused(&job, JobPauseReason::Permission);
    assert_eq!(prompt["reason"], "permission");
    assert_eq!(prompt["imageId"], "i0");
    read_only(&out, false);
    app.resume(&job, "retry", None).unwrap();
    assert_eq!(app.summary()["ok"], 30);
    assert_eq!(files(&out), names(0..30));
}

// TC-INT-EXP-007: the failure shows up in the final rename, while the next image is rendering.
#[cfg(unix)]
#[test]
fn failed_commit_redoes_the_image_under_its_own_name() {
    let renderer = Arc::new(Renderer {
        lock_third: true,
        ..Renderer::default()
    });
    let app = TestApp::new(renderer, HIGH_RAM);
    let out = app.dir("out");
    let job = app.start(&sources(&app, 8), "rename");
    app.paused(&job, JobPauseReason::Permission);
    read_only(&out, false);
    app.resume(&job, "retry", None).unwrap();
    assert_eq!(app.summary()["ok"], 8);
    assert_eq!(files(&out), names(0..8));
}

// TC-INT-EXP-007: a source that cannot be read is one failed image, not a reason to stop.
#[test]
fn unreadable_source_does_not_pause() {
    let renderer = Arc::new(Renderer {
        unreadable: Some("i1".into()),
        ..Renderer::default()
    });
    let app = TestApp::new(renderer, HIGH_RAM);
    app.start(&sources(&app, 3), "rename");
    let summary = app.summary();
    assert_eq!(summary["ok"], 2);
    assert_eq!(
        summary["failed"],
        json!([{"imageId": "i1", "code": "E_PERMISSION"}])
    );
}

/// `out` holds `A.png` and `A-1.png`; both sources are called `A`.
fn conflict(app: &TestApp) -> [PathBuf; 2] {
    for name in ["A.png", "A-1.png"] {
        fs::write(app.dir("out").join(name), b"old").unwrap();
    }
    [app.dir("x/A.ARW"), app.dir("y/A.ARW")]
}

fn old(app: &TestApp, name: &str) -> bool {
    fs::read(app.dir("out").join(name)).unwrap() == b"old"
}

// TC-INT-IO-011 (AC-P12-13)
#[test]
fn conflict_overwrites_only_after_the_answer() {
    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let job = app.start(&conflict(&app), "ask");
    let prompt = app.paused(&job, JobPauseReason::Conflict);
    assert_eq!(
        prompt,
        json!({"imageId": "i0", "candidateName": "A.png", "reason": "conflict"})
    );
    assert!(old(&app, "A.png"));
    let err = app.resume(&job, "retry", None).unwrap_err();
    assert_eq!(err["code"], "E_INVALID_STATE");

    app.resolve(&job, "overwrite", true).unwrap();
    assert_eq!(app.summary()["ok"], 2);
    assert!(!old(&app, "A.png"));
    // The second image of the job never replaces the first one.
    assert!(old(&app, "A-1.png"));
    let expected = ["A.png", "A-1.png", "A-2.png"].map(str::to_owned);
    assert_eq!(files(&app.dir("out")), expected.into());
}

// TC-INT-IO-011 (AC-P12-13)
#[test]
fn conflict_answers_apply_to_one_image_or_to_all() {
    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let job = app.start(&conflict(&app), "ask");
    app.paused(&job, JobPauseReason::Conflict);
    app.resolve(&job, "skip", false).unwrap();
    let prompt = app.paused(&job, JobPauseReason::Conflict);
    assert_eq!(prompt["imageId"], "i1");
    app.resolve(&job, "rename", false).unwrap();
    let summary = app.summary();
    assert_eq!(summary["ok"], 1);
    assert_eq!(summary["skipped"], json!(["i0"]));
    assert!(old(&app, "A.png") && old(&app, "A-1.png"));
    assert!(app.dir("out").join("A-2.png").is_file());

    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let job = app.start(&conflict(&app), "ask");
    app.paused(&job, JobPauseReason::Conflict);
    app.resolve(&job, "skip", true).unwrap();
    assert_eq!(app.summary()["skipped"], json!(["i0", "i1"]));
}

// REQ-P12-04: "overwrite" must not replace a photo that is being exported.
#[test]
fn conflict_overwrite_never_replaces_a_source() {
    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let source = app.dir("out").join("A.png");
    fs::write(&source, b"old").unwrap();
    let job = app.start(&[source], "ask");
    app.paused(&job, JobPauseReason::Conflict);
    app.resolve(&job, "overwrite", false).unwrap();
    assert_eq!(app.summary()["ok"], 1);
    assert!(old(&app, "A.png"));
    assert!(app.dir("out").join("A-1.png").is_file());
}

#[test]
fn exp_cancel_ends_a_job_that_waits_for_an_answer() {
    let app = TestApp::new(Arc::default(), HIGH_RAM);
    let job = app.start(&conflict(&app), "ask");
    app.paused(&job, JobPauseReason::Conflict);
    app.invoke("exp_cancel", json!({"jobId": job})).unwrap();
    assert!(matches!(app.next(), JobEvent::Cancelled(_)));
    let err = app.resolve(&job, "skip", false).unwrap_err();
    assert_eq!(err["code"], "E_NOT_FOUND");
}
