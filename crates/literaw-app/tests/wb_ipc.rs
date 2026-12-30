//! TC-INT-TONE-001: `dev_wb_info` / `dev_wb_pick` over real IPC (mock runtime), SPEC-P05
//! REQ-P05-04/-06/-07, AC-P05-04. The grey card is synthetic (virtual camera of `wb_resolve`).
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use std::sync::Arc;

use literaw_app::develop::wb_commands::{self as wb_ipc, WbFrame, WbFrames};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::session::edit_session::EditSession;
use literaw_color::cct::xy_from_cct_duv;
use literaw_color::dng::{CameraColorModel, DngMatrices, MatrixSource};
use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_color::primaries::Mat3;
use literaw_core::graph::Roi;
use literaw_core::nodes::color_base::ColorBaseSource;
use literaw_core::nodes::exposure::BaseEv;
use literaw_core::nodes::wb::{self, multipliers_from_temp_tint};
use literaw_core::params::{DevelopParams, ParamStore, SourceKind, Wb, WbMode};
use literaw_core::pyramid::{LinearImage, PreviewPyramid};
use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

fn camera() -> CameraColorModel {
    let base: Mat3 = [
        [0.6722, -0.0635, -0.0963],
        [-0.4287, 1.2460, 0.2028],
        [-0.0908, 0.2162, 0.5668],
    ];
    let w = xy_from_cct_duv(5500.0, 0.0).to_xyz().unwrap();
    let cm = base.map(|r| {
        let n = r[0] * w[0] + r[1] * w[1] + r[2] * w[2];
        r.map(|v| v / n)
    });
    CameraColorModel::new(MatrixSource::LibRawCamXyz, DngMatrices::from_libraw(cm)).unwrap()
}

/// Camera-native grey (18 %) lit by (temp, tint).
fn grey_under(temp_k: f64, tint: f64) -> [f32; 3] {
    multipliers_from_temp_tint(&camera(), temp_k, tint).map(|m| 0.18 / m)
}

/// 16×16 level of a 64×64 source, four columns of 4 px: grey card (3200 K), clipped, black,
/// and a cast no illuminant in range explains.
fn frame() -> WbFrame {
    let px = |rgb: [f32; 3], a: f32| [rgb[0], rgb[1], rgb[2], a];
    let columns = [
        px(grey_under(3200.0, 10.0), 0.0),
        px([1.0; 3], 7.0),
        px([0.0; 3], 0.0),
        px([0.02, 0.2, 0.6], 0.0),
    ];
    let l1 = LinearImage {
        w: 16,
        h: 16,
        data: (0..16 * 16).map(|i| columns[i % 16 / 4]).collect(),
    };
    let mut pyramid = PreviewPyramid::new(32, 32);
    pyramid.build_from(1, &l1).unwrap();
    WbFrame {
        pyramid: Arc::new(pyramid),
        src_size: (64, 64),
        model: camera(),
        as_shot: Some(multipliers_from_temp_tint(&camera(), 4300.0, -5.0)),
        auto: None,
    }
}

