//! `lib_*` core logic (T-U02-04): scan job, events, listing and path privacy.

#![allow(clippy::expect_used)]

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_app::ipc::events::MAX_EVENT_PAYLOAD;
use literaw_app::ipc::guard::MAX_COMMAND_PAYLOAD;
use literaw_app::ipc::jobs::{JobEvent, JobEventSink, JobKind, JobRegistry};
use literaw_app::library::{
    LibChangeReason, LibChanged, LibFilter, LibScanProgress, LibSort, Library, LibrarySink, SortBy,
};

#[derive(Default)]
struct Recorder {
    /// Every event payload as JSON, in order.
    events: Mutex<Vec<String>>,
    changed: Mutex<Vec<LibChanged>>,
    jobs: Mutex<Vec<JobEvent>>,
}

impl Recorder {
    fn push(&self, json: String) {
        assert!(json.len() <= MAX_EVENT_PAYLOAD, "{} bytes", json.len());
        lock(&self.events).push(json);
    }
}

impl LibrarySink for Recorder {
    fn scan_progress(&self, e: LibScanProgress) {
        self.push(serde_json::to_string(&e).expect("json"));
    }
    fn changed(&self, e: LibChanged) {
        self.push(serde_json::to_string(&e).expect("json"));
        lock(&self.changed).push(e);
    }
}

impl JobEventSink for Recorder {
    fn emit(&self, event: JobEvent) {
        self.push(format!("{event:?}"));
        lock(&self.jobs).push(event);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        lock(&self.0).extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Log {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

fn setup(tmp: &Path) -> (Library, Arc<Recorder>, JobRegistry) {
    let sink = Arc::new(Recorder::default());
    let library = Library::open(tmp.join("db/index.db"), sink.clone()).expect("open index");
    let jobs = JobRegistry::with_sink(sink.clone());
    (library, sink, jobs)
}

fn scan(library: &Library, jobs: &JobRegistry, folder_id: &str, recursive: bool) {
    let job = jobs.start(JobKind::Scan);
    library.run_scan(job, folder_id, recursive);
}

fn by_name() -> LibSort {
    LibSort {
        by: SortBy::Name,
        desc: false,
    }
}

// TC-INT-LIB-009: no path, folder name or file name in logs, events or errors.
#[test]
fn tc_int_lib_009_no_path_leaves_the_index() {
    let log = Log::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(log.clone())
        .finish();
    // The index writer thread logs too, so a thread-local default is not enough.
    tracing::subscriber::set_global_default(subscriber).expect("first subscriber");
    tracing::info!("capture works");

    let tmp = tempfile::tempdir().expect("tmp");
    let folder = tmp.path().join("Hạnh/Ảnh/Khách VIP");
    fs::create_dir_all(folder.join("Tiệc cưới")).expect("dirs");
    fs::write(folder.join("Cô dâu.ARW"), b"broken").expect("file");
    fs::write(folder.join("Tiệc cưới/Chú rể.jpg"), b"broken").expect("file");

    let (library, sink, jobs) = setup(tmp.path());
    let opened = library.open_path(&folder).expect("open");
    scan(&library, &jobs, &opened.folder_id, true);
    let page = library
        .list_images(&opened.folder_id, &LibFilter::default(), by_name(), 0, 500)
        .expect("list");
    assert_eq!(page.total, 1);
    fs::remove_file(folder.join("Cô dâu.ARW")).expect("rm");
    let counts = library.refresh(&opened.folder_id).expect("refresh");
    assert_eq!(counts.removed, 1);
    fs::remove_dir_all(&folder).expect("rm folder");
    let errors: Vec<IpcError> = vec![
        library.refresh(&opened.folder_id).expect_err("offline"),
        library.open_path(&folder).expect_err("missing"),
    ];
    scan(&library, &jobs, &opened.folder_id, false);

    let mut seen = lock(&sink.events).join("\n");
    seen.push_str(&serde_json::to_string(&errors).expect("json"));
    seen.push_str(&String::from_utf8_lossy(&lock(&log.0)));
    assert!(seen.contains("capture works") && seen.contains(&opened.folder_id));
    let root = tmp.path().to_string_lossy().into_owned();
    for secret in ["Hạnh", "Khách VIP", "Tiệc cưới", "Cô dâu", "Chú rể", &root] {
        assert!(!seen.contains(secret), "leaked {secret}: {seen}");
    }
}

#[test]
fn open_list_summary_and_folders() {
    let tmp = tempfile::tempdir().expect("tmp");
    let folder = tmp.path().join("shoot");
    fs::create_dir_all(folder.join("sub")).expect("dirs");
    for name in ["b.jpg", "a.ARW", "c.png", "notes.txt", "sub/d.tif"] {
        fs::write(folder.join(name), b"x").expect("file");
    }
    let (library, sink, jobs) = setup(tmp.path());

    let opened = library.open_path(&folder.join("b.jpg")).expect("open file");
    let image_id = opened.image_id.expect("image id");
    assert_eq!(
        library.open_path(&folder).expect("open dir").folder_id,
        opened.folder_id
    );
    let bad = library
        .open_path(&folder.join("notes.txt"))
        .expect_err("ext");
    assert_eq!(bad.code, ErrorCode::InvalidArg);

    scan(&library, &jobs, &opened.folder_id, true);
    assert!(
        lock(&sink.jobs)
            .iter()
            .any(|e| matches!(e, JobEvent::Done(_)))
    );
    assert_eq!(lock(&sink.changed)[0].reason, LibChangeReason::Added);

    let desc = LibSort {
        by: SortBy::Name,
        desc: true,
    };
    let page = library
        .list_images(&opened.folder_id, &LibFilter::default(), desc, 1, 1)
        .expect("page");
    assert_eq!(page.total, 3);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].image_id, image_id);

    let summaries = library
        .summaries(&["i0".to_owned(), image_id.clone()])
        .expect("summary");
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].filename, "b.jpg");

    let folders = library.list_folders().expect("folders");
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].image_count, 3);
    assert_eq!(folders[0].children[0].name, "sub");

    let filter = LibFilter {
        min_rating: Some(1),
        ..LibFilter::default()
    };
    let filtered = library
        .list_images(&opened.folder_id, &filter, by_name(), 0, 10)
        .expect("filtered list");
    assert_eq!(filtered.total, 0);
    assert!(filtered.items.is_empty());
    let err = library
        .list_images(&opened.folder_id, &LibFilter::default(), by_name(), 0, 501)
        .expect_err("limit");
    assert_eq!(err.code, ErrorCode::InvalidArg);
    let err = library.refresh("f0").expect_err("unknown folder");
    assert_eq!(err.code, ErrorCode::NotFound);
}

