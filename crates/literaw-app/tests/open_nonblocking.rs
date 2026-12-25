//! T-P11-04 — opening an image does not wait for the RAW (REQ-P11-02, -03, -04; AC-P11-03).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use literaw_app::ipc::error::{ErrorCode, IpcError};
use literaw_app::ipc::events::{DevOpenFailed, DevRenderState, RenderPhase, RenderQuality};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::close::close_session;
use literaw_app::session::edit_session::RenderOutcome;
use literaw_app::session::frames::FrameVariant;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::{
    Decoded, FrameJob, ImageLoad, OpenRequest, OpenedImage, open_image,
};
use literaw_core::compare::{CompareBase, CompareMode};
use literaw_core::graph::{Quality, Roi};
use literaw_core::nodes::demosaic::normalize::RawMosaic;
use literaw_core::nodes::demosaic::pad::Cfa;
use literaw_core::optics::ExifLensQuery;
use literaw_core::params::SourceKind;
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::pyramid::build::build_from_mosaic;
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use serde_json::json;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(10);

/// What the render callback saw: `(level, final, rev, roi)`.
type Frame = (u8, bool, u32, (u32, u32));

/// `(gen, variant, tone.shadows, crop.x)` of a rendered frame.
type Rendered = (u32, FrameVariant, i16, f32);

struct Fixture {
    dir: PathBuf,
    sessions: SessionRegistry,
    writer: Arc<SidecarWriter>,
    opened: OpenedImage,
    frames: Receiver<Frame>,
    rendered: Receiver<Rendered>,
    failed: Receiver<DevOpenFailed>,
    states: Arc<Mutex<Vec<DevRenderState>>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open(
    name: &str,
    decode: impl FnOnce(&CancellationToken) -> Result<PreviewPyramid, IpcError> + Send + 'static,
) -> Fixture {
    let dir = std::env::temp_dir().join(format!("literaw-p11-04-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let states = Arc::new(Mutex::new(Vec::new()));
    let (frame_tx, frames) = channel();
    let (rendered_tx, rendered) = channel();
    let (failed_tx, failed) = channel();
    let state_sink = states.clone();
    let view = Roi {
        x: 0,
        y: 0,
        w: 16,
        h: 12,
    };
    let opened = open_image(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &dir.join("IMG_0001.RAF"),
            source: SourceInfo {
                filename: "IMG_0001.RAF".into(),
                size: 4,
                fast_hash: "blake3:abcd".into(),
                kind: SourceKind::Raw,
                camera: None,
                orientation: None,
                extra: serde_json::Map::new(),
            },
            view: (view, 2),
            stamp: "20261222T000000",
        },
        |_| {},
        |_| {},
        |_| {},
        ImageLoad {
            lens_db: LensDbHandle::start(Vec::new()),
            decode: move |cancel: &CancellationToken| {
                Ok(Decoded {
                    pyramid: decode(cancel)?,
                    exif: ExifLensQuery {
                        cam_maker: String::new(),
                        cam_model: String::new(),
                        lens_model: None,
                        focal_mm: None,
                        focal35_mm: None,
                        aperture: None,
                        distance_m: None,
                    },
                })
            },
            render: move |pyramid: &PreviewPyramid, job: &FrameJob<'_>| {
                assert!(pyramid.has_level(job.req.level));
                let _ = rendered_tx.send((
                    job.generation,
                    job.variant,
                    job.params.tone.shadows,
                    job.params.geometry.crop.x,
                ));
                let last = job.req.quality == Quality::Settled;
                let roi = (job.req.roi.w, job.req.roi.h);
                let _ = frame_tx.send((job.req.level, last, job.req.rev, roi));
                Ok(RenderOutcome::default())
            },
            on_render_state: move |e| state_sink.lock().unwrap().push(e),
            on_failed: move |e| {
                let _ = failed_tx.send(e);
            },
        },
    )
    .unwrap();
    Fixture {
        dir,
        sessions,
        writer,
        opened,
        frames,
        rendered,
        failed,
        states,
    }
}

/// A 14-bit RGGB mosaic through the real half-size path.
fn bayer(width: u32, height: u32) -> PreviewPyramid {
    let mosaic = vec![4096; width as usize * height as usize];
    build_from_mosaic(&RawMosaic {
        mosaic: &mosaic,
        width,
        height,
        cfa: &Cfa::Bayer([[0, 1], [1, 2]]),
        black_per_cfa: &[512.0; 4],
        white: 16383.0,
        wb_ref: [2.0, 1.0, 1.5],
    })
    .unwrap()
}

// TC-INT-PYR-001: a decoder that takes 2 s delays neither patches nor other calls, and the first
// frame already has all 10 patches.
#[test]
fn slow_decode_blocks_nothing_and_first_frame_has_every_patch() {
    let (go, wait_for_go) = channel::<()>();
    let started = Instant::now();
    let f = open("slow", move |_| {
        // Ends 2 s after the open, or earlier if the test fails and drops `go`.
        let _ = wait_for_go.recv_timeout(Duration::from_secs(2));
        Ok(bayer(64, 48))
    });
    assert!(started.elapsed() < Duration::from_secs(1), "open waited");
    assert_eq!(f.opened.embedded_jpeg_url, "literaw://preview/img1/2560");

    // AC-P11-03: `loading` is reported while the decode still runs.
    let deadline = Instant::now() + WAIT;
    while f.states.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        *f.states.lock().unwrap(),
        [DevRenderState {
            session_id: "s1".into(),
            state: RenderPhase::Loading,
            quality: RenderQuality::Interactive,
            generation: 0,
            version: 0,
            ms: 0,
            out_of_bounds: false,
        }]
    );

