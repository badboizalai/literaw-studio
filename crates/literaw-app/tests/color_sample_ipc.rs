//! TC-INT-HSL-002: `dev_color_sample` over real IPC (mock runtime), SPEC-P07 REQ-P07-10, AC-P07-07.
//!
//! The G3 portrait set is not in the repo: the cheek is a synthetic skin patch at the DEC-037(1)
//! target (CIELAB `h_ab` 48° ≈ OkLCh 42.6°).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use literaw_app::develop::color_sample_commands::{self as sample, SampleFrame, SampleFrames};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_color::oklab::OklabWork;
use literaw_core::geom::{CropRect, GeomMap, Orientation};
use literaw_core::graph::Roi;
use literaw_core::params::{DevelopParams, ParamStore, SourceKind};
use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// 32×32 cache level of a 64×64 source shown 1:1: left half skin, right half grey.
fn frame() -> SampleFrame {
    let work = OklabWork::new().unwrap();
    let (sin, cos) = 42.6_f64.to_radians().sin_cos();
    #[allow(clippy::cast_possible_truncation)]
    let patch_rgb = work.to_work([0.7, 0.1 * cos, 0.1 * sin]).map(|v| v as f32);
    let n08: Vec<f32> = (0..32 * 32)
        .flat_map(|i| if i % 32 < 16 { patch_rgb } else { [0.18; 3] })
        .collect();
    SampleFrame {
        n08: n08.into(),
        width: 32,
        height: 32,
        map: GeomMap {
            src_size: (64, 64),
            out_size: (64, 64),
            out_scale: 1.0,
            lens: None,
            orient: Orientation::from_exif(1),
            h: IDENTITY,
            h_inv: IDENTITY,
            crop: CropRect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                angle_deg: 0.0,
            },
        },
    }
}

fn webview(
    publish: bool,
) -> (
    tauri::App<tauri::test::MockRuntime>,
    WebviewWindow<tauri::test::MockRuntime>,
) {
    let sessions = SessionRegistry::default();
    let (history, _changes) = std::sync::mpsc::channel();
    let view = Roi {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };
    sessions.open(EditSession::new(
        "s1",
        "img1",
        ParamStore::new(DevelopParams::default(), SourceKind::Raw),
        (view, 1),
        history,
        |_| {},
    ));
    let frames = SampleFrames::default();
    if publish {
        frames.publish("s1", frame());
    }
    let app = mock_builder()
        .manage(sessions)
        .manage(frames)
        .invoke_handler(tauri::generate_handler![sample::dev_color_sample])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    (app, webview)
}

fn call(
    webview: &WebviewWindow<tauri::test::MockRuntime>,
    session: &str,
    x: f64,
    y: f64,
    radius: u8,
) -> Result<Value, Value> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: "dev_color_sample".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: json!({"sessionId": session, "x": x, "y": y, "radius": radius}).into(),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect()
}

#[test]
fn cheek_is_mostly_orange_within_budget() {
    let (_app, webview) = webview(true);
    let started = Instant::now();
    let out = call(&webview, "s1", 16.0, 32.0, 2).unwrap();
    let elapsed = started.elapsed();
    // Spec limit in release; unoptimised builds on slow CI runners get slack.
    let budget = Duration::from_millis(if cfg!(debug_assertions) { 100 } else { 10 });
    assert!(elapsed <= budget, "{elapsed:?}");

    let bands = floats(&out["bandWeights"]);
    assert!(bands[1] >= bands[0] && bands[1] >= 0.55, "{bands:?}");
    assert!((bands.iter().sum::<f64>() - 1.0).abs() < 1e-5, "{bands:?}");
    let lch = floats(&out["oklch"]);
    assert!((lch[0] - 0.7).abs() < 1e-3 && (lch[1] - 0.1).abs() < 1e-3);
    assert!((lch[2] - 42.6).abs() < 0.1, "{lch:?}");
    assert!((floats(&out["zoneWeights"]).iter().sum::<f64>() - 1.0).abs() < 1e-5);
    assert_eq!(floats(&out["sourceXy"]), [16.0, 32.0]);
}

#[test]
fn grey_has_no_band_weight_and_corner_window_is_clamped() {
    let (_app, webview) = webview(true);
    let out = call(&webview, "s1", 63.9, 63.9, 8).unwrap();
    assert_eq!(floats(&out["bandWeights"]), [0.0; 8]);
    assert!(floats(&out["oklch"])[1] < 1e-3);
}

#[test]
fn bad_point_radius_and_session_are_rejected() {
    let (_app, webview) = webview(true);
    for (x, y, radius, reason) in [
        (-1.0, 0.0, 2, "out_of_bounds"),
        (64.0, 0.0, 2, "out_of_bounds"),
        (0.0, 64.5, 2, "out_of_bounds"),
        (1.0, 1.0, 9, "radius"),
    ] {
        let err = call(&webview, "s1", x, y, radius).unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG", "{err}");
        assert_eq!(err["params"]["path"], "color_sample");
        assert_eq!(err["params"]["reason"], reason);
    }
    let err = call(&webview, "nope", 1.0, 1.0, 2).unwrap_err();
    assert_eq!(err["code"], "E_NOT_FOUND");
}

#[test]
fn session_without_a_rendered_frame_is_an_invalid_state() {
    let (_app, webview) = webview(false);
    let err = call(&webview, "s1", 1.0, 1.0, 2).unwrap_err();
    assert_eq!(err["code"], "E_INVALID_STATE");
}