// Big folders: pages stay under the 64 KB command limit, `lib://changed` under 16 KB.
#[test]
fn large_folder_fits_payload_limits() {
    let tmp = tempfile::tempdir().expect("tmp");
    let folder = tmp.path().join("many");
    fs::create_dir(&folder).expect("dir");
    for i in 0..600 {
        fs::write(folder.join(format!("IMG_{i:04}.jpg")), b"x").expect("file");
    }
    let (library, sink, jobs) = setup(tmp.path());
    let opened = library.open_path(&folder).expect("open");
    scan(&library, &jobs, &opened.folder_id, false);

    let changed = lock(&sink.changed)[0].clone();
    assert_eq!(changed.reason, LibChangeReason::Bulk);
    let page = library
        .list_images(&opened.folder_id, &LibFilter::default(), by_name(), 0, 500)
        .expect("list");
    assert_eq!(page.total, 600);
    assert!(page.items.len() >= 100);
    assert!(serde_json::to_vec(&page).expect("json").len() <= MAX_COMMAND_PAYLOAD);
}

// TC-UNIT-LIB-005: Library cache info serializes the IPC fields with the default limit.
#[test]
fn cache_info_and_clear_thumb_cache() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (library, _sink, _jobs) = setup(tmp.path());

    let info = library.cache_info().expect("initial cache_info");
    assert_eq!(
        serde_json::to_value(info).expect("serialize cache info"),
        serde_json::json!({"bytes": 0.0, "limitBytes": 2_147_483_648.0, "thumbs": 0})
    );
    assert_eq!(library.clear_thumb_cache().expect("clear empty"), 0);
}
