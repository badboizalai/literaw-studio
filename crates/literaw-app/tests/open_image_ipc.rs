//! T-P11-20: real LibRaw DNG decode and CPU Develop over Tauri's mock webview.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::{commands, frames, lens_db::LensDbHandle};
use literaw_color::primaries::REC2020;
use literaw_core::graph::{CacheBudget, MemoryNodeCache, NodeCache};
use literaw_gpu::adapters::Api;
use literaw_gpu::develop::{DevelopGpu, DevelopHost, GpuChoice};
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_io::sidecar::SidecarWriter;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{Emitter, Listener, Manager, WebviewWindow, WebviewWindowBuilder};

const WAIT: Duration = Duration::from_secs(10);

/// A 64×48 Bayer DNG with a colour matrix, held upright (EXIF 6).
fn raw() -> Vec<u8> {
    let cm = (REC2020.xyz_to_rgb().unwrap().as_flattened().iter())
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    let mut dng = fixture::dng_tagged(6, &[], vec![(50721, 10, 9, cm)]);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    let strip = (dng[10..].chunks_exact(12).take(count))
        .find(|field| field[..2] == 273u16.to_le_bytes())
        .map(|field| u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for (i, pixel) in dng[strip..strip + 64 * 48 * 2]
        .chunks_exact_mut(2)
        .enumerate()
    {
        let level = 4000 + (i % 64 / 2 * 13 + i / 64 / 2 * 17) % 8000;
        pixel.copy_from_slice(&u16::try_from(level).unwrap().to_le_bytes());
    }
    dng
}

struct Silent;
impl LibrarySink for Silent {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

struct Fixture {
    _dir: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
    cache: Arc<MemoryNodeCache>,
    view: WebviewWindow<MockRuntime>,
    raw_id: String,
    broken_id: String,
    frames: Receiver<Value>,
    bytes: Receiver<Vec<u8>>,
    errors: Receiver<Value>,
    degraded: Receiver<Value>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_gpu(DevelopHost::default())
    }

    fn with_gpu(gpu: DevelopHost) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("index.db"), Arc::new(Silent)).unwrap();
        let index = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            library.open_path(&file).unwrap().image_id.unwrap()
        };
        let raw_id = index("test.dng", &raw());
        let broken_id = index("broken.dng", b"broken");
        literaw_io::library::scan_folder(&library.index(), dir.path(), false).unwrap();
        let (bytes_tx, bytes) = mpsc::channel();
        let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        }));
        let app = mock_builder()
            .manage(library)
            .manage(SessionRegistry::default())
            .manage(Arc::new(SidecarWriter::start()))
            .manage(LensDbHandle::start(Vec::new()))
            .channel_interceptor(move |_, _, _, body| {
                if let InvokeResponseBody::Raw(bytes) = body {
                    bytes_tx.send(bytes.clone()).unwrap();
                }
                true
            })
            .invoke_handler(tauri::generate_handler![
                commands::dev_open_image,
                commands::dev_close_image,
                commands::dev_set_viewport,
                commands::dev_frame_consumed,
                commands::dev_set_params,
                literaw_app::develop::color_sample_commands::dev_color_sample,
                literaw_app::develop::wb_commands::dev_wb_info,
                literaw_app::develop::auto_commands::dev_auto_tone,
            ])
            .build(mock_context(tauri::test::noop_assets()))
            .unwrap();
        // The mock app does not run `setup`.
        tauri_specta::Builder::<MockRuntime>::new()
            .events(literaw_app::ipc::events())
            .mount_events(&app)
            .unwrap();
        frames::mount_preview_with_gpu(app.handle(), cache.clone(), gpu);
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
        let (error_tx, errors) = mpsc::channel();
        app.listen("dev://open-failed", move |e| {
            error_tx
                .send(serde_json::from_str(e.payload()).unwrap())
                .unwrap();
        });
        let (degraded_tx, degraded) = mpsc::channel();
        app.listen("dev://degraded", move |e| {
            degraded_tx
                .send(serde_json::from_str(e.payload()).unwrap())
                .unwrap();
        });
        Self {
            _dir: dir,
            app,
            cache,
            view,
            raw_id,
            broken_id,
            frames,
            bytes,
            errors,
            degraded,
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

    fn open(&self, image_id: &str) -> Value {
        self.invoke(
            "dev_open_image",
            json!({"imageId": image_id, "channel": "__CHANNEL__:42"}),
        )
        .unwrap()
    }

    fn close(&self, session: &Value) {
        self.invoke("dev_close_image", json!({"sessionId": session}))
            .unwrap();
    }

    fn next(&self, session: &Value) -> (Value, Vec<u8>) {
        // A Rust listener gets an event that met another one only at the next event with a
        // listener; the webview does not have this delay.
        let deadline = Instant::now() + WAIT;
        let event = loop {
            match self.frames.recv_timeout(Duration::from_millis(50)) {
                Ok(event) => break event,
                Err(_) => assert!(Instant::now() < deadline, "no frame"),
            }
            self.view.emit("test://flush", ()).unwrap();
        };
        assert_eq!(&event["sessionId"], session);
        let bytes = self.bytes.recv_timeout(WAIT).unwrap();
        let u32_at = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        assert_eq!(u32_at(0), 0x4c52_5046);
        assert_eq!(json!(u32_at(4)), event["w"]);
        assert_eq!(json!(u32_at(8)), event["h"]);
        let stride = u32_at(12);
        assert_eq!(stride, u32_at(4) * 4);
        assert_eq!(bytes[16..18], [1, 0]);
        assert_eq!(bytes[18] & 1 != 0, event["final"].as_bool().unwrap());
        assert_eq!(json!(u32_at(20)), event["gen"]);
        assert_eq!(
            u64::from_le_bytes(bytes[24..32].try_into().unwrap()),
            event["version"].as_u64().unwrap()
        );
        assert_eq!(bytes.len(), 32 + (stride * u32_at(8)) as usize);
        (event, bytes[32..].to_vec())
    }

    fn ack(&self, event: &Value) {
        self.invoke(
            "dev_frame_consumed",
            json!({"sessionId": event["sessionId"], "generation": event["gen"]}),
        )
        .unwrap();
    }

    fn first_final(&self, session: &Value) -> (Value, Vec<u8>) {
        let (l3, _) = self.next(session);
        assert_eq!(l3["level"], 3);
        assert_eq!(l3["final"], false);
        self.ack(&l3);
        let (l2, pixels) = self.next(session);
        assert_eq!(l2["level"], 2);
        assert_eq!(l2["final"], true);
        assert!(l2["gen"].as_u64().unwrap() > l3["gen"].as_u64().unwrap());
        self.ack(&l2);
        (l2, pixels)
    }
}

