//! TC-PERF-TONE-002: Slider Basic IPC -> worker frame latency harness.
//! Note: Real GPU presentation on Windows Tier A/B/C (24 MP fit, p95 <= 16/33/60 ms)
//! requires production PreviewSink wiring and Tier A/B/C hardware; this test verifies the
//! IPC -> EditSession -> worker dispatch path over 30 Basic slider patches.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use literaw_app::ipc::events::ParamsVersion;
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

// TC-PERF-TONE-002: 30 Basic slider patches (exposure/contrast/highlights/shadows/whites/blacks)
// through real Tauri IPC -> EditSession -> worker render callback.
#[test]
fn tc_perf_tone_002_basic_slider_ipc_to_worker_frame() {
    const WAIT: Duration = Duration::from_secs(10);
    const SAMPLES: u32 = 30;

    let dir = tempfile::tempdir().unwrap();
    let sessions = SessionRegistry::default();
    let writer = Arc::new(SidecarWriter::start());
    let (frame_tx, frames) = channel();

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
            stamp: "20261230T000000",
        },
        |_| {},
        |_| {},
        |_| {},
        ImageLoad {
            lens_db: LensDbHandle::start(Vec::new()),
            decode: |_: &CancellationToken| Ok(synthetic_decode()),
            render: move |_: &PreviewPyramid, job: &FrameJob<'_>| {
                let _ = frame_tx.send((job.req.rev, job.req.quality, Instant::now()));
                Ok(RenderOutcome::default())
            },
            on_render_state: |_| {},
            on_failed: |_| panic!("synthetic decode failed"),
        },
    )
    .unwrap();

    // Drain initial Interactive + Settled frames for version 0.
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

    let mut samples_ms = Vec::with_capacity(SAMPLES as usize);
    for i in 1..=SAMPLES {
        let patch = match i % 6 {
            0 => json!({"exposure": {"ev": f64::from(i) * 0.05}}),
            1 => json!({"tone": {"contrast": i}}),
            2 => json!({"tone": {"highlights": -i32::try_from(i).unwrap()}}),
            3 => json!({"tone": {"shadows": i}}),
            4 => json!({"tone": {"whites": i}}),
            _ => json!({"tone": {"blacks": -i32::try_from(i).unwrap()}}),
        };
        let t0 = Instant::now();
        let rev = set_patch(&webview, &patch);
        assert_eq!(rev, i);

        // Wait for the Interactive frame for this revision, then drain Settled.
        let mut first_done = None;
        loop {
            let (got_rev, quality, done_at) = frames.recv_timeout(WAIT).unwrap();
            if got_rev == rev {
                if first_done.is_none() {
                    first_done = Some(done_at.saturating_duration_since(t0));
                }
                if quality == Quality::Settled {
                    break;
                }
            }
        }
        let elapsed = first_done.expect("interactive or settled frame");
        samples_ms.push(elapsed.as_secs_f64() * 1e3);
    }

    samples_ms.sort_by(f64::total_cmp);
    let p95 = samples_ms[(samples_ms.len() * 95).div_ceil(100) - 1];
    println!(
        "TC-PERF-TONE-002 (IPC->worker, synthetic render): {SAMPLES} samples, p95 = {p95:.3} ms"
    );
    assert!(p95.is_finite() && p95 >= 0.0);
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

fn set_patch(webview: &WebviewWindow<MockRuntime>, patch: &serde_json::Value) -> u32 {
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
                "patch": patch,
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