fn webview(
    frame: Option<WbFrame>,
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
    let frames = WbFrames::default();
    if let Some(f) = frame {
        frames.publish("s1", f);
    }
    let app = mock_builder()
        .manage(sessions)
        .manage(frames)
        .invoke_handler(tauri::generate_handler![
            wb_ipc::dev_wb_info,
            wb_ipc::dev_wb_pick
        ])
        .build(mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .unwrap();
    (app, webview)
}

fn call(
    webview: &WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    body: Value,
) -> Result<Value, Value> {
    let url = if cfg!(windows) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    get_ipc_response(
        webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().unwrap(),
            body: body.into(),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|body| body.deserialize().unwrap())
}

fn pick(
    webview: &WebviewWindow<tauri::test::MockRuntime>,
    x: f64,
    y: f64,
    radius: u8,
) -> Result<Value, Value> {
    let body = json!({"sessionId": "s1", "x": x, "y": y, "radius": radius});
    call(webview, "dev_wb_pick", body)
}

/// ΔE00 of the camera-native grey against the neutral of the same L*, rendered with `params`.
fn grey_error(rgb: [f32; 3], params: &DevelopParams) -> f64 {
    let gpu = ColorBaseSource {
        model: camera(),
        wb_as_shot: None,
        base_ev: BaseEv::default(),
    }
    .resolve(params)
    .unwrap();
    let cam = [0, 1, 2].map(|c| rgb[c] * gpu.wb_mul[c]);
    let work = [0, 1, 2].map(|row| (0..3).map(|col| gpu.cam_to_work[col][row] * cam[col]).sum());
    let lab = Mt0::new().unwrap().lab(work, 1.0);
    delta_e_2000(lab, [lab[0], 0.0, 0.0])
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap()
}

// TC-INT-TONE-001
#[test]
fn tc_int_tone_001_grey_card_becomes_neutral() {
    let (_app, webview) = webview(Some(frame()));
    let out = pick(&webview, 8.0, 32.0, 1).unwrap();
    assert_eq!(out["clamped"], false);
    assert_eq!(out["validFraction"], 1.0);
    let wb = &out["patch"]["wb"];
    assert_eq!(wb["mode"], "picker");
    assert!((int(&wb["temp_k"]) - 3200).abs() <= 50, "{wb}");
    assert!((int(&wb["tint"]) - 10).abs() <= 1, "{wb}");
    assert_eq!(int(&wb["temp_k"]) % 50, 0);

    let params = DevelopParams::from_sparse_json(&out["patch"], SourceKind::Raw).unwrap();
    let card = grey_under(3200.0, 10.0);
    let de = grey_error(card, &params);
    assert!(de < 2.0, "ΔE00 = {de}");
    // without the patch the card is visibly tinted
    assert!(grey_error(card, &DevelopParams::default()) > 2.0);
}

// TC-INT-TONE-001
#[test]
fn tc_int_tone_001_clipped_dark_and_out_of_image_are_rejected() {
    let (_app, webview) = webview(Some(frame()));
    for (x, y, radius, reason) in [
        (24.0, 32.0, 1, "clipped_or_dark"),
        (40.0, 32.0, 1, "clipped_or_dark"),
        (-1.0, 0.0, 2, "out_of_bounds"),
        (64.0, 0.0, 2, "out_of_bounds"),
        (0.0, 64.5, 2, "out_of_bounds"),
        (1.0, 1.0, 0, "radius"),
        (1.0, 1.0, 9, "radius"),
    ] {
        let err = pick(&webview, x, y, radius).unwrap_err();
        assert_eq!(err["code"], "E_INVALID_ARG", "{err}");
        assert_eq!(err["params"]["path"], "wb_pick");
        assert_eq!(err["params"]["reason"], reason, "({x}, {y}, {radius})");
    }
}

// TC-INT-TONE-001: a window with some clipped pixels is still usable; they are left out.
#[test]
fn tc_int_tone_001_clipped_pixels_are_skipped() {
    let (_app, webview) = webview(Some(frame()));
    let out = pick(&webview, 12.0, 32.0, 1).unwrap();
    let valid = out["validFraction"].as_f64().unwrap();
    assert!((valid - 2.0 / 3.0).abs() < 1e-6, "{valid}");
    assert!((int(&out["patch"]["wb"]["temp_k"]) - 3200).abs() <= 50);
}

// TC-INT-TONE-001
#[test]
fn tc_int_tone_001_out_of_range_is_clamped() {
    let (_app, webview) = webview(Some(frame()));
    let out = pick(&webview, 56.0, 32.0, 2).unwrap();
    assert_eq!(out["clamped"], true);
    let wb = &out["patch"]["wb"];
    assert!((2000..=50000).contains(&int(&wb["temp_k"])), "{wb}");
    assert!((-150..=150).contains(&int(&wb["tint"])), "{wb}");
}

#[test]
fn info_reports_as_shot_and_auto() {
    let (_app, view) = webview(Some(frame()));
    let out = call(&view, "dev_wb_info", json!({"sessionId": "s1"})).unwrap();
    assert_eq!(out["asShotValid"], true);
    assert!((int(&out["asShot"]["tempK"]) - 4300).abs() <= 1, "{out}");
    assert!((int(&out["asShot"]["tint"]) + 5).abs() <= 1, "{out}");
    assert_eq!(out["auto"], Value::Null);

    let custom = Wb {
        mode: WbMode::Custom,
        temp_k: 3800,
        tint: 7,
    };
    let mut f = frame();
    f.as_shot = None;
    f.auto = Some(wb::resolve(&custom, None, &camera(), None));
    let (_app, view) = webview(Some(f));
    let out = call(&view, "dev_wb_info", json!({"sessionId": "s1"})).unwrap();
    assert_eq!(out["asShotValid"], false);
    assert_eq!(out["auto"], json!({"tempK": 3800, "tint": 7}));
}

#[test]
fn unknown_session_and_missing_frame() {
    let (_app, view) = webview(None);
    for cmd in ["dev_wb_info", "dev_wb_pick"] {
        for (session, code) in [("s1", "E_INVALID_STATE"), ("nope", "E_NOT_FOUND")] {
            let body = json!({"sessionId": session, "x": 1.0, "y": 1.0, "radius": 2});
            assert_eq!(call(&view, cmd, body).unwrap_err()["code"], code, "{cmd}");
        }
    }
}