    for i in 1..=10 {
        let call = Instant::now();
        let session = f.sessions.get("s1").unwrap();
        let v = session
            .set_params(&json!({"tone": {"shadows": i}}), None, None)
            .unwrap();
        // `lib_list_images` does not exist yet; this reads the same registry the UI lists.
        assert_eq!(f.sessions.briefs()[0].params_version, i);
        assert!(
            call.elapsed() <= Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 50 }),
            "patch {i}"
        );
        assert_eq!(v.params_version, i);
    }
    assert!(f.frames.try_recv().is_err(), "nothing to render yet");

    assert_eq!(f.frames.recv_timeout(WAIT).unwrap(), (3, false, 10, (8, 6)));
    assert_eq!(
        f.frames.recv_timeout(WAIT).unwrap(),
        (2, true, 10, (16, 12))
    );
    drop(go);
    let deadline = Instant::now() + WAIT;
    while f.states.lock().unwrap().len() < 5 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let states = f.states.lock().unwrap();
    let phases: Vec<_> = states.iter().map(|s| s.state).collect();
    assert_eq!(
        phases,
        [
            RenderPhase::Loading,
            RenderPhase::Rendering,
            RenderPhase::Idle,
            RenderPhase::Refining,
            RenderPhase::Idle
        ]
    );
    assert!(states[1..].iter().all(|s| s.version == 10));
}

// REQ-P11-04: once open, the same thread keeps rendering patches (interactive, then settled).
#[test]
fn patches_after_the_open_are_rendered() {
    let f = open("patch", |_| Ok(bayer(64, 48)));
    for _ in 0..2 {
        f.frames.recv_timeout(WAIT).unwrap();
    }
    let session = f.sessions.get("s1").unwrap();
    assert!(session.view_map().is_ok(), "the decode sets the frame size");
    session
        .set_params(&json!({"vibrance": 5}), None, None)
        .unwrap();
    assert_eq!(f.frames.recv_timeout(WAIT).unwrap(), (3, false, 1, (8, 6)));
    assert_eq!(f.frames.recv_timeout(WAIT).unwrap(), (2, true, 1, (16, 12)));
}

