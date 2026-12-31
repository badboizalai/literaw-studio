//! T-U08-13: the durable export queue over real IPC, the real PNG encoder and a real `queue.json`
//! (REQ-U08-19…23).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::commands::queue;
use literaw_app::export::job::{DecodedExport, ExportImage, ExportRenderer, ExportRunner};
use literaw_app::ipc::commands;
use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobPauseReason, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_io::export::ExportSettings;
use literaw_io::export::encode::{RowInfo, RowSink};
use literaw_io::export::metadata::SourceMeta;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, sidecar_path};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(10);
const LOW_RAM: u64 = 2_000_000_000;
const HIGH_RAM: u64 = 4_000_000_000;
const CRASH_ROOT: &str = "LITERAW_TEST_QUEUE_CRASH_ROOT";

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

/// Writes 4 x 4 pixels. The render with number `hold` waits until it is cancelled or let go.
#[derive(Default)]
struct Renderer {
    hold: AtomicUsize,
    /// Kills the process in the middle of the render with this number.
    crash: usize,
    fail: Mutex<Option<String>>,
    renders: AtomicUsize,
    active: AtomicUsize,
    most_active: AtomicUsize,
    /// Image and vibrance of every render that was not cancelled.
    log: Mutex<Vec<(String, i32)>>,
}

impl ExportRenderer for Renderer {
    fn decode(&self, _: &ExportImage, _: &CancellationToken) -> Result<DecodedExport, ErrorCode> {
        Ok(DecodedExport {
            src_size: (4, 4),
            meta: SourceMeta::default(),
            payload: Box::new(()),
        })
    }

