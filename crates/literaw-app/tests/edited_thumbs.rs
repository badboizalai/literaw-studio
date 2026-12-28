//! Edited thumbnails (SPEC-U02 T-U02-16, REQ-U02-25, AC-U02-20).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use literaw_app::library::edited_thumbs::{EditedRenderer, EditedThumbs};
use literaw_app::library::queue::{ThumbPriority, ThumbRequest};
use literaw_app::library::thumb_source::{
    EncodedThumb, GeneratedThumbs, ThumbOrigin, ThumbSource, ThumbSourceError,
};
use literaw_app::library::thumbs::{CachedThumb, ThumbServiceConfig, ThumbnailService};
use literaw_app::library::{
    ImageKind, LibChangeReason, LibChanged, LibScanProgress, LibThumbReady, LibrarySink, ThumbSize,
};
use literaw_app::session::thumbnail::PriorityGate;
use literaw_io::library::LibraryIndex;
use literaw_io::sidecar::{SidecarDoc, sidecar_path};
use rusqlite::params;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Recorder {
    ready: Mutex<Vec<LibThumbReady>>,
    changed: Mutex<Vec<LibChanged>>,
}

impl LibrarySink for Recorder {
    fn scan_progress(&self, _event: LibScanProgress) {}
    fn changed(&self, event: LibChanged) {
        self.changed.lock().unwrap().push(event);
    }
    fn thumb_ready(&self, event: LibThumbReady) {
        self.ready.lock().unwrap().push(event);
    }
}

fn pair(byte: u8, origin: ThumbOrigin) -> GeneratedThumbs {
    let thumb = EncodedThumb {
        jpeg: vec![0xFF, 0xD8, byte, 0xFF, 0xD9],
        width: 1,
        height: 1,
    };
    GeneratedThumbs {
        small: thumb.clone(),
        large: thumb,
        source_width: 1,
        source_height: 1,
        orientation: 1,
        origin,
    }
}

/// Stands for the P11 render: the JPEG byte carries `exposure.ev`.
#[derive(Default)]
struct Renderer {
    calls: AtomicUsize,
    fail: AtomicBool,
}

impl EditedRenderer for Renderer {
    fn render(
        &self,
        _path: &Path,
        _kind: ImageKind,
        doc: &SidecarDoc,
        _cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
            return Err(ThumbSourceError::Codec("boom".into()));
        }
        let ev = serde_json::to_value(&doc.params).unwrap()["exposure"]["ev"]
            .as_f64()
            .unwrap();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = 100 + ev as u8;
        Ok(pair(byte, ThumbOrigin::Edited))
    }
}

struct Embedded;

impl ThumbSource for Embedded {
    fn generate(
        &self,
        _path: &Path,
        _kind: ImageKind,
        _cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        Ok(pair(1, ThumbOrigin::Embedded))
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    index: Arc<LibraryIndex>,
    renderer: Arc<Renderer>,
    sink: Arc<Recorder>,
    gate: Arc<PriorityGate>,
    edited: EditedThumbs,
    service: ThumbnailService,
}

fn fixture(names: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let index = Arc::new(LibraryIndex::open(dir.path().join("index.db")).unwrap());
    let folder = dir.path().to_string_lossy().into_owned();
    let owned: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    index
        .write(move |c| {
            c.execute(
                "INSERT INTO folders (id, path) VALUES ('f', ?1)",
                params![folder],
            )?;
            for name in &owned {
                c.execute(
                    "INSERT INTO images (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                     VALUES (?1, 'f', ?1, ?1, 'raf', 'raw', 100, 1000)",
                    params![name],
                )?;
            }
            Ok(())
        })
        .unwrap();
    let renderer = Arc::new(Renderer::default());
    let sink = Arc::new(Recorder::default());
    let gate = Arc::new(PriorityGate::default());
    let edited = EditedThumbs::new(
        Arc::clone(&index),
        renderer.clone(),
        sink.clone(),
        Arc::clone(&gate),
    )
    .unwrap();
    let service = ThumbnailService::new(
        Arc::clone(&index),
        Arc::new(Embedded),
        sink.clone(),
        ThumbServiceConfig {
            workers: 1,
            screen_tiles: 40,
        },
    );
    Fixture {
        dir,
        index,
        renderer,
        sink,
        gate,
        edited,
        service,
    }
}

impl Fixture {
    fn write_sidecar(&self, name: &str, params: &Value) {
        let doc = json!({
            "schema_version": 3,
            "app": {"name": "LiteRAW Studio", "version": "0.1.0"},
            "source": {"filename": name, "size": 100, "fast_hash": "blake3:abcd", "kind": "raw"},
            "params": params,
        });
        std::fs::write(
            sidecar_path(&self.dir.path().join(name)),
            serde_json::to_vec(&doc).unwrap(),
        )
        .unwrap();
    }

    fn refresh(&self, name: &str) {
        self.edited.refresh(name);
        assert!(self.edited.wait_idle(WAIT));
    }

    fn embedded(&self, name: &str) {
        self.service.enqueue(ThumbRequest {
            image_id: name.to_owned(),
            folder_id: "f".into(),
            size: ThumbSize::S256,
            priority: ThumbPriority::Visible,
            index: None,
        });
        assert!(self.service.wait_idle(WAIT));
    }

