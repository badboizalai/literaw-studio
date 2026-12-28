//! SPEC-L01 T-L01-10: hover preview and `literaw://preset-thumb` (AC-L01-11).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::ErrorCode;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::preset::commands::preset_apply;
use literaw_app::preset::preview::{preset_preview, preset_preview_end};
use literaw_app::preset::thumb::{PresetThumbs, ThumbPasses, respond};
use literaw_app::session::edit_session::{EditSession, RenderOutcome};
use literaw_app::session::frames::FrameVariant;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::{Decoded, FrameJob, ImageLoad, OpenRequest, open_image};
use literaw_app::session::thumbnail::Pass;
use literaw_core::graph::{Quality, Roi};
use literaw_core::optics::ExifLensQuery;
use literaw_core::params::{DevelopParams, SourceKind};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use literaw_io::sidecar::{SidecarWriter, SourceInfo, sidecar_path};
use literaw_preset::{LibraryDirs, PresetGroup, PresetLibrary};
use serde_json::{Value, json};
use tauri::http::{Response, StatusCode, Uri};
use tauri::{Manager, test::MockRuntime};
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(10);
const PRESETS: usize = 20;

struct Frame {
    generation: u32,
    variant: FrameVariant,
    level: u8,
    quality: Quality,
    rev: u32,
    shadows: i16,
    superseded: bool,
}

struct Fixture {
    app: tauri::App<MockRuntime>,
    writer: Arc<SidecarWriter>,
    dir: tempfile::TempDir,
    /// Thumbnails rendered, and frames the render thread has started.
    renders: Arc<AtomicUsize>,
    started: Arc<AtomicUsize>,
}