// TC-INT-PYR-001, TC-INT-PYR-010
#[test]
fn indexed_dng_streams_l3_then_final_l2_and_feeds_sampling() {
    let fx = Fixture::new();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    assert!(
        opened["previewInit"]["embeddedJpegUrl"]
            .as_str()
            .unwrap()
            .contains(&fx.raw_id)
    );
    let (l2, pixels) = fx.first_final(session);
    // The library has not read the EXIF orientation yet; the frame is upright all the same.
    assert_eq!((&l2["w"], &l2["h"]), (&json!(12), &json!(16)));
    assert_eq!(opened["meta"]["orientation"], 6);
    assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
    assert!(pixels.chunks_exact(4).any(|p| p[..3] != [0; 3]));
    assert!(
        fx.invoke(
            "dev_color_sample",
            json!({"sessionId": session, "x": 0.5, "y": 0.5, "radius": 1})
        )
        .is_ok()
    );
    assert!(
        fx.invoke("dev_wb_info", json!({"sessionId": session}))
            .is_ok()
    );
    assert!(
        fx.invoke("dev_auto_tone", json!({"sessionId": session}))
            .is_ok()
    );
    fx.close(session);
}

// TC-INT-PYR-001, TC-INT-PYR-010
#[test]
fn params_and_viewport_schedule_new_pixels_with_bounded_pending_delivery() {
    let fx = Fixture::new();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (l3, _) = fx.next(session);
    assert!(fx.frames.recv_timeout(Duration::from_millis(200)).is_err());
    assert!(fx.bytes.try_recv().is_err());
    fx.ack(&l3);
    let (l2, before) = fx.next(session);
    assert_eq!(l2["final"], true);
    fx.ack(&l2);
    let update = fx
        .invoke(
            "dev_set_params",
            json!({
                "sessionId": session, "patch": {"exposure": {"ev": 1.0}}
            }),
        )
        .unwrap();
    let (after, pixels) = fx.next(session);
    assert_eq!(after["version"], update["paramsVersion"]);
    assert!(after["gen"].as_u64().unwrap() > l2["gen"].as_u64().unwrap());
    fx.ack(&after);
    let pixels = if after["final"] == true {
        pixels
    } else {
        let (settled, pixels) = fx.next(session);
        assert_eq!(settled["version"], update["paramsVersion"]);
        assert_eq!(settled["final"], true);
        fx.ack(&settled);
        pixels
    };
    assert_eq!(pixels.len(), before.len());
    assert_ne!(pixels, before);
    fx.invoke(
        "dev_set_viewport",
        json!({
            "sessionId": session, "x": 0, "y": 0, "w": 16, "h": 16, "zoom": 0.5,
            "canvasPx": {"w": 8, "h": 8}, "quality": "settled"
        }),
    )
    .unwrap();
    let (zoom, _) = fx.next(session);
    assert_eq!(zoom["level"], 1);
    assert_eq!(zoom["final"], true);
    fx.ack(&zoom);
    fx.close(session);
}

