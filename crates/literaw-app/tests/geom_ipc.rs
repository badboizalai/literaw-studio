//! T-P10-19: `geom_rotate`, `geom_fit_crop` and `geom_set_uncropped` on an open session, with a
//! real DNG decode and CPU Develop over Tauri's mock webview.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use literaw_app::ipc::geom;
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::{commands, frames, history_commands, lens_db::LensDbHandle};
use literaw_color::primaries::REC2020;
use literaw_core::compare::SourceFrame;
use literaw_core::geom::GeomMap;
use literaw_core::graph::{CacheBudget, MemoryNodeCache};
use literaw_core::params::Geometry;
use literaw_io::sidecar::SidecarWriter;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{Emitter, Listener, WebviewWindow, WebviewWindowBuilder};

const WAIT: Duration = Duration::from_secs(10);

/// A 64×48 Bayer DNG with a colour matrix, held upright (EXIF 6): frame O is 48×64.
fn raw() -> Vec<u8> {
    let cm = (REC2020.xyz_to_rgb().unwrap().as_flattened().iter())
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    fixture::dng_tagged(6, &[], vec![(50721, 10, 9, cm)])
}

struct Silent;
impl LibrarySink for Silent {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

struct Fixture {
    _dir: tempfile::TempDir,
    _app: tauri::App<MockRuntime>,
    view: WebviewWindow<MockRuntime>,
    raw_id: String,
    frames: Receiver<Value>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("index.db"), Arc::new(Silent)).unwrap();
        let file = dir.path().join("test.dng");
        std::fs::write(&file, raw()).unwrap();
        let raw_id = library.open_path(&file).unwrap().image_id.unwrap();
        literaw_io::library::scan_folder(&library.index(), dir.path(), false).unwrap();
        let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        }));
        let app = mock_builder()
            .manage(library)
            .manage(SessionRegistry::default())
            .manage(Arc::new(SidecarWriter::start()))
            .manage(LensDbHandle::start(Vec::new()))
            .channel_interceptor(|_, _, _, _| true)
            .invoke_handler(tauri::generate_handler![
                commands::dev_open_image,
                commands::dev_close_image,
                commands::dev_frame_consumed,
                commands::dev_get_params,
                commands::dev_set_params,
                history_commands::dev_undo,
                geom::geom_rotate,
                geom::geom_fit_crop,
                geom::geom_set_uncropped,
            ])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        tauri_specta::Builder::<MockRuntime>::new()
            .events(literaw_app::ipc::events())
            .mount_events(&app)
            .unwrap();
        frames::mount_preview(app.handle(), cache);
        let view = WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        let (frame_tx, frames) = mpsc::channel();
        app.listen("dev://preview-frame", move |e| {
            frame_tx
                .send(serde_json::from_str(e.payload()).unwrap())
                .unwrap();
        });
        app.listen("test://flush", |_| {});
        Self {
            _dir: dir,
            _app: app,
            view,
            raw_id,
            frames,
        }
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        get_ipc_response(
            &self.view,
            InvokeRequest {
                cmd: cmd.to_owned(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|body| body.deserialize().unwrap())
    }

    fn open(&self) -> Value {
        let args = json!({"imageId": self.raw_id, "channel": "__CHANNEL__:42"});
        self.invoke("dev_open_image", args).unwrap()["sessionId"].clone()
    }

    /// Acknowledges frames until a final one of `version`, and returns its size.
    fn final_size(&self, session: &Value, version: u64, size: Option<(u64, u64)>) -> (u64, u64) {
        let deadline = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < deadline, "no final frame {size:?}");
            let Ok(event) = self.frames.recv_timeout(Duration::from_millis(50)) else {
                // A Rust listener may get an event only at the next one with a listener.
                self.view.emit("test://flush", ()).unwrap();
                continue;
            };
            self.invoke(
                "dev_frame_consumed",
                json!({"sessionId": session, "generation": event["gen"]}),
            )
            .unwrap();
            let got = (event["w"].as_u64().unwrap(), event["h"].as_u64().unwrap());
            if event["final"] == true
                && event["version"] == version
                && size.is_none_or(|s| s == got)
            {
                return got;
            }
        }
    }

    fn geometry(&self, session: &Value) -> Geometry {
        let params = self
            .invoke("dev_get_params", json!({"sessionId": session}))
            .unwrap();
        let sparse = &params["params"]["geometry"];
        if sparse.is_null() {
            Geometry::default()
        } else {
            serde_json::from_value(sparse.clone()).unwrap()
        }
    }

    fn set_crop(&self, session: &Value, crop: &Value) -> u64 {
        let patch = json!({"sessionId": session, "patch": {"geometry": {"crop": crop}}});
        self.invoke("dev_set_params", patch).unwrap()["paramsVersion"]
            .as_u64()
            .unwrap()
    }

    fn rotate(&self, session: &Value, delta: u16, flip_h: bool) -> Result<Value, Value> {
        let args = json!({"sessionId": session, "delta": delta, "flipH": flip_h, "flipV": false});
        self.invoke("geom_rotate", args)
    }
}