/// Preset `p{i}`: `tone.shadows = i + 1`.
fn write_preset(dir: &Path, id: &str, shadows: usize, patch: &Value) {
    let mut file = json!({
        "schema_version": 1, "id": id, "version": "1.0.0", "name": {"vi": id},
        "amount_default": 100, "groups": ["tone"], "params_schema_version": 2,
        "params": {"tone": {"shadows": shadows}},
    });
    file.as_object_mut()
        .unwrap()
        .extend(patch.as_object().unwrap().clone());
    let target = dir.join(format!("{id}.literaw-preset.json"));
    std::fs::write(target, file.to_string()).unwrap();
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..PRESETS {
            write_preset(dir.path(), &format!("p{i}"), i + 1, &json!({}));
        }
        let library = PresetLibrary::open(LibraryDirs {
            system_dir: dir.path().into(),
            user_dir: dir.path().join("user"),
            packs_dir: dir.path().join("packs"),
        });
        let app = tauri::test::mock_builder()
            .manage(SessionRegistry::default())
            .manage(Arc::new(library))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        Self {
            app,
            writer: Arc::new(SidecarWriter::start()),
            dir,
            renders: Arc::default(),
            started: Arc::default(),
        }
    }

    fn sessions(&self) -> tauri::State<'_, SessionRegistry> {
        self.app.state()
    }

    /// Opens a 6000×4000 image. The decode waits for `decoded`; each render waits for `go`.
    fn open(&self, id: &str, decoded: Receiver<()>, go: Option<Receiver<()>>) -> Receiver<Frame> {
        let (tx, frames): (Sender<Frame>, _) = channel();
        let started = Arc::clone(&self.started);
        open_image(
            &self.sessions(),
            &self.writer,
            OpenRequest {
                session_id: id.into(),
                image_id: format!("img-{id}"),
                image: &self.dir.path().join(format!("{id}.RAF")),
                source: SourceInfo {
                    filename: format!("{id}.RAF"),
                    size: 4,
                    fast_hash: "blake3:abcd".into(),
                    kind: SourceKind::Raw,
                    camera: None,
                    orientation: None,
                    extra: serde_json::Map::new(),
                },
                view: (
                    Roi {
                        x: 0,
                        y: 0,
                        w: 3000,
                        h: 2000,
                    },
                    1,
                ),
                stamp: "20261228T000000",
            },
            |_| {},
            |_| {},
            |_| {},
            ImageLoad {
                lens_db: LensDbHandle::start(Vec::new()),
                decode: move |_: &CancellationToken| {
                    let _ = decoded.recv_timeout(WAIT);
                    Ok(decoded_image())
                },
                render: move |_: &PreviewPyramid, job: &FrameJob<'_>| {
                    started.fetch_add(1, Ordering::Relaxed);
                    if let Some(go) = &go {
                        let _ = go.recv_timeout(WAIT);
                    }
                    let _ = tx.send(Frame {
                        generation: job.generation,
                        variant: job.variant,
                        level: job.req.level,
                        quality: job.req.quality,
                        rev: job.req.rev,
                        shadows: job.params.tone.shadows,
                        superseded: job.cancel.is_cancelled(),
                    });
                    Ok(RenderOutcome::default())
                },
                on_render_state: |_| {},
                on_failed: |_| {},
            },
        )
        .unwrap();
        frames
    }

    /// An open image past its two first frames.
    fn ready(&self, id: &str) -> (Arc<EditSession>, Receiver<Frame>) {
        let (_, decoded) = channel();
        let frames = self.open(id, decoded, None);
        for _ in 0..2 {
            frames.recv_timeout(WAIT).unwrap();
        }
        (self.sessions().get(id).unwrap(), frames)
    }

    async fn hover(&self, preset: &str, amount: i32) -> Result<u32, ErrorCode> {
        preset_preview(
            self.app.state(),
            self.app.state(),
            "s".into(),
            preset.into(),
            amount,
            None,
        )
        .await
        .map(|r| r.generation)
        .map_err(|e| e.code)
    }

    async fn leave(&self) {
        preset_preview_end(self.app.state(), "s".into())
            .await
            .unwrap();
    }

    fn thumbs(&self) -> PresetThumbs {
        let renders = Arc::clone(&self.renders);
        // Red = tone.shadows / 100, so a wrong or stale render shows.
        let passes: Arc<ThumbPasses> = Arc::new(move |_: &EditSession, p: &DevelopParams| {
            renders.fetch_add(1, Ordering::Relaxed);
            let red = f32::from(p.tone.shadows) / 100.0;
            let pass: Pass = Box::new(move |img| img.data.fill([red, 0.0, 0.0, 1.0]));
            Some(vec![pass])
        });
        PresetThumbs::new(self.dir.path().join("cache"), Some(passes))
    }

    fn get(&self, thumbs: &PresetThumbs, url: &str) -> Response<Vec<u8>> {
        let library = self.app.state::<Arc<PresetLibrary>>();
        respond(
            thumbs,
            &self.sessions(),
            &library,
            &url.parse::<Uri>().unwrap(),
        )
    }

    fn renders(&self) -> usize {
        self.renders.load(Ordering::Relaxed)
    }
}