// TC-INT-PYR-001
#[test]
fn corrupt_dng_emits_one_sanitized_error_and_another_image_can_open() {
    let fx = Fixture::new();
    let broken = fx.open(&fx.broken_id);
    let error = fx.errors.recv_timeout(WAIT).unwrap();
    assert_eq!(error["sessionId"], broken["sessionId"]);
    assert!(
        error["error"]["code"]
            .as_str()
            .unwrap()
            .starts_with("E_DECODE_")
    );
    assert!(error["error"]["detail"].is_null());
    fx.close(&broken["sessionId"]);
    let good = fx.open(&fx.raw_id);
    fx.first_final(&good["sessionId"]);
    assert!(fx.errors.try_recv().is_err());
    fx.close(&good["sessionId"]);
}

// TC-INT-PYR-001
#[test]
fn close_while_loading_cancels_the_worker_even_with_a_session_reference() {
    let fx = Fixture::new();
    let (entered_tx, entered) = mpsc::channel();
    let (resume, resume_rx) = mpsc::channel();
    let resume_rx = std::sync::Mutex::new(resume_rx);
    let listener = fx.app.listen("dev://render-state", move |event| {
        let payload: Value = serde_json::from_str(event.payload()).unwrap();
        if payload["state"] == "loading" {
            entered_tx.send(payload).unwrap();
            resume_rx.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
    });
    let opened = fx.open(&fx.raw_id);
    assert_eq!(
        entered.recv_timeout(WAIT).unwrap()["sessionId"],
        opened["sessionId"]
    );
    let id = opened["sessionId"].as_str().unwrap();
    let sessions = fx.app.state::<SessionRegistry>();
    let held = sessions.get(id).unwrap();
    fx.close(&opened["sessionId"]);
    assert!(sessions.get(id).is_err());
    resume.send(()).unwrap();
    fx.app.unlisten(listener);
    // Only the render thread holds a `Weak`: none left means the thread has ended.
    let deadline = Instant::now() + WAIT;
    while Arc::weak_count(&held) > 0 {
        assert!(Instant::now() < deadline, "render thread still runs");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fx.frames.try_recv().is_err());
    assert!(fx.errors.try_recv().is_err());
}

// TC-INT-PYR-010
#[test]
fn a_slow_ui_gets_only_the_newest_frame_and_sampling_follows_the_edit() {
    let fx = Fixture::new();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (l2, _) = fx.first_final(session);
    let lightness = || {
        let args = json!({"sessionId": session, "x": 24.0, "y": 32.0, "radius": 1});
        fx.invoke("dev_color_sample", args).unwrap()["oklch"][0]
            .as_f64()
            .unwrap()
    };
    let before = lightness();
    let set = |ev: f64| {
        let patch = json!({"sessionId": session, "patch": {"exposure": {"ev": ev}}});
        fx.invoke("dev_set_params", patch).unwrap()["paramsVersion"].clone()
    };
    set(0.5);
    let (held, _) = fx.next(session);
    assert!(held["gen"].as_u64() > l2["gen"].as_u64());
    let mut last = json!(0);
    for ev in [0.6, 0.7, 1.0] {
        last = set(ev);
        // Each of these is rendered while the UI still holds the first frame.
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(fx.frames.try_recv().is_err());
    assert!(lightness() > before, "the sample shows the edit");
    fx.ack(&held);
    loop {
        let (newest, _) = fx.next(session);
        assert_eq!(newest["version"], last, "older frames are skipped");
        fx.ack(&newest);
        // On a slow machine the settled frame comes after the interactive one.
        if newest["final"] == true {
            break;
        }
    }
    assert!(fx.frames.recv_timeout(Duration::from_millis(200)).is_err());
    fx.close(session);
}

// TC-INT-PYR-010: Tauri drops an event into a list nobody reads when another thread emits at the
// same moment; a lost answer would stop the preview for good.
#[test]
fn frames_keep_coming_while_other_threads_emit_events() {
    let fx = Fixture::new();
    let stop = Arc::new(AtomicBool::new(false));
    let noise: Vec<_> = (0..2)
        .map(|_| {
            let (app, stop) = (fx.app.handle().clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    app.emit("test://noise", ()).unwrap();
                }
            })
        })
        .collect();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let mut frames = 0;
    for step in 0..20 {
        if step > 0 {
            let patch = json!({"exposure": {"ev": f64::from(step) / 10.0}});
            let args = json!({"sessionId": session, "patch": patch});
            fx.invoke("dev_set_params", args).unwrap();
        }
        // Only the channel is read: the events of the frames can be late here too.
        loop {
            let bytes = fx.bytes.recv_timeout(WAIT);
            let Ok(bytes) = bytes else {
                stop.store(true, Ordering::Relaxed);
                panic!("no frame after {frames} frames");
            };
            frames += 1;
            let generation = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
            let version = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
            fx.ack(&json!({"sessionId": session, "gen": generation}));
            if bytes[18] & 1 != 0 && version == u64::try_from(step).unwrap() {
                break;
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    for thread in noise {
        thread.join().unwrap();
    }
    fx.close(session);
}

// TC-INT-PYR-001
#[test]
fn opening_again_closes_the_earlier_session_keeps_its_edits_and_frees_its_memory() {
    let fx = Fixture::new();
    let first = fx.open(&fx.raw_id);
    fx.first_final(&first["sessionId"]);
    let patch = json!({"sessionId": first["sessionId"], "patch": {"exposure": {"ev": 1.0}}});
    fx.invoke("dev_set_params", patch).unwrap();

    let second = fx.open(&fx.raw_id);
    assert_ne!(first["sessionId"], second["sessionId"]);
    assert_eq!(second["params"]["exposure"]["ev"], 1.0);
    assert_eq!(second["history"]["count"], 1);
    let args = json!({"sessionId": first["sessionId"]});
    assert_eq!(
        fx.invoke("dev_close_image", args).unwrap_err()["code"],
        "E_NOT_FOUND"
    );

    fx.close(&second["sessionId"]);
    let deadline = Instant::now() + WAIT;
    while fx.cache.stats().cpu_bytes > 0 {
        assert!(Instant::now() < deadline, "cache entries left after close");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn unknown_images_and_bad_viewports_are_refused() {
    let fx = Fixture::new();
    let code = |cmd, args| fx.invoke(cmd, args).unwrap_err()["code"].clone();
    let open = json!({"imageId": "nope", "channel": "__CHANNEL__:42"});
    assert_eq!(code("dev_open_image", open), "E_NOT_FOUND");
    let opened = fx.open(&fx.raw_id);
    let view = |zoom: f64, w: u32| {
        json!({
            "sessionId": opened["sessionId"], "x": 0, "y": 0, "w": w, "h": 16, "zoom": zoom,
            "canvasPx": {"w": 8, "h": 8}, "quality": "interactive"
        })
    };
    for bad in [view(0.0, 16), view(-1.0, 16), view(0.5, 0)] {
        assert_eq!(code("dev_set_viewport", bad), "E_INVALID_ARG");
    }
    fx.close(&opened["sessionId"]);
}

// TC-INT-PYR-001
#[test]
fn a_viewport_set_during_the_decode_is_rendered_after_the_final_frame() {
    let fx = Fixture::new();
    let (resume, resume_rx) = mpsc::channel::<()>();
    let resume_rx = std::sync::Mutex::new(resume_rx);
    fx.app.listen("dev://render-state", move |event| {
        if event.payload().contains("loading") {
            let _ = resume_rx.lock().unwrap().recv_timeout(WAIT);
        }
    });
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    fx.invoke(
        "dev_set_viewport",
        json!({
            "sessionId": session, "x": 0, "y": 0, "w": 48, "h": 64, "zoom": 0.5,
            "canvasPx": {"w": 24, "h": 32}, "quality": "settled"
        }),
    )
    .unwrap();
    resume.send(()).unwrap();
    fx.first_final(session);
    let (view, _) = fx.next(session);
    assert_eq!((&view["level"], &view["final"]), (&json!(1), &json!(true)));
    fx.close(session);
}

// TC-INT-PIPE-005, TC-INT-PIPE-014: real GPU chain renders frames and populates sampling taps,
// then losing the GPU mid-flight emits `dev://degraded` and falls back to CPU seamlessly.
#[test]
fn gpu_preview_renders_and_falls_back_to_cpu_after_device_loss() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) =
        rt.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("SKIP gpu_preview_renders_and_falls_back_to_cpu_after_device_loss: no adapter");
        return;
    };
    let (device, queue) = rt
        .block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("open-image-ipc-gpu"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .unwrap();
    let choice = GpuChoice {
        adapter: "auto".into(),
        backend: Api::Dx12,
    };
    let host = DevelopHost::with_ready(choice.clone(), DevelopGpu::new(device.clone(), queue));
    let fx = Fixture::with_gpu(host);

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (l2, before) = fx.first_final(session);
    assert_eq!((&l2["w"], &l2["h"]), (&json!(12), &json!(16)));
    assert!(
        fx.invoke(
            "dev_color_sample",
            json!({"sessionId": session, "x": 0.5, "y": 0.5, "radius": 1})
        )
        .is_ok()
    );
    assert!(
        fx.invoke("dev_auto_tone", json!({"sessionId": session}))
            .is_ok()
    );

    // Destroy the GPU device mid-flight and push a new edit.
    device.destroy();
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"exposure": {"ev": 1.0}}}),
        )
        .unwrap();
    let after_pixels = loop {
        let (frame, pixels) = fx.next(session);
        fx.ack(&frame);
        if frame["version"] == update["paramsVersion"] && frame["final"] == true {
            break pixels;
        }
    };
    assert_eq!(after_pixels.len(), before.len());
    assert_ne!(after_pixels, before, "CPU fallback must render the edit");

    // Flush Rust listener queue to pick up the `dev://degraded` event.
    let deadline = Instant::now() + WAIT;
    let degraded = loop {
        match fx.degraded.recv_timeout(Duration::from_millis(50)) {
            Ok(ev) => break ev,
            Err(_) => assert!(Instant::now() < deadline, "expected dev://degraded"),
        }
        fx.view.emit("test://flush", ()).unwrap();
    };
    assert_eq!(degraded["sessionId"], *session);
    assert!(
        matches!(
            degraded["reason"].as_str(),
            Some("gpu_lost" | "cpu_fallback")
        ),
        "unexpected degrade reason: {degraded}"
    );
    fx.close(session);
}