// TC-UNIT-GEO-001: four quarter turns restore the geometry; each turn is one undo step.
#[test]
fn rotate_is_one_undo_step_and_four_turns_restore_the_geometry() {
    let fx = Fixture::new();
    let session = fx.open();
    fx.final_size(&session, 0, None);
    fx.set_crop(
        &session,
        &json!({"x": 0.125, "y": 0.25, "w": 0.5, "h": 0.25}),
    );
    let start = fx.geometry(&session);
    let mut after = Vec::new();
    for _ in 0..4 {
        fx.rotate(&session, 90, false).unwrap();
        after.push(fx.geometry(&session));
    }
    assert_eq!(after[0].rotate, 90);
    assert_eq!((after[0].crop.w, after[0].crop.h), (0.25, 0.5));
    assert_eq!(after[3], start);
    // Back to back turns do not merge: every undo takes exactly one.
    for want in [&after[2], &after[1], &after[0], &start] {
        fx.invoke("dev_undo", json!({"sessionId": session}))
            .unwrap();
        assert_eq!(&fx.geometry(&session), want);
    }
    assert_eq!(
        fx.rotate(&session, 45, false).unwrap_err()["code"],
        "E_INVALID_ARG"
    );
    assert_eq!(
        fx.rotate(&json!("nope"), 90, false).unwrap_err()["code"],
        "E_NOT_FOUND"
    );
    fx.invoke("dev_close_image", json!({"sessionId": session}))
        .unwrap();
}

// TC-UNIT-GEO-003: the fitted crop never samples outside the image.
#[test]
fn fit_crop_stays_inside_the_image() {
    let fx = Fixture::new();
    let session = fx.open();
    fx.final_size(&session, 0, None);
    fx.set_crop(&session, &json!({"angle": 10.0}));
    let fit = |aspect: Value| {
        fx.invoke(
            "geom_fit_crop",
            json!({"sessionId": session, "aspect": aspect}),
        )
    };
    for aspect in [Value::Null, json!(1.0), json!(16.0 / 9.0)] {
        let crop = fit(aspect).unwrap();
        let mut geometry = fx.geometry(&session);
        #[allow(clippy::cast_possible_truncation)]
        let f = |key: &str| crop[key].as_f64().unwrap() as f32;
        (geometry.crop.x, geometry.crop.y) = (f("x"), f("y"));
        (geometry.crop.w, geometry.crop.h) = (f("w"), f("h"));
        assert!(geometry.crop.w < 1.0, "{crop}");
        let source = SourceFrame {
            size: (64, 48),
            exif: 6,
            focal_35mm: None,
        };
        let map = GeomMap::of_image(&geometry, &source, None);
        let (w, h) = (f64::from(map.out_size.0), f64::from(map.out_size.1));
        for corner in [
            [0.5, 0.5],
            [w - 0.5, 0.5],
            [0.5, h - 0.5],
            [w - 0.5, h - 0.5],
        ] {
            assert!(map.view_to_source(corner).is_some(), "{corner:?} of {crop}");
        }
    }
    assert_eq!(fit(json!(0.0)).unwrap_err()["code"], "E_INVALID_ARG");
    fx.invoke("dev_close_image", json!({"sessionId": session}))
        .unwrap();
}

// TC-UNIT-VIEW-013: with the Crop tool open the frame is frame P; the params keep the crop.
#[test]
fn uncropped_frames_show_frame_p_until_switched_off() {
    let fx = Fixture::new();
    let session = fx.open();
    let full = fx.final_size(&session, 0, None);
    let version = fx.set_crop(
        &session,
        &json!({"x": 0.25, "y": 0.25, "w": 0.5, "h": 0.5, "angle": 5.0}),
    );
    let cropped = fx.final_size(&session, version, None);
    assert!(cropped.0 < full.0 && cropped.1 < full.1);
    let uncropped = |on: bool| {
        let args = json!({"sessionId": session, "uncropped": on});
        fx.invoke("geom_set_uncropped", args).unwrap();
    };
    uncropped(true);
    fx.final_size(&session, version, Some(full));
    assert!((fx.geometry(&session).crop.w - 0.5).abs() < f32::EPSILON);
    // A turn while the tool is open stays uncropped.
    let turned = fx.rotate(&session, 90, false).unwrap()["paramsVersion"]
        .as_u64()
        .unwrap();
    fx.final_size(&session, turned, Some((full.1, full.0)));
    uncropped(false);
    fx.final_size(&session, turned, Some((cropped.1, cropped.0)));
    fx.invoke("dev_close_image", json!({"sessionId": session}))
        .unwrap();
}
