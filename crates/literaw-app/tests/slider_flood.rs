//! Slider patches over real Tauri IPC with a simulated animation clock and preview renderer.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use literaw_app::ipc::events::{DevRenderState, ParamsVersion, RenderPhase};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::commands;
use literaw_app::session::edit_session::RenderOutcome;
use literaw_app::session::lens_db::LensDbHandle;
use literaw_app::session::open::{Decoded, FrameJob, ImageLoad, OpenRequest, open_image};
use literaw_core::graph::{Quality, Roi};
use literaw_core::optics::ExifLensQuery;
use literaw_core::params::SourceKind;
use literaw_core::pyramid::PreviewPyramid;
use literaw_io::sidecar::{SidecarWriter, SourceInfo};
use serde_json::json;
use tauri::http::HeaderMap;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio_util::sync::CancellationToken;

// TC-INT-IPC-006: sampling 1,000 slider values at 60 Hz bounds preview starts and the final
// settled frame reflects the last IPC patch, even when patches overtake a dequeued job.
#[test]
fn slider_flood_keeps_the_latest_preview_revision() {
    const WAIT: Duration = Duration::from_secs(10);
    const INPUTS: u32 = 1_000;
    const FRAMES: u32 = 60;

    let dir = tempfile::tempdir().unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let (frame_tx, frames) = channel();
    let (started_tx, started) = channel();
    let (resume, paused) = channel();
    let starts = Arc::new(AtomicUsize::new(0));
    let starts_on_worker = starts.clone();
    open_image(
        &sessions,
        &writer,
        OpenRequest {
            session_id: "s1".into(),
            image_id: "img1".into(),
            image: &dir.path().join("IMG.RAF"),
            source: SourceInfo {
                filename: "IMG.RAF".into(),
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
                    w: 16,
                    h: 12,
                },
                2,
            ),
            stamp: "20261226T000000",
        },
        |_| {},
        |_| {},
        |_| {},
        ImageLoad {
            lens_db: LensDbHandle::start(Vec::new()),
            decode: |_: &CancellationToken| Ok(synthetic_decode()),
            render: move |_: &PreviewPyramid, job: &FrameJob<'_>| {
                let _ = frame_tx.send((job.req.rev, job.req.quality, job.params.tone.shadows));
                Ok(RenderOutcome::default())
            },
            on_render_state: move |e: DevRenderState| {
                if e.version > 0
                    && matches!(e.state, RenderPhase::Rendering | RenderPhase::Refining)
                {
                    starts_on_worker.fetch_add(1, Ordering::Relaxed);
                }
                if e.version == 1 && e.state == RenderPhase::Rendering {
                    // Pause after dequeue, before the worker reads the job's parameters.
                    started_tx.send(()).unwrap();
                    paused.recv_timeout(WAIT).unwrap();
                }
            },
            on_failed: |_| panic!("synthetic decode failed"),
        },
    )
    .unwrap();
    assert_eq!(frames.recv_timeout(WAIT).unwrap().0, 0);
    assert_eq!(frames.recv_timeout(WAIT).unwrap().0, 0);

    let app = mock_builder()
        .manage(sessions)
        .invoke_handler(tauri::generate_handler![commands::dev_set_params])
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();

    // At each simulated animation frame, the client sends the most recent of the 1 kHz inputs.
    for frame in 1..=FRAMES {
        let last_input = frame * INPUTS / FRAMES;
        let shadows = (last_input - 1) % 100 + 1;
        assert_eq!(set_shadows(&webview, shadows), frame);
        if frame == 1 {
            started.recv_timeout(WAIT).unwrap();
        }
    }
    resume.send(()).unwrap();

    loop {
        let (version, quality, shadows) = frames.recv_timeout(WAIT).unwrap();
        assert_eq!(
            (version, shadows),
            (FRAMES, 100),
            "superseded render reached the preview"
        );
        if quality == Quality::Settled {
            break;
        }
    }
    let starts = starts.load(Ordering::Relaxed);
    assert!(starts <= FRAMES as usize + 1);
    println!(
        "TC-INT-IPC-006: {INPUTS} inputs, {FRAMES} IPC patches, {starts} render starts, final version {FRAMES}"
    );
}

fn synthetic_decode() -> Decoded {
    Decoded {
        pyramid: PreviewPyramid::new(64, 48),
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

fn set_shadows(webview: &WebviewWindow<MockRuntime>, shadows: u32) -> u32 {
    let response: ParamsVersion = get_ipc_response(
        webview,
        InvokeRequest {
            cmd: "dev_set_params".into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::Json(json!({
                "sessionId": "s1",
                "patch": {"tone": {"shadows": shadows}},
                "coalesceKey": "shadows-drag",
            })),
            headers: HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .unwrap()
    .deserialize()
    .unwrap();
    response.params_version
}
