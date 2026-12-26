//! TC-INT-LIB-004: rating/flag/label → index.db → sidecar `meta` (REQ-U02-12, AC-U02-09).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::library::meta_ops::{LibSidecarError, MetaPatch};
use literaw_app::library::{
    ColorLabel, Flag, ImageSummary, LibChangeReason, LibChanged, LibFilter, LibScanProgress,
    LibSort, Library, LibrarySink, SortBy,
};
use literaw_io::sidecar::{SidecarError, SidecarWriter, sidecar_path, write_atomic};
use serde_json::{Value, json};

#[derive(Default)]
struct Recorder {
    changed: Mutex<Vec<LibChanged>>,
    failed: Mutex<Vec<LibSidecarError>>,
}

impl LibrarySink for Recorder {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, e: LibChanged) {
        self.changed.lock().unwrap().push(e);
    }
    fn sidecar_error(&self, e: LibSidecarError) {
        self.failed.lock().unwrap().push(e);
    }
}

struct Fixture {
    library: Library,
    sink: Arc<Recorder>,
    writer: Arc<SidecarWriter>,
    /// Set to make every sidecar write fail like a read-only folder.
    readonly: Arc<AtomicBool>,
    folder: String,
    images: Vec<PathBuf>,
    ids: Vec<String>,
    _tmp: tempfile::TempDir,
}

impl Fixture {
    fn new(count: usize) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Ảnh cưới");
        std::fs::create_dir(&dir).unwrap();
        let images: Vec<PathBuf> = (0..count)
            .map(|n| {
                let path = dir.join(format!("IMG_{n:03}.jpg"));
                std::fs::write(&path, format!("pixels {n}")).unwrap();
                path
            })
            .collect();
        let sink = Arc::new(Recorder::default());
        let library = Library::open(tmp.path().join("index.db"), sink.clone()).unwrap();
        let folder = library.remember(&dir).unwrap().folder_id;
        library.refresh(&folder).unwrap();
        let readonly = Arc::new(AtomicBool::new(false));
        let flag = readonly.clone();
        let start = Instant::now();
        let writer = Arc::new(SidecarWriter::with_write_fn(
            Arc::new(move || start.elapsed()),
            Arc::new(move |path: &Path, bytes: &[u8], bak| {
                if flag.load(SeqCst) {
                    return Err(SidecarError::Write(ErrorKind::PermissionDenied));
                }
                write_atomic(path, bytes, bak)
            }),
        ));
        let mut fixture = Self {
            library,
            sink,
            writer,
            readonly,
            folder,
            images,
            ids: Vec::new(),
            _tmp: tmp,
        };
        fixture.ids = fixture.rows().into_iter().map(|i| i.image_id).collect();
        fixture
    }

    fn rows(&self) -> Vec<ImageSummary> {
        let sort = LibSort {
            by: SortBy::Name,
            desc: false,
        };
        self.library
            .list_images(&self.folder, &LibFilter::default(), sort, 0, 500)
            .unwrap()
            .items
    }

    fn set(&self, patch: MetaPatch) -> u32 {
        self.library
            .set_meta(&self.writer, &self.ids, patch)
            .unwrap()
            .updated
    }

    fn meta(&self, n: usize) -> Value {
        let bytes = std::fs::read(sidecar_path(&self.images[n])).unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["meta"].clone()
    }
}

// TC-INT-LIB-004
#[test]
fn thirty_images_get_sidecar_meta_without_history() {
    let f = Fixture::new(30);
    let started = Instant::now();
    assert_eq!(f.set(MetaPatch::Rating(4)), 30);
    assert_eq!(f.set(MetaPatch::Flag(Some(Flag::Pick))), 30);
    assert_eq!(f.set(MetaPatch::Label(Some(ColorLabel::Yellow))), 30);
    f.library.sync_sidecars();
    assert!(started.elapsed() < Duration::from_secs(10));

    for (n, row) in f.rows().iter().enumerate() {
        assert_eq!(
            (row.rating, row.flag, row.label, row.has_sidecar),
            (4, Some(Flag::Pick), Some(ColorLabel::Yellow), true)
        );
        assert_eq!(
            f.meta(n),
            json!({"rating": 4, "flag": "pick", "color_label": "yellow"})
        );
        let doc: Value =
            serde_json::from_slice(&std::fs::read(sidecar_path(&f.images[n])).unwrap()).unwrap();
        assert_eq!(doc["history"]["entries"].as_array().map_or(0, Vec::len), 0);
    }
    let changed = f.sink.changed.lock().unwrap();
    assert!(changed.iter().any(|c| c.reason == LibChangeReason::Meta));
    assert!(f.sink.failed.lock().unwrap().is_empty());
}

// TC-INT-LIB-004: read-only folder keeps the value, reports once, and writes later.
#[test]
fn readonly_folder_reports_and_syncs_when_writable_again() {
    let f = Fixture::new(3);
    f.readonly.store(true, SeqCst);
    assert_eq!(f.set(MetaPatch::Rating(5)), 3);
    f.library.sync_sidecars();
    assert_eq!(f.set(MetaPatch::Flag(Some(Flag::Reject))), 3);
    f.library.sync_sidecars();

    assert!(f.rows().iter().all(|r| r.rating == 5));
    assert!(!sidecar_path(&f.images[0]).exists());
    let failed = f.sink.failed.lock().unwrap().clone();
    assert!(!failed.is_empty());
    assert_eq!(failed[0].message_key, "common.error.sidecar_write");

    f.readonly.store(false, SeqCst);
    f.library.refresh(&f.folder).unwrap();
    f.library.sync_sidecars();
    for n in 0..3 {
        assert_eq!(f.meta(n), json!({"rating": 5, "flag": "reject"}));
    }
}

// A drive that went away must not get a fresh sidecar that would replace the real one.
#[test]
fn missing_image_is_not_given_a_sidecar() {
    let f = Fixture::new(1);
    std::fs::remove_file(&f.images[0]).unwrap();
    assert_eq!(f.set(MetaPatch::Rating(2)), 1);
    f.library.sync_sidecars();
    assert!(!sidecar_path(&f.images[0]).exists());
}

// REQ-U02-13: a metadata change is one undo step, on disk too.
#[test]
fn undo_and_redo_restore_index_and_sidecar() {
    let f = Fixture::new(2);
    f.set(MetaPatch::Rating(3));
    f.set(MetaPatch::Rating(1));
    assert_eq!(f.library.undo().unwrap().op.as_deref(), Some("rating"));
    f.library.sync_sidecars();
    assert!(f.rows().iter().all(|r| r.rating == 3));
    assert_eq!(f.meta(1)["rating"], json!(3));
    f.library.redo().unwrap();
    f.library.sync_sidecars();
    assert_eq!(f.meta(1)["rating"], json!(1));
}

#[test]
fn rejects_rating_above_five_and_skips_unknown_ids() {
    let f = Fixture::new(1);
    assert!(
        f.library
            .set_meta(&f.writer, &f.ids, MetaPatch::Rating(6))
            .is_err()
    );
    let unknown = vec!["inope".to_owned()];
    let done = f
        .library
        .set_meta(&f.writer, &unknown, MetaPatch::Rating(1))
        .unwrap();
    assert_eq!(done.updated, 0);
    assert_eq!(f.library.undo().unwrap().op, None);
}
