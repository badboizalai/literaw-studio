//! `literaw://thumb` / `literaw://preview` (SPEC-U02 T-U02-07, contracts/thumb-protocol.md).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use literaw_app::library::queue::{ThumbPriority, ThumbRequest};
use literaw_app::library::thumb_source::{
    DecoderProcessConfig, EncodedThumb, GeneratedThumbs, ProcessThumbSource, ThumbOrigin,
    ThumbSource, ThumbSourceError, run_decoder_worker_stdio,
};
use literaw_app::library::thumbs::{ThumbServiceConfig, ThumbnailService};
use literaw_app::library::{
    ImageKind, LibChanged, LibScanProgress, LibThumbReady, LibrarySink, ThumbSize,
};
use literaw_app::protocol::thumb::respond;
use literaw_io::library::LibraryIndex;
use rusqlite::params;
use tauri::http::{Response, StatusCode, Uri};
use tokio_util::sync::CancellationToken;

const CHILD_ENV: &str = "LITERAW_PROTOCOL_TEST_CHILD";

#[derive(Default)]
struct Recorder {
    ready: Mutex<Vec<String>>,
}

impl LibrarySink for Recorder {
    fn scan_progress(&self, _event: LibScanProgress) {}
    fn changed(&self, _event: LibChanged) {}
    fn thumb_ready(&self, event: LibThumbReady) {
        if event.size == ThumbSize::S256 {
            let mut ready = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
            ready.push(event.image_id);
        }
    }
}

/// Fake decoder that blocks until the gate opens, so queue order is deterministic.
#[derive(Default)]
struct Gated {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Gated {
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }
}

impl ThumbSource for Gated {
    fn generate(
        &self,
        _path: &Path,
        _kind: ImageKind,
        _cancel: &CancellationToken,
    ) -> Result<GeneratedThumbs, ThumbSourceError> {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
        let thumb = EncodedThumb {
            jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
            width: 1,
            height: 1,
        };
        Ok(GeneratedThumbs {
            small: thumb.clone(),
            large: thumb,
            source_width: 1,
            source_height: 1,
            orientation: 1,
            origin: ThumbOrigin::Embedded,
        })
    }
}

fn seed(dir: &Path, names: &[String], kind: &str) -> Arc<LibraryIndex> {
    let index = Arc::new(LibraryIndex::open(dir.join("index.db")).unwrap());
    let folder = dir.to_string_lossy().into_owned();
    let (names, kind) = (names.to_vec(), kind.to_owned());
    index
        .write(move |c| {
            c.execute(
                "INSERT INTO folders (id, path) VALUES ('f', ?1)",
                params![folder],
            )?;
            for name in &names {
                c.execute(
                    "INSERT INTO images (id, folder_id, filename, filename_nfc, ext, kind, src_size, src_mtime)
                     VALUES (?1, 'f', ?1, ?1, 'jpg', ?2, 100, 1000)",
                    params![name, kind],
                )?;
            }
            Ok(())
        })
        .unwrap();
    index
}

fn get(service: &ThumbnailService, url: &str) -> Response<Vec<u8>> {
    respond(service, &url.parse::<Uri>().unwrap())
}

fn header<'a>(response: &'a Response<Vec<u8>>, name: &str) -> Option<&'a str> {
    response.headers().get(name).map(|v| v.to_str().unwrap())
}

fn one_worker() -> ThumbServiceConfig {
    ThumbServiceConfig {
        workers: 1,
        screen_tiles: 40,
    }
}

// TC-INT-LIB-001: 500 concurrent URL requests are answered at once with placeholders and are then
// generated ahead of the background backlog.
#[test]
fn tc_int_lib_001_500_concurrent_urls_served_by_priority() {
    let tmp = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..1000).map(|i| format!("i{i:04}")).collect();
    let index = seed(tmp.path(), &names, "jpeg");
    let source = Arc::new(Gated::default());
    let sink = Arc::new(Recorder::default());
    let service = ThumbnailService::new(index, source.clone(), sink.clone(), one_worker());
    for (i, name) in names.iter().enumerate() {
        service.enqueue(ThumbRequest {
            image_id: name.clone(),
            folder_id: "f".into(),
            size: ThumbSize::S256,
            priority: ThumbPriority::Background,
            index: Some(i),
        });
    }

    let service = &service;
    thread::scope(|scope| {
        for name in &names[500..] {
            scope.spawn(move || {
                let r = get(service, &format!("literaw://thumb/{name}/256"));
                assert_eq!(r.status(), StatusCode::OK);
                assert_eq!(header(&r, "content-type"), Some("image/svg+xml"));
                assert_eq!(header(&r, "cache-control"), Some("no-store"));
            });
        }
    });
    source.release();
    assert!(service.wait_idle(Duration::from_mins(1)));

    let ready = sink.ready.lock().unwrap().clone();
    assert_eq!(ready.len(), 1000);
    // One job was already in flight when the requests arrived.
    assert!(
        ready[1..501].iter().all(|id| id.as_str() >= "i0500"),
        "requested tiles must finish before the backlog"
    );
}