    fn render(
        &self,
        image: &ExportImage,
        _: DecodedExport,
        (width, height): (u32, u32),
        _: &ExportSettings,
        sink: &mut dyn RowSink,
        cancel: &CancellationToken,
    ) -> Result<(), ErrorCode> {
        let n = self.renders.fetch_add(1, Ordering::SeqCst) + 1;
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_active.fetch_max(active, Ordering::SeqCst);
        let result = (|| {
            let failed = |_| ErrorCode::Unknown;
            sink.begin(RowInfo {
                width,
                height,
                channels: 3,
                bits: 8,
            })
            .map_err(failed)?;
            if n == self.crash {
                std::process::exit(42);
            }
            while self.hold.load(Ordering::SeqCst) == n {
                if cancel.is_cancelled() {
                    return Err(ErrorCode::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            if self.fail.lock().unwrap().as_deref() == Some(image.image_id()) {
                return Err(ErrorCode::DecodeCorrupt);
            }
            for y in 0..height {
                sink.push_band(y, 1, &vec![90; width as usize * 3])
                    .map_err(failed)?;
            }
            sink.finish().map_err(failed)
        })();
        self.active.fetch_sub(1, Ordering::SeqCst);
        if result.is_ok() {
            let params = serde_json::to_value(image.params()).unwrap();
            let vibrance = i32::try_from(params["vibrance"].as_i64().unwrap()).unwrap();
            self.log
                .lock()
                .unwrap()
                .push((image.image_id().to_owned(), vibrance));
        }
        result
    }
}

struct TestApp {
    _app: tauri::App<tauri::test::MockRuntime>,
    webview: tauri::WebviewWindow<tauri::test::MockRuntime>,
    events: Receiver<JobEvent>,
    jobs: JobRegistry,
    library: Library,
    renderer: Arc<Renderer>,
    root: PathBuf,
}

impl TestApp {
    /// An app whose queue lives in `root/queue/queue.json`.
    fn new(root: &Path, renderer: Renderer, ram: u64) -> Self {
        let (tx, events) = channel();
        let sink = Arc::new(Events(tx));
        let library = Library::open(root.join("index.db"), sink.clone()).unwrap();
        let jobs = JobRegistry::with_sink(sink);
        let renderer = Arc::new(renderer);
        let runner = ExportRunner::with_renderer(renderer.clone()).with_ram(ram);
        runner.queue().restore(&jobs, queue_file(root));
        let app = mock_builder()
            .manage(SessionRegistry::default())
            .manage(library.clone())
            .manage(jobs.clone())
            .manage(runner)
            .invoke_handler(tauri::generate_handler![
                commands::exp_start,
                commands::exp_cancel,
                queue::exp_queue_list,
                queue::exp_pause,
                queue::exp_resume,
                queue::exp_queue_reorder,
                queue::exp_queue_retry_failed,
                queue::exp_queue_discard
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
            jobs,
            library,
            renderer,
            root: root.to_owned(),
        }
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

    fn job(&self, cmd: &str, job: &str) -> Result<Value, String> {
        self.invoke(cmd, json!({"jobId": job}))
            .map_err(|e| e["code"].as_str().unwrap().to_owned())
    }

    /// Indexes `count` photos with vibrance 10 in their sidecars.
    fn photos(&self, count: usize) -> Vec<String> {
        let dir = self.root.join("Khách hàng");
        fs::create_dir_all(&dir).unwrap();
        let paths: Vec<_> = (0..count)
            .map(|n| dir.join(format!("Cô dâu {n:03}.ARW")))
            .collect();
        for path in &paths {
            fs::write(path, b"fixture-raw").unwrap();
            write_sidecar(path, 10);
        }
        let folder = self.library.open_path(&paths[0]).unwrap().folder_id;
        self.library
            .run_scan(self.jobs.start(JobKind::Scan), &folder, false);
        while self.events.try_recv().is_ok() {}
        paths
            .iter()
            .map(|path| self.library.open_path(path).unwrap().image_id.unwrap())
            .collect()
    }

    /// Exports to `root/<out>` as `1.png`, `2.png`…
    fn export(&self, ids: &[String], out: &str) -> String {
        let settings = json!({
            "format": {"kind": "png", "bits": "8"},
            "colorSpace": "srgb",
            "destination": {"kind": "folder", "path": self.root.join(out)},
            "filenameTemplate": "{seq:1}"
        });
        let started = self
            .invoke("exp_start", json!({"imageIds": ids, "settings": settings}))
            .unwrap();
        assert_eq!(started["total"], ids.len());
        started["jobId"].as_str().unwrap().to_owned()
    }

    /// `[jobId, state, position, done, total]` of every listed job.
    fn list(&self) -> Vec<Value> {
        let queue = self.invoke("exp_queue_list", json!({})).unwrap();
        assert_eq!(queue["maxConcurrentExports"], 1);
        rows(&queue)
    }

    fn until_render(&self, n: usize) {
        until(|| self.renderer.renders.load(Ordering::SeqCst) >= n);
    }

    fn release(&self) {
        self.renderer.hold.store(0, Ordering::SeqCst);
    }

    /// The next event that is neither progress nor a queue change; none may name a file.
    fn next(&self) -> JobEvent {
        loop {
            let event = self.events.recv_timeout(WAIT).unwrap();
            let text = format!("{event:?}");
            assert!(!text.contains("Cô dâu") && !text.contains(".png"), "{text}");
            match event {
                JobEvent::Progress(_) => {}
                JobEvent::QueueChanged(q) => {
                    assert!(q.0.jobs.iter().all(|job| job.errors.is_empty()));
                }
                event => return event,
            }
        }
    }

    fn done(&self, job: &str) -> Value {
        match self.next() {
            JobEvent::Done(done) if done.job_id.0 == job => done.summary,
            other => panic!("expected the end of {job}, got {other:?}"),
        }
    }

    fn cancelled(&self, job: &str) {
        match self.next() {
            JobEvent::Cancelled(end) => assert_eq!(end.job_id.0, job),
            other => panic!("expected a cancel, got {other:?}"),
        }
    }

    fn rendered(&self) -> Vec<(String, i32)> {
        self.renderer.log.lock().unwrap().clone()
    }
}

fn rows(queue: &Value) -> Vec<Value> {
    let jobs = queue["jobs"].as_array().unwrap().iter();
    jobs.map(|j| json!([j["jobId"], j["state"], j["position"], j["done"], j["total"]]))
        .collect()
}

fn until(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < WAIT, "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn queue_file(root: &Path) -> PathBuf {
    root.join("queue").join("queue.json")
}

fn saved(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(queue_file(root)).unwrap()).unwrap()
}

fn write_sidecar(path: &Path, vibrance: i32) {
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
}

/// Every file in the folder, temporary ones too.
fn files(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return BTreeSet::new();
    };
    entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn names(numbers: impl IntoIterator<Item = usize>) -> BTreeSet<String> {
    numbers.into_iter().map(|n| format!("{n}.png")).collect()
}

fn holding(n: usize) -> Renderer {
    Renderer {
        hold: n.into(),
        ..Renderer::default()
    }
}

// TC-UNIT-BAT-005 (AC-U08-15): one export runs, the others wait in an order the user can change,
// and a sync does not wait for any of them.
#[test]
fn exports_wait_their_turn_and_sync_does_not() {
    let tmp = tempfile::tempdir().unwrap();
    let app = TestApp::new(tmp.path(), holding(1), LOW_RAM);
    let ids = app.photos(6);
    let a = app.export(&ids, "a");
    app.until_render(1);
    let b = app.export(&ids[..2], "b");
    let c = app.export(&ids[2..4], "c");
    let single = app.export(&ids[..1], "single");
    assert_eq!(
        app.list(),
        [
            json!([a, "running", null, 0, 6]),
            json!([b, "queued", 0, 0, 2]),
            json!([c, "queued", 1, 0, 2]),
            json!([single, "queued", 2, 0, 1]),
        ]
    );

    let mut sync = app.jobs.enqueue(JobKind::BatchSync);
    let positions: Vec<_> = app.list().iter().map(|job| job[2].clone()).collect();
    assert_eq!(json!(positions), json!([null, 0, 1, 2, 0]));
    sync.begin().unwrap();
    sync.done(json!({}));
    assert!(matches!(app.next(), JobEvent::Done(_)));
    assert_eq!(app.list().len(), 4);

    let reorder = |job: &str, position: u32| {
        app.invoke(
            "exp_queue_reorder",
            json!({"jobId": job, "position": position}),
        )
        .map(|queue| rows(&queue))
        .map_err(|e| e["code"].as_str().unwrap().to_owned())
    };
    assert_eq!(
        reorder(&c, 0).unwrap()[1..3],
        [json!([c, "queued", 0, 0, 2]), json!([b, "queued", 1, 0, 2])]
    );
    let order: Vec<_> = saved(tmp.path())["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| job["job_id"].clone())
        .collect();
    assert_eq!(json!(order), json!([a, c, b]));
    // Past the end means last.
    assert_eq!(reorder(&c, 99).unwrap()[3][0], json!(c));
    reorder(&c, 0).unwrap();
    assert_eq!(reorder(&a, 0).unwrap_err(), "E_INVALID_STATE");
    assert_eq!(reorder("j_0000000000000000", 0).unwrap_err(), "E_NOT_FOUND");
    assert_eq!(app.job("exp_pause", &b).unwrap_err(), "E_INVALID_STATE");
    assert_eq!(app.job("exp_resume", &b).unwrap_err(), "E_INVALID_STATE");
    assert_eq!(
        app.job("exp_queue_discard", &a).unwrap_err(),
        "E_INVALID_STATE"
    );

    // A queued job has no thread that could notice the cancel.
    app.job("exp_cancel", &single).unwrap();
    app.cancelled(&single);

    app.release();
    for job in [&a, &c, &b] {
        app.done(job);
    }
    assert_eq!(app.renderer.most_active.load(Ordering::SeqCst), 1);
    assert_eq!(app.rendered().len(), 10);
    assert_eq!(files(&tmp.path().join("single")), names([]));
    let states: Vec<_> = app.list().iter().map(|job| job[1].clone()).collect();
    assert_eq!(
        states.iter().filter(|s| *s == "done").count(),
        3,
        "{states:?}"
    );
    app.job("exp_queue_discard", &a).unwrap();
    assert_eq!(app.list().len(), 3);
    assert_eq!(app.job("exp_queue_discard", &a).unwrap_err(), "E_NOT_FOUND");
    assert_eq!(saved(tmp.path())["jobs"], json!([]));
}

// TC-UNIT-BAT-005 (REQ-U08-25): the failed images run again as a new job, under their old numbers.
#[test]
fn retry_exports_only_the_failed_images() {
    let tmp = tempfile::tempdir().unwrap();
    let app = TestApp::new(tmp.path(), Renderer::default(), LOW_RAM);
    let ids = app.photos(4);
    *app.renderer.fail.lock().unwrap() = Some(ids[1].clone());
    // The params of the last image cannot be read.
    let broken = tmp.path().join("Khách hàng").join("Cô dâu 003.ARW");
    fs::write(sidecar_path(&broken), "{").unwrap();
    let job = app.export(&ids, "out");
    assert_eq!(app.done(&job)["ok"], 2);
    let queue = app.invoke("exp_queue_list", json!({})).unwrap();
    assert_eq!(
        queue["jobs"][0]["errors"],
        json!([[ids[1], "E_DECODE_CORRUPT"], [ids[3], "E_SIDECAR_CORRUPT"]])
    );
    assert_eq!(files(&tmp.path().join("out")), names([1, 3]));

    *app.renderer.fail.lock().unwrap() = None;
    write_sidecar(&broken, 30);
    let again = app.job("exp_queue_retry_failed", &job).unwrap();
    let again = again["jobId"].as_str().unwrap();
    assert_ne!(again, job);
    assert_eq!(app.done(again)["ok"], 2);
    assert_eq!(files(&tmp.path().join("out")), names(1..=4));
    let log = app.rendered();
    assert_eq!(log[2..], [(ids[1].clone(), 10), (ids[3].clone(), 30)]);
    until(|| app.list().iter().all(|job| job[1] == "done"));
    assert_eq!(
        app.job("exp_queue_retry_failed", again).unwrap_err(),
        "E_INVALID_STATE"
    );
}

// TC-INT-BAT-011 (AC-U08-16)
#[test]
fn pause_resume_and_cancel_leave_only_whole_files() {
    for ram in [LOW_RAM, HIGH_RAM] {
        let tmp = tempfile::tempdir().unwrap();
        let app = TestApp::new(tmp.path(), holding(57), ram);
        let ids = app.photos(200);
        let out = tmp.path().join("out");
        let job = app.export(&ids, "out");
        app.until_render(57);

        let asked = Instant::now();
        app.job("exp_pause", &job).unwrap();
        match app.next() {
            JobEvent::Paused(p) => {
                assert_eq!((p.job_id.0, p.reason), (job.clone(), JobPauseReason::User));
            }
            other => panic!("expected a pause, got {other:?}"),
        }
        assert!(asked.elapsed() <= Duration::from_secs(2));
        let written = files(&out).len();
        assert!((55..=56).contains(&written), "{written}");
        assert_eq!(files(&out), names(1..=written));
        assert_eq!(app.list(), [json!([job, "paused", null, written, 200])]);
        assert_eq!(app.job("exp_pause", &job).unwrap_err(), "E_INVALID_STATE");

        // A paused export keeps its place: the next one does not start.
        let second = app.export(&ids, "second");
        assert_eq!(app.list()[1], json!([second, "queued", 0, 0, 200]));

        app.release();
        app.job("exp_resume", &job).unwrap();
        assert_eq!(app.done(&job)["ok"], 200);
        assert_eq!(files(&out), names(1..=200));
        assert_eq!(app.job("exp_resume", &job).unwrap_err(), "E_INVALID_STATE");
        assert_eq!(app.done(&second)["ok"], 200);

        let before = app.renderer.renders.load(Ordering::SeqCst);
        app.renderer.hold.store(before + 120, Ordering::SeqCst);
        let third = app.export(&ids, "third");
        app.until_render(before + 120);
        let asked = Instant::now();
        app.job("exp_cancel", &third).unwrap();
        app.cancelled(&third);
        assert!(asked.elapsed() <= Duration::from_secs(2));
        let written = files(&tmp.path().join("third")).len();
        assert!((118..=119).contains(&written), "{written}");
        assert_eq!(files(&tmp.path().join("third")), names(1..=written));
        assert!(
            app.list()
                .contains(&json!([third, "cancelled", null, written, 200]))
        );
    }
}

/// The process that TC-INT-BAT-012 kills; does nothing in a normal run.
#[test]
fn queue_crash_child() {
    let Some(root) = std::env::var_os(CRASH_ROOT).map(PathBuf::from) else {
        return;
    };
    let renderer = Renderer {
        crash: 5,
        ..Renderer::default()
    };
    let app = TestApp::new(&root, renderer, LOW_RAM);
    let ids = app.photos(12);
    app.export(&ids, "out");
    std::thread::sleep(WAIT);
}

// TC-INT-BAT-012 (AC-U08-17)
#[test]
fn killed_export_resumes_with_the_queued_params_and_numbers() {
    let tmp = tempfile::tempdir().unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "queue_crash_child"])
        .env(CRASH_ROOT, tmp.path())
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(42), "{child:?}");
    let out = tmp.path().join("out");
    assert!(files(&out).is_superset(&names(1..=4)));

    let mut queue = saved(tmp.path());
    let schema: Value = serde_json::from_str(include_str!(
        "../../../specs/features/SPEC-U08-batch-sync-group-queue/contracts/queue.schema.json"
    ))
    .unwrap();
    let schema = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<_> = schema.iter_errors(&queue).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let text = queue.to_string();
    assert!(!text.contains("Cô dâu") && !text.contains("Khách"));
    let job = &mut queue["jobs"][0];
    assert_eq!(job["state"], "running");
    // Twelve images with the same params share one snapshot.
    assert_eq!(job["params_snapshots"].as_object().unwrap().len(), 1);
    let id = job["job_id"].as_str().unwrap().to_owned();

    // One image is no longer in the library, and the user goes on editing the others.
    job["items"][11]["image_id"] = json!(format!("i{}", "0".repeat(32)));
    fs::write(queue_file(tmp.path()), queue.to_string()).unwrap();
    for n in 0..12 {
        let path = tmp
            .path()
            .join("Khách hàng")
            .join(format!("Cô dâu {n:03}.ARW"));
        write_sidecar(&path, 99);
    }
    let finished = fs::read(out.join("1.png")).unwrap();
    fs::write(out.join("1.png"), b"kept").unwrap();

    let app = TestApp::new(tmp.path(), Renderer::default(), LOW_RAM);
    assert_eq!(app.list(), [json!([id, "paused", null, 4, 12])]);
    // It neither runs by itself nor stops a new export.
    let ids: Vec<String> = queue["jobs"][0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["image_id"].as_str().unwrap().to_owned())
        .collect();
    let new = app.export(&ids[..2], "new");
    assert_eq!(app.done(&new)["ok"], 2);
    assert_eq!(app.rendered().len(), 2);
    assert_eq!(app.list()[0], json!([id, "paused", null, 4, 12]));

    app.job("exp_resume", &id).unwrap();
    let summary = app.done(&id);
    assert_eq!(summary["ok"], 11);
    assert_eq!(
        summary["failed"],
        json!([{"imageId": ids[11], "code": "E_NOT_FOUND"}])
    );
    let expected: Vec<_> = ids[4..11].iter().map(|id| (id.clone(), 10)).collect();
    assert_eq!(app.rendered()[2..], expected);
    assert_eq!(files(&out), names(1..=11));
    assert_eq!(fs::read(out.join("1.png")).unwrap(), b"kept");
    assert_eq!(fs::read(out.join("11.png")).unwrap(), finished);
    assert_eq!(saved(tmp.path())["jobs"], json!([]));
}

// TC-INT-BAT-012 (REQ-U08-23): the user can drop what is left without running it.
#[test]
fn restored_job_can_be_discarded_or_cancelled() {
    for cmd in ["exp_queue_discard", "exp_cancel"] {
        let tmp = tempfile::tempdir().unwrap();
        let app = TestApp::new(tmp.path(), holding(1), LOW_RAM);
        let id = app.export(&app.photos(3), "out");
        app.until_render(1);
        let left = fs::read(queue_file(tmp.path())).unwrap();
        app.job("exp_cancel", &id).unwrap();
        app.cancelled(&id);
        drop(app);
        fs::write(queue_file(tmp.path()), left).unwrap();

        let app = TestApp::new(tmp.path(), Renderer::default(), LOW_RAM);
        assert_eq!(app.list(), [json!([id, "paused", null, 0, 3])]);
        app.job(cmd, &id).unwrap();
        app.cancelled(&id);
        assert_eq!(saved(tmp.path())["jobs"], json!([]));
        assert!(app.rendered().is_empty());
    }
}

// TC-INT-BAT-012 (plan §5): a broken file is moved aside; one from a newer version is not touched.
#[test]
fn unusable_queue_files_do_not_stop_the_app() {
    let valid = r#"{"schema_version":1,"jobs":[]}"#;
    let bad_job = r#"{"schema_version":1,"jobs":[{"job_id":"j_1"}]}"#;
    let newer = r#"{"schema_version":2,"jobs":[{"new":true}]}"#;
    for (content, corrupt) in [
        ("{\"schema", true),
        (bad_job, true),
        (newer, false),
        (valid, false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("queue")).unwrap();
        fs::write(queue_file(tmp.path()), content).unwrap();
        let app = TestApp::new(tmp.path(), Renderer::default(), LOW_RAM);
        assert!(app.list().is_empty());
        let job = app.export(&app.photos(2), "out");
        assert_eq!(app.done(&job)["ok"], 2);

        let moved: Vec<_> = files(&tmp.path().join("queue"))
            .into_iter()
            .filter(|name| name.starts_with("queue.json.corrupt-"))
            .collect();
        assert_eq!(moved.len(), usize::from(corrupt), "{content}");
        for name in moved {
            let kept = fs::read_to_string(tmp.path().join("queue").join(name)).unwrap();
            assert_eq!(kept, content);
        }
        if content == newer {
            assert_eq!(fs::read_to_string(queue_file(tmp.path())).unwrap(), newer);
        }
    }
}

/// Cost of saving the queue after every image: 800 images, each with its own params.
#[test]
#[ignore = "measurement, run it with --ignored --nocapture"]
fn save_cost_of_800_images() {
    let tmp = tempfile::tempdir().unwrap();
    let app = TestApp::new(tmp.path(), holding(800), LOW_RAM);
    let ids = app.photos(800);
    for n in 0..800 {
        let path = tmp
            .path()
            .join("Khách hàng")
            .join(format!("Cô dâu {n:03}.ARW"));
        let doc = fs::read_to_string(sidecar_path(&path)).unwrap();
        let ev = f64::from(n) / 200.0;
        let params = format!(r#""params":{{"exposure":{{"ev":{ev}}},"#);
        let doc = doc.replace(r#""params":{"#, &params);
        fs::write(sidecar_path(&path), doc).unwrap();
    }
    let start = Instant::now();
    let job = app.export(&ids, "out");
    println!("exp_start: {:?}", start.elapsed());
    app.until_render(800);
    println!("799 images: {:?}", start.elapsed());
    println!(
        "size: {}",
        fs::metadata(queue_file(tmp.path())).unwrap().len()
    );
    println!(
        "snapshots: {}",
        saved(tmp.path())["jobs"][0]["params_snapshots"]
            .as_object()
            .unwrap()
            .len()
    );
    app.release();
    assert_eq!(app.done(&job)["ok"], 800);
}