fn wait_for(count: &AtomicUsize, at_least: usize) {
    let deadline = Instant::now() + WAIT;
    while count.load(Ordering::Relaxed) < at_least {
        assert!(Instant::now() < deadline, "still {count:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn decoded_image() -> Decoded {
    let mut pyramid = PreviewPyramid::new(6000, 4000);
    let (w, h) = pyramid.dims(2);
    let data = vec![[0.5, 0.5, 0.5, 1.0]; w as usize * h as usize];
    pyramid.build_from(2, &LinearImage { w, h, data }).unwrap();
    Decoded {
        pyramid,
        exif: ExifLensQuery {
            cam_maker: String::new(),
            cam_model: String::new(),
            lens_model: None,
            focal_mm: None,
            focal35_mm: None,
            aperture: None,
            distance_m: None,
        },
    }
}

fn mime(r: &Response<Vec<u8>>) -> &str {
    assert_eq!(r.headers()["cache-control"], "no-store");
    r.headers()["content-type"].to_str().unwrap()
}

fn is_placeholder(r: &Response<Vec<u8>>) -> bool {
    r.status() == StatusCode::OK && mime(r) == "image/svg+xml"
}

// TC-INT-PRESET-005: 20 hovers render P(t) at L3 and change neither params, History nor sidecar;
// leaving brings the edited image back.
#[tokio::test(flavor = "multi_thread")]
async fn hover_renders_the_preset_and_leaves_no_trace() {
    let f = Fixture::new();
    let (s, frames) = f.ready("s");
    s.set_params(&json!({"tone": {"shadows": -30}}), None, None)
        .unwrap();
    f.writer.flush(s.image_path().unwrap(), WAIT).unwrap();
    while frames.recv_timeout(WAIT).unwrap().quality != Quality::Settled {}
    let sidecar = sidecar_path(s.image_path().unwrap());
    let trace = || {
        (
            s.params(),
            s.history_list().head,
            std::fs::read(&sidecar).unwrap(),
        )
    };
    let before = trace();

    let mut last = 0;
    for i in 0..PRESETS {
        let generation = f.hover(&format!("p{i}"), 100).await.unwrap();
        assert!(generation > last);
        last = generation;
        let frame = frames.recv_timeout(WAIT).unwrap();
        assert_eq!(frame.generation, generation);
        assert_eq!(frame.variant, FrameVariant::After);
        assert_eq!((frame.level, frame.quality), (3, Quality::Interactive));
        assert_eq!(frame.rev, 1);
        assert_eq!(usize::try_from(frame.shadows).unwrap(), i + 1);
    }
    // Amount runs from the current value: -30 → 20 at 50 %.
    f.hover("p19", 50).await.unwrap();
    assert_eq!(frames.recv_timeout(WAIT).unwrap().shadows, -5);

    f.leave().await;
    let frame = frames.recv_timeout(WAIT).unwrap();
    assert!(frame.generation > last);
    assert_eq!(frame.shadows, -30);
    let settled = frames.recv_timeout(WAIT).unwrap();
    assert_eq!(
        (settled.level, settled.quality, settled.shadows),
        (1, Quality::Settled, -30)
    );
    f.leave().await;
    assert!(
        frames.recv_timeout(Duration::from_millis(300)).is_err(),
        "leaving twice renders nothing"
    );
    f.writer.flush(s.image_path().unwrap(), WAIT).unwrap();
    assert_eq!(trace(), before);
}

// TC-INT-PRESET-005: a newer hover cancels the running one, and those in between never render.
#[tokio::test(flavor = "multi_thread")]
async fn latest_hover_wins() {
    let f = Fixture::new();
    let (go_tx, go) = channel();
    let (_, decoded) = channel();
    let frames = f.open("s", decoded, Some(go));
    for _ in 0..2 {
        go_tx.send(()).unwrap();
        frames.recv_timeout(WAIT).unwrap();
    }
    f.hover("p0", 100).await.unwrap();
    // The render thread takes the first one before the others arrive.
    wait_for(&f.started, 3);
    let mut last = 0;
    for i in 1..PRESETS {
        last = f.hover(&format!("p{i}"), 100).await.unwrap();
    }
    go_tx.send(()).unwrap();
    go_tx.send(()).unwrap();
    let first = frames.recv_timeout(WAIT).unwrap();
    assert!(first.superseded);
    let frame = frames.recv_timeout(WAIT).unwrap();
    assert_eq!((frame.generation, frame.shadows), (last, 20));
    assert!(!frame.superseded);
    assert!(frames.recv_timeout(Duration::from_millis(200)).is_err());
}

// TC-INT-PRESET-005: an edit ends the preview, so clicking a preset shows the applied params.
#[tokio::test(flavor = "multi_thread")]
async fn an_edit_replaces_the_preview() {
    let f = Fixture::new();
    let (s, frames) = f.ready("s");
    f.hover("p9", 100).await.unwrap();
    assert_eq!(frames.recv_timeout(WAIT).unwrap().shadows, 10);
    preset_apply(
        f.app.state(),
        f.app.state(),
        "s".into(),
        "p4".into(),
        100,
        Some(vec![PresetGroup::Tone]),
    )
    .await
    .unwrap();
    for quality in [Quality::Interactive, Quality::Settled] {
        let frame = frames.recv_timeout(WAIT).unwrap();
        assert_eq!((frame.quality, frame.shadows), (quality, 5));
    }
    assert_eq!(s.version(), 1);
    f.leave().await;
    assert!(frames.recv_timeout(Duration::from_millis(300)).is_err());
}

// TC-INT-PRESET-005: contracts/ipc-preset.md §1 errors.
#[tokio::test(flavor = "multi_thread")]
async fn hover_errors() {
    let f = Fixture::new();
    assert_eq!(f.hover("p0", 100).await, Err(ErrorCode::NotFound));
    let (decoded_tx, decoded) = channel();
    let frames = f.open("s", decoded, None);
    assert_eq!(f.hover("p0", 100).await, Err(ErrorCode::InvalidState));
    decoded_tx.send(()).unwrap();
    frames.recv_timeout(WAIT).unwrap();
    assert_eq!(f.hover("nope", 100).await, Err(ErrorCode::NotFound));
    assert_eq!(f.hover("p0", 201).await, Err(ErrorCode::InvalidArg));
    std::fs::write(f.dir.path().join("p1.literaw-preset.json"), "{").unwrap();
    assert_eq!(f.hover("p1", 100).await, Err(ErrorCode::PresetInvalid));
}

// TC-INT-PRESET-005: a thumbnail is a JPEG of P(amount) with a long edge of 256, rendered once per
// (image, params, preset, amount), also after a restart.
#[test]
fn thumbnail_is_rendered_then_cached() {
    let f = Fixture::new();
    let (s, _frames) = f.ready("s");
    let thumbs = f.thumbs();
    let url = "literaw://preset-thumb/s/p19?a=100&v=0-abcdef01";
    let first = f.get(&thumbs, url);
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(mime(&first), "image/jpeg");
    let image = turbojpeg::decompress(first.body(), turbojpeg::PixelFormat::RGB).unwrap();
    assert_eq!((image.width, image.height), (256, 171));
    // Linear 0.2 is 124 in sRGB.
    assert!(image.pixels[0].abs_diff(124) <= 3, "{}", image.pixels[0]);

    assert_eq!(f.get(&thumbs, url).body(), first.body());
    let webview2 = "http://literaw.localhost/preset-thumb/s/p19?a=100";
    assert_eq!(f.get(&thumbs, webview2).body(), first.body());
    assert_eq!(f.get(&f.thumbs(), url).body(), first.body());
    assert_eq!(f.renders(), 1);

    f.get(&thumbs, "literaw://preset-thumb/s/p19?a=50");
    assert_eq!(f.renders(), 2);
    s.set_params(&json!({"tone": {"shadows": -30}}), None, None)
        .unwrap();
    f.get(&thumbs, "literaw://preset-thumb/s/p19?a=50");
    assert_eq!(f.renders(), 3);
    // Same params, other image.
    let (_other, _frames) = f.ready("t");
    f.get(&thumbs, "literaw://preset-thumb/t/p19?a=100");
    assert_eq!(f.renders(), 4);
    write_preset(f.dir.path(), "p19", 90, &json!({}));
    f.get(&thumbs, "literaw://preset-thumb/t/p19?a=100");
    assert_eq!(f.renders(), 5);
}

// TC-INT-PRESET-005: contracts/ipc-preset.md §2 table.
#[test]
fn thumbnail_fallbacks() {
    let f = Fixture::new();
    let thumbs = f.thumbs();
    for url in [
        "literaw://preset-thumb/none/p0?a=100",
        "literaw://preset-thumb/_/none?a=100",
        "literaw://preset-thumb/_/p0?a=201",
        "literaw://preset-thumb/_/p0",
        "literaw://preset-thumb/_/p0/x?a=100",
        "literaw://preset-thumb/_",
    ] {
        let r = f.get(&thumbs, url);
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{url}");
        assert!(r.body().is_empty());
    }

    // No image open: the packaged sample, else the placeholder.
    let sample = "literaw://preset-thumb/_/p0?a=100";
    assert!(is_placeholder(&f.get(&thumbs, sample)));
    let jpeg = [0xFF, 0xD8, 0xFF, 0xD9];
    std::fs::create_dir(f.dir.path().join("thumbs")).unwrap();
    std::fs::write(f.dir.path().join("thumbs/p0.jpg"), jpeg).unwrap();
    write_preset(
        f.dir.path(),
        "p0",
        1,
        &json!({"thumbnail": "thumbs/p0.jpg"}),
    );
    let r = f.get(&thumbs, sample);
    assert_eq!((mime(&r), r.body().as_slice()), ("image/jpeg", &jpeg[..]));
    // Neither a path outside the library nor a file that is no image is served.
    std::fs::write(f.dir.path().join("thumbs/note.txt"), "text").unwrap();
    for path in ["../secret.jpg", "/etc/hostname", "thumbs/note.txt"] {
        write_preset(f.dir.path(), "p0", 1, &json!({"thumbnail": path}));
        assert!(is_placeholder(&f.get(&thumbs, sample)), "{path}");
    }

    // Not decoded yet.
    let (decoded_tx, decoded) = channel();
    let frames = f.open("s", decoded, None);
    let url = "literaw://preset-thumb/s/p1?a=100";
    assert!(is_placeholder(&f.get(&thumbs, url)));
    decoded_tx.send(()).unwrap();
    for _ in 0..2 {
        frames.recv_timeout(WAIT).unwrap();
    }
    // No renderer, or one that fails.
    let cache = f.dir.path().join("cache");
    let none = PresetThumbs::new(cache.clone(), None);
    assert!(is_placeholder(&f.get(&none, url)));
    let failing: Arc<ThumbPasses> = Arc::new(|_: &EditSession, _: &DevelopParams| None);
    let failing = PresetThumbs::new(cache, Some(failing));
    assert!(is_placeholder(&f.get(&failing, url)));
    assert_eq!(mime(&f.get(&thumbs, url)), "image/jpeg");
}

// REQ-L01-19: thumbnails wait for interactive renders; a params change drops those still waiting.
#[test]
fn thumbnails_yield_to_renders_and_stale_ones_are_dropped() {
    let f = Fixture::new();
    let (s, _frames) = f.ready("s");
    let thumbs = f.thumbs();
    let sessions = f.sessions().inner().clone();
    let library = Arc::clone(&f.app.state::<Arc<PresetLibrary>>());
    let get = || {
        let url = Uri::from_static("literaw://preset-thumb/s/p1?a=100");
        respond(&thumbs, &sessions, &library, &url)
    };
    std::thread::scope(|scope| {
        let busy = sessions.gate().interacting();
        let stale = scope.spawn(get);
        wait_for(&f.renders, 1);
        std::thread::sleep(Duration::from_millis(200));
        assert!(!stale.is_finished(), "rendered during an interaction");
        s.set_params(&json!({"tone": {"shadows": -30}}), None, None)
            .unwrap();
        let fresh = scope.spawn(get);
        assert!(is_placeholder(&stale.join().unwrap()));
        assert!(!fresh.is_finished());
        drop(busy);
        assert_eq!(mime(&fresh.join().unwrap()), "image/jpeg");
    });
}

// TC-PERF-PRESET-002 (host part): the overhead of hover and thumbnail without the node graph. The
// p95 of 150 ms on Tier B needs the real renderer: e2e/perf/preset_hover.spec.ts.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "timing; run with --release -- --ignored --nocapture"]
async fn perf_hover_and_thumbnail_overhead() {
    let f = Fixture::new();
    let (_s, frames) = f.ready("s");
    let p95 = |mut ms: Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        ms[ms.len() * 95 / 100]
    };
    let mut hover = Vec::new();
    for i in 0..PRESETS {
        let start = Instant::now();
        f.hover(&format!("p{i}"), 100).await.unwrap();
        frames.recv_timeout(WAIT).unwrap();
        hover.push(start.elapsed().as_secs_f64() * 1e3);
    }
    std::thread::sleep(Duration::from_millis(200));
    let thumbs = f.thumbs();
    let mut thumb = Vec::new();
    for i in 0..PRESETS {
        let start = Instant::now();
        f.get(&thumbs, &format!("literaw://preset-thumb/s/p{i}?a=100"));
        thumb.push(start.elapsed().as_secs_f64() * 1e3);
    }
    let (hover, thumb) = (p95(hover), p95(thumb));
    println!("overhead p95: hover {hover:.2} ms, thumbnail {thumb:.2} ms");
    assert!(hover <= 150.0 && thumb <= 150.0);
}