#[test]
fn thumb_cache_hit_unknown_id_and_known_error() {
    let tmp = tempfile::tempdir().unwrap();
    let names = vec!["ok".to_owned(), "bad".to_owned()];
    let index = seed(tmp.path(), &names, "raw");
    index
        .write(|c| {
            c.execute(
                "UPDATE images SET error_code = 'E_DECODE_CORRUPT' WHERE id = 'bad'",
                [],
            )
        })
        .unwrap();
    let source = Arc::new(Gated::default());
    source.release();
    let service = ThumbnailService::new(index, source, Arc::new(Recorder::default()), one_worker());

    let error = get(&service, "literaw://thumb/bad/256");
    assert_eq!(error.status(), StatusCode::OK);
    assert_eq!(header(&error, "x-literaw-error"), Some("E_DECODE_CORRUPT"));
    assert_eq!(header(&error, "content-type"), Some("image/svg+xml"));

    let miss = get(&service, "literaw://thumb/ok/256");
    assert!(miss.body().len() <= 1024, "placeholder must stay ≤ 1 KB");
    assert!(service.wait_idle(Duration::from_secs(10)));

    let hit = get(&service, "literaw://thumb/ok/256");
    assert_eq!(header(&hit, "content-type"), Some("image/jpeg"));
    assert_eq!(header(&hit, "cache-control"), Some("no-cache"));
    let etag = header(&hit, "etag").unwrap().trim_matches('"').to_owned();
    // The WebView2 form of the URL; immutable only for the current `v`.
    let versioned = get(
        &service,
        &format!("http://literaw.localhost/thumb/ok/256?v={etag}"),
    );
    assert_eq!(versioned.status(), StatusCode::OK);
    assert_eq!(
        header(&versioned, "cache-control"),
        Some("private, max-age=31536000, immutable")
    );

    for url in [
        "literaw://thumb/nope/256",
        "literaw://thumb/ok/512",
        "literaw://thumb/ok",
        "literaw://thumb/ok/256/x",
        "literaw://preview/nope/2560",
        "literaw://preview/ok/0",
        "literaw://preview/ok/4000",
        "literaw://other/ok/256",
    ] {
        let r = get(&service, url);
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{url}");
        assert!(r.body().is_empty(), "{url}");
    }
}

#[test]
fn child_decoder_entry() {
    if std::env::var_os(CHILD_ENV).is_some() {
        std::process::exit(run_decoder_worker_stdio());
    }
}

#[test]
fn preview_is_resized_by_the_decoder_process() {
    let tmp = tempfile::tempdir().unwrap();
    let pixels = vec![128u8; 3000 * 2000 * 3];
    let jpeg = turbojpeg::Compressor::new()
        .unwrap()
        .compress_to_vec(turbojpeg::Image {
            pixels: &pixels[..],
            width: 3000,
            pitch: 3000 * 3,
            height: 2000,
            format: turbojpeg::PixelFormat::RGB,
        })
        .unwrap();
    let names = vec!["big.jpg".to_owned(), "broken.jpg".to_owned()];
    fs::write(tmp.path().join(&names[0]), jpeg).unwrap();
    fs::write(tmp.path().join(&names[1]), b"not a jpeg").unwrap();
    let index = seed(tmp.path(), &names, "jpeg");

    // SAFETY: only `child_decoder_entry` reads this variable, and only in the spawned child.
    unsafe { std::env::set_var(CHILD_ENV, "1") };
    let source = Arc::new(ProcessThumbSource::new(DecoderProcessConfig {
        program: std::env::current_exe().unwrap(),
        args: ["child_decoder_entry", "--exact", "--nocapture", "-q"]
            .map(str::to_owned)
            .to_vec(),
        pool_size: 1,
    }));
    let service = ThumbnailService::new(index, source, Arc::new(Recorder::default()), one_worker());

    for (edge, expected) in [(1500, (1500, 1000)), (2560, (2560, 1707))] {
        let r = get(&service, &format!("literaw://preview/big.jpg/{edge}"));
        assert_eq!(header(&r, "content-type"), Some("image/jpeg"), "{edge}");
        let size = turbojpeg::read_header(r.body()).unwrap();
        assert_eq!((size.width, size.height), expected);
    }

    let broken = get(&service, "literaw://preview/broken.jpg/1500");
    assert_eq!(broken.status(), StatusCode::OK);
    assert_eq!(header(&broken, "x-literaw-error"), Some("E_DECODE_CORRUPT"));
}

#[test]
fn csp_allows_the_protocol_without_remote_sources() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    let img: Vec<&str> = csp
        .split(';')
        .find_map(|d| d.trim().strip_prefix("img-src "))
        .unwrap()
        .split_whitespace()
        .collect();
    assert!(img.contains(&"literaw:"));
    // WebView2 serves custom protocols from this one local host.
    assert!(img.contains(&"http://literaw.localhost"));
    for source in img {
        assert!(!matches!(source, "http:" | "https:" | "*"), "{source}");
        assert!(!source.starts_with("https://"), "{source}");
        assert!(
            !source.starts_with("http://") || source == "http://literaw.localhost",
            "{source}"
        );
    }
}