// REQ-U04-12, -13, CHG-0044: the render thread also renders the Before frame, with its own params
// and the next `gen` of the session, and only when an edit changes it.
#[test]
fn before_frame_is_rendered_next_to_the_edited_one() {
    use FrameVariant::{After, Before};
    let f = open("before", |_| Ok(bayer(64, 48)));
    let session = f.sessions.get("s1").unwrap();
    let mut last = 0;
    let mut next = || {
        let (generation, variant, shadows, crop_x) = f.rendered.recv_timeout(WAIT).unwrap();
        assert!(generation > last, "gen {generation} after {last}");
        last = generation;
        (variant, shadows, crop_x)
    };
    let patch = |p| session.set_params(&p, None, None).unwrap();
    assert_eq!([next(), next()], [(After, 0, 0.0); 2]);

    // `prepare` waits for the settled frame of the edit.
    patch(json!({"tone": {"shadows": 7}}));
    session.set_compare(CompareMode::Prepare, CompareBase::Original);
    assert_eq!([next(), next()], [(After, 7, 0.0); 2]);
    assert_eq!(next(), (Before, 0, 0.0));

    // Showing it and a tone edit keep the `original` frame; a crop makes a new one, which `show`
    // renders before the settled frame of the edit.
    session.set_compare(CompareMode::Show, CompareBase::Original);
    patch(json!({"tone": {"shadows": 9}}));
    assert_eq!([next(), next()], [(After, 9, 0.0); 2]);
    patch(json!({"geometry": {"crop": {"x": 0.5, "w": 0.5}}}));
    assert_eq!(
        [next(), next(), next()],
        [(After, 9, 0.5), (Before, 0, 0.5), (After, 9, 0.5)]
    );
    session.set_compare(CompareMode::Show, CompareBase::PreRetouch);
    assert_eq!(next(), (Before, 9, 0.5));
    assert_eq!(session.version(), 3, "only edits change paramsVersion");

    // `dev://render-state` follows the After frames, with their `gen`.
    let states = f.states.lock().unwrap();
    let gens: Vec<_> = states.iter().map(|s| s.generation).collect();
    assert!(gens.windows(2).all(|w| w[0] <= w[1]), "{gens:?}");
    assert!(gens.iter().all(|g| *g < last), "{gens:?}");
}

// Closing the image cancels a running decode; nothing is rendered or reported for it.
#[test]
fn close_cancels_the_decode() {
    let (cancelled_tx, cancelled) = channel();
    let f = open("close", move |cancel| {
        let deadline = Instant::now() + WAIT;
        while !cancel.is_cancelled() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = cancelled_tx.send(cancel.is_cancelled());
        Err(IpcError::new(ErrorCode::Cancelled))
    });
    close_session(&f.sessions, &f.writer, "s1").unwrap();
    assert!(cancelled.recv_timeout(WAIT).unwrap());
    // Both callbacks are dropped with the thread, so this waits for its end, not for a timeout.
    assert!(f.frames.recv_timeout(WAIT).is_err());
    assert!(f.failed.recv_timeout(WAIT).is_err());
    let states = f.states.lock().unwrap();
    assert!(states.iter().all(|s| s.state == RenderPhase::Loading));
}

// CHG-0038: one `dev://open-failed`, without the log detail (it may hold a path), and no
// `render-state` after it.
#[test]
fn failed_decode_is_reported_and_the_session_stays_open() {
    let f = open("fail", |_| {
        let mut error = IpcError::new(ErrorCode::DecodeCorrupt);
        error.detail = Some("/home/u/IMG_0001.RAF: bad header".into());
        Err(error)
    });
    let failed = f.failed.recv_timeout(WAIT).unwrap();
    assert_eq!(failed.session_id, "s1");
    assert_eq!(failed.error, IpcError::new(ErrorCode::DecodeCorrupt));
    assert!(f.sessions.get("s1").is_ok());
    assert!(f.frames.recv_timeout(WAIT).is_err());
    // The thread has ended, so the callback is gone: nothing more can arrive.
    assert!(f.failed.try_recv().is_err());
    let states = f.states.lock().unwrap();
    let phases: Vec<_> = states.iter().map(|s| s.state).collect();
    assert_eq!(phases, [RenderPhase::Loading]);
}

// TC-PERF-PYR-001 (part): open → first frame without LibRaw unpack and without the node graph,
// neither of which can be called from here yet. Prints the numbers for verification.md §2.
#[test]
#[cfg_attr(debug_assertions, ignore = "timing: run with --release")]
fn open_to_first_frame_on_synthetic_mosaics() {
    for (name, w, h, limit_ms) in [("24MP", 6000, 4000, 1500), ("61MP", 9600, 6376, 2500)] {
        let mut runs: Vec<(Duration, Duration, Duration)> = (0..10)
            .map(|_| {
                let (built_tx, built) = channel();
                let start = Instant::now();
                let f = open(name, move |_| {
                    let start = Instant::now();
                    let pyramid = bayer(w, h);
                    let _ = built_tx.send(start.elapsed());
                    Ok(pyramid)
                });
                let returned = start.elapsed();
                f.frames.recv_timeout(WAIT).unwrap();
                (start.elapsed(), returned, built.recv().unwrap())
            })
            .collect();
        runs.sort();
        println!(
            "{name}: first frame median {:?} max {:?}; open returned {:?}; mosaic -> L4 {:?}",
            runs[5].0, runs[9].0, runs[5].1, runs[5].2
        );
        assert!(runs[9].0 < Duration::from_millis(limit_ms), "{name}");
    }
}