    fn cached(&self, name: &str, size: ThumbSize) -> Option<CachedThumb> {
        self.service.get_cached(name, size).unwrap()
    }

    fn edited_flag(&self, name: &str) -> bool {
        let id = name.to_owned();
        self.index
            .read(move |c| {
                c.query_row("SELECT edited FROM images WHERE id = ?1", [id], |r| {
                    r.get::<_, bool>(0)
                })
            })
            .unwrap()
    }

    fn calls(&self) -> usize {
        self.renderer.calls.load(Ordering::SeqCst)
    }
}

// TC-INT-LIB-008: a sidecar with `exposure.ev: +1` replaces the embedded thumbnail, with a new
// etag, `lib://thumb-ready` and the edited badge.
#[test]
fn tc_int_lib_008_edited_sidecar_replaces_embedded_thumbnail() {
    let f = fixture(&["a.raf"]);
    f.embedded("a.raf");
    let embedded = f.cached("a.raf", ThumbSize::S256).unwrap();

    f.write_sidecar("a.raf", &json!({"exposure": {"ev": 1.0}}));
    f.refresh("a.raf");

    for size in [ThumbSize::S256, ThumbSize::S1024] {
        let thumb = f.cached("a.raf", size).unwrap();
        assert_eq!(thumb.origin, ThumbOrigin::Edited);
        assert_eq!(thumb.jpeg[2], 101);
        assert_ne!(thumb.etag, embedded.etag);
        let ready = f.sink.ready.lock().unwrap();
        assert!(ready.iter().any(|e| e.size == size && e.etag == thumb.etag));
    }
    assert!(f.edited_flag("a.raf"));
    let changed = f.sink.changed.lock().unwrap().clone();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].reason, LibChangeReason::Edited);
    assert_eq!(changed[0].image_ids, ["a.raf"]);

    // Same sidecar: nothing to render, and an embedded job does not overwrite the edit.
    f.refresh("a.raf");
    f.embedded("a.raf");
    assert_eq!(f.calls(), 1);
    assert_eq!(
        f.cached("a.raf", ThumbSize::S256).unwrap().origin,
        ThumbOrigin::Edited
    );

    // A new `sidecar_hash` renders again.
    let first = f.cached("a.raf", ThumbSize::S256).unwrap().etag;
    f.write_sidecar("a.raf", &json!({"exposure": {"ev": 2.0}}));
    f.refresh("a.raf");
    assert_eq!(f.calls(), 2);
    let second = f.cached("a.raf", ThumbSize::S256).unwrap();
    assert_eq!(second.jpeg[2], 102);
    assert_ne!(second.etag, first);
}

// TC-INT-LIB-008: no render starts while a Develop session is interacting.
#[test]
fn tc_int_lib_008_waits_while_develop_is_interacting() {
    let f = fixture(&["a.raf"]);
    f.write_sidecar("a.raf", &json!({"exposure": {"ev": 1.0}}));

    let drag = f.gate.interacting();
    f.edited.refresh("a.raf");
    thread::sleep(Duration::from_millis(200));
    assert_eq!(f.calls(), 0);
    drop(drag);

    assert!(f.edited.wait_idle(WAIT));
    assert_eq!(f.calls(), 1);
}

#[test]
fn tc_int_lib_008_default_or_missing_sidecar_is_not_rendered() {
    let f = fixture(&["none.raf", "meta.raf", "back.raf"]);
    f.write_sidecar("meta.raf", &json!({}));
    f.refresh("none.raf");
    f.refresh("meta.raf");
    assert_eq!(f.calls(), 0);
    assert!(!f.edited_flag("meta.raf"));
    assert!(f.sink.changed.lock().unwrap().is_empty());

    // Reverting to defaults drops the badge and the edited thumbnail.
    f.write_sidecar("back.raf", &json!({"exposure": {"ev": 1.0}}));
    f.refresh("back.raf");
    f.write_sidecar("back.raf", &json!({}));
    f.refresh("back.raf");
    assert!(!f.edited_flag("back.raf"));
    assert!(f.cached("back.raf", ThumbSize::S256).is_none());
    f.embedded("back.raf");
    assert_eq!(
        f.cached("back.raf", ThumbSize::S256).unwrap().origin,
        ThumbOrigin::Embedded
    );
}

#[test]
fn tc_int_lib_008_folder_scan_and_render_failure() {
    let f = fixture(&["a.raf", "b.raf"]);
    f.write_sidecar("a.raf", &json!({"exposure": {"ev": 1.0}}));
    f.index
        .write(|c| c.execute("UPDATE images SET has_sidecar = 1 WHERE id = 'a.raf'", []))
        .unwrap();
    f.embedded("a.raf");

    // A failed render keeps the embedded picture and does not mark the image as broken.
    f.renderer.fail.store(true, Ordering::SeqCst);
    f.edited.refresh_folder("f");
    assert!(f.edited.wait_idle(WAIT));
    assert_eq!(f.calls(), 1);
    assert_eq!(f.service.image_state("a.raf").unwrap().error_code, None);
    assert!(f.edited_flag("a.raf"));
    assert_eq!(
        f.cached("a.raf", ThumbSize::S256).unwrap().origin,
        ThumbOrigin::Embedded
    );
}
