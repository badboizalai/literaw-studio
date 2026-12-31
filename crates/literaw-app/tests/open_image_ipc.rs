//! T-P11-20: real LibRaw DNG decode and CPU Develop over Tauri's mock webview.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;

use std::io::BufReader;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use literaw_app::export::develop::mount_export;
use literaw_app::ipc::jobs::{JobEvent, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::session::{commands, frames, lens_db::LensDbHandle};
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D65_XY, REC2020, SRGB, mat_vec};
use literaw_color::transfer::Transfer;
use literaw_core::graph::{CacheBudget, MemoryNodeCache, NodeCache};
use literaw_core::settings::SettingsStore;
use literaw_gpu::adapters::Api;
use literaw_gpu::develop::{DevelopGpu, DevelopHost, GpuChoice};
use literaw_gpu::nodes::demosaic::wgpu;
use literaw_io::sidecar::{SIDECAR_SCHEMA_VERSION, SidecarWriter, sidecar_path};
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context};
use tauri::webview::InvokeRequest;
use tauri::{Emitter, Listener, Manager, WebviewWindow, WebviewWindowBuilder};

const WAIT: Duration = Duration::from_secs(10);

/// A 64×48 Bayer DNG with a colour matrix, held upright (EXIF 6).
fn raw() -> Vec<u8> {
    raw_sized(64, 48)
}

/// [`raw`] with another size.
fn raw_sized(width: u32, height: u32) -> Vec<u8> {
    let cm = (REC2020.xyz_to_rgb().unwrap().as_flattened().iter())
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    let mut dng = fixture::dng_tagged(6, &[], vec![(50721, 10, 9, cm)]);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    let mut strip = 0;
    for field in dng[10..].chunks_exact_mut(12).take(count) {
        let value = match u16::from_le_bytes([field[0], field[1]]) {
            256 => width,
            257 | 278 => height,
            279 => width * height * 2,
            273 => {
                strip = u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize;
                continue;
            }
            _ => continue,
        };
        field[8..12].copy_from_slice(&value.to_le_bytes());
    }
    dng.truncate(strip);
    for y in 0..height {
        for x in 0..width {
            let level = 4000 + (x / 2 * 13 + y / 2 * 17) % 8000;
            dng.extend_from_slice(&u16::try_from(level).unwrap().to_le_bytes());
        }
    }
    dng
}

struct Silent;
impl LibrarySink for Silent {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
}

struct ExportEvents(mpsc::Sender<JobEvent>);

impl literaw_app::ipc::jobs::JobEventSink for ExportEvents {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
    cache: Arc<MemoryNodeCache>,
    view: WebviewWindow<MockRuntime>,
    raw_id: String,
    broken_id: String,
    frames: Receiver<Value>,
    bytes: Receiver<Vec<u8>>,
    errors: Receiver<Value>,
    degraded: Receiver<Value>,
    export_events: Receiver<JobEvent>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_gpu(DevelopHost::default())
    }

    fn with_gpu(gpu: DevelopHost) -> Self {
        Self::with_raw(gpu, &raw())
    }

    fn with_raw(gpu: DevelopHost, raw: &[u8]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::open(dir.path().join("index.db"), Arc::new(Silent)).unwrap();
        let index = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            library.open_path(&file).unwrap().image_id.unwrap()
        };
        let raw_id = index("test.dng", raw);
        let broken_id = index("broken.dng", b"broken");
        literaw_io::library::scan_folder(&library.index(), dir.path(), false).unwrap();
        let (bytes_tx, bytes) = mpsc::channel();
        let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes: 64 << 20,
        }));
        let (export_tx, export_events) = mpsc::channel();
        let app = mock_builder()
            .manage(JobRegistry::with_sink(Arc::new(ExportEvents(export_tx))))
            .manage(Arc::new(SettingsStore::load(
                dir.path().join("settings.json"),
            )))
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
                literaw_app::ipc::commands::exp_start,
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
        mount_export(app.handle());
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
            dir,
            app,
            cache,
            view,
            raw_id,
            broken_id,
            frames,
            bytes,
            errors,
            degraded,
            export_events,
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

    fn export(&self, folder: &str) -> Value {
        let out = self.dir.path().join(folder);
        let started = self
            .invoke(
                "exp_start",
                json!({
                    "imageIds": [self.raw_id],
                    "settings": {
                        "format": {"kind": "png", "bits": "8"}, "colorSpace": "srgb",
                        "destination": {"kind": "folder", "path": out}
                    }
                }),
            )
            .unwrap();
        loop {
            match self.export_events.recv_timeout(WAIT).unwrap() {
                JobEvent::Done(event) if event.job_id.0 == started["jobId"] => {
                    return event.summary;
                }
                JobEvent::Failed(event) => panic!("{event:?}"),
                _ => {}
            }
        }
    }

    fn write_heal_sidecar(&self, ops: Value, params: Value) {
        let raw = self.dir.path().join("test.dng");
        let doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "test.dng", "size": std::fs::metadata(&raw).unwrap().len(),
                "fast_hash": literaw_core::raw::fast_hash_file(&raw).unwrap().0, "kind": "raw",
                "orientation": 6
            },
            "params": params, "heal": {"ops": ops}
        });
        std::fs::write(sidecar_path(&raw), doc.to_string()).unwrap();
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

fn compare_heal_roi(fx: &Fixture, folder: &str, frame: &Value, pixels: &[u8], roi: [usize; 4]) {
    let path = fx.dir.path().join(folder).join("test.png");
    let mut png = png::Decoder::new(BufReader::new(std::fs::File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut export = vec![0; png.output_buffer_size().unwrap()];
    let info = png.next_frame(&mut export).unwrap();
    assert_eq!(
        (info.width.div_ceil(4), info.height.div_ceil(4)),
        (
            u32::try_from(frame["w"].as_u64().unwrap()).unwrap(),
            u32::try_from(frame["h"].as_u64().unwrap()).unwrap()
        )
    );
    let (width, height) = (info.width as usize, info.height as usize);
    let to_linear =
        |pixel: &[u8]| [0, 1, 2].map(|c| Transfer::Srgb.decode(f64::from(pixel[c]) / 255.0));
    let xyz = SRGB.rgb_to_xyz().unwrap();
    let white = D65_XY.to_xyz().unwrap();
    let [x0, y0, w, h] = roi;
    let mut deltas = Vec::new();
    let mut lumas = Vec::new();
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            let rgba = ((y * width.div_ceil(4)) + x) * 4;
            let a = mat_vec(&xyz, to_linear(&pixels[rgba..rgba + 4]));
            let mut sum = [0.0; 3];
            for dy in 0..4 {
                for dx in 0..4 {
                    let sample =
                        ((4 * y + dy).min(height - 1) * width + (4 * x + dx).min(width - 1)) * 3;
                    for (total, value) in sum.iter_mut().zip(to_linear(&export[sample..sample + 3]))
                    {
                        *total += value / 16.0;
                    }
                }
            }
            let b = mat_vec(&xyz, sum);
            deltas.push(delta_e_2000(xyz_to_lab(a, white), xyz_to_lab(b, white)));
            lumas.push([a[1], b[1]]);
        }
    }
    deltas.sort_by(f64::total_cmp);
    let p95 = deltas[(deltas.len() * 95).div_ceil(100) - 1];
    let sum = |f: &dyn Fn([f64; 2]) -> f64| lumas.iter().copied().map(f).sum::<f64>();
    let n = f64::from(u32::try_from(lumas.len()).unwrap());
    let ma = sum(&|[a, _]| a) / n;
    let mb = sum(&|[_, b]| b) / n;
    let va = sum(&|[a, _]| (a - ma).powi(2)) / n;
    let vb = sum(&|[_, b]| (b - mb).powi(2)) / n;
    let cov = sum(&|[a, b]| (a - ma) * (b - mb)) / n;
    let ssim = ((2.0 * ma * mb + 0.0001) * (2.0 * cov + 0.0009))
        / ((ma * ma + mb * mb + 0.0001) * (va + vb + 0.0009));
    eprintln!("{folder} ROI {roi:?}: ΔE00 p95={p95:.4}, SSIM={ssim:.6}");
    assert!(p95 <= 1.0 && ssim >= 0.98);
}

// TC-INT-HEAL-002, TC-INT-HEAL-004, TC-INT-PIPE-010
#[test]
fn saved_heal_preview_matches_production_export_after_crop_and_wb() {
    let fx = Fixture::new();
    let op = |id: &str, mode: &str, c: [f64; 2], offset: [f64; 2]| {
        json!({
            "id": id, "mode": mode, "enabled": true, "feather": 30, "opacity": 1,
            "shape": {"kind": "spot", "c": c, "r": 0.105},
            "source": {"offset": offset, "picked": "manual"}
        })
    };
    let ops = json!([
        op(
            "01J00000000000000000000001",
            "clone",
            [0.5, 0.38],
            [-0.23, 0.32]
        ),
        op(
            "01J00000000000000000000002",
            "heal",
            [0.5, 0.51],
            [0.21, 0.18]
        )
    ]);
    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_heal_sidecar(json!([]), params.clone());
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    fx.write_heal_sidecar(ops.clone(), params);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (frame, edited_px) = fx.first_final(session);
    assert_ne!(
        edited_px, neutral_px,
        "saved ops must affect preview pixels"
    );
    fx.close(session);
    let summary = fx.export("edited");
    assert_eq!(summary["ok"], 1, "{summary}");
    compare_heal_roi(&fx, "edited", &frame, &edited_px, [4, 4, 5, 7]);

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (previous, _) = fx.first_final(session);
    let result = fx
        .invoke(
            "dev_set_params",
            json!({
                "sessionId": session,
                "patch": {
                    "geometry": {"crop": {"x": 0.0, "y": 0.125, "w": 1.0, "h": 0.75}},
                    "wb": {"mode": "custom", "temp_k": 5900, "tint": 4}
                }
            }),
        )
        .unwrap();
    let (frame, edited_px) = loop {
        let (frame, rgba) = fx.next(session);
        fx.ack(&frame);
        if frame["final"] == true && frame["version"] == result["paramsVersion"] {
            break (frame, rgba);
        }
    };
    assert!(frame["gen"].as_u64().unwrap() > previous["gen"].as_u64().unwrap());
    fx.close(session);
    let sidecar = std::fs::read_to_string(sidecar_path(&fx.dir.path().join("test.dng"))).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&sidecar).unwrap()["heal"]["ops"],
        ops
    );
    let summary = fx.export("crop-wb");
    assert_eq!(summary["ok"], 1, "{summary}");
    compare_heal_roi(&fx, "crop-wb", &frame, &edited_px, [4, 2, 5, 7]);
}

fn remove_op() -> Value {
    json!([{
        "id": "01J00000000000000000000003", "mode": "remove", "engine": "classic",
        "shape": {"kind": "spot", "c": [0.5, 0.5], "r": 0.1},
        "enabled": true, "feather": 30, "opacity": 1
    }])
}

// TC-INT-HEAL-004: the shipping configuration keeps the classic engine gated.
#[test]
fn saved_classic_remove_is_refused_by_default() {
    let fx = Fixture::new();
    fx.write_heal_sidecar(remove_op(), json!({}));
    let summary = fx.export("remove-gated");
    assert_eq!(
        summary["failed"],
        json!([{"imageId": fx.raw_id, "code": "E_INVALID_ARG"}])
    );
    assert!(!fx.dir.path().join("remove-gated/test.png").exists());
}

// TC-INT-HEAL-004, TC-INT-PIPE-010
#[test]
#[ignore = "run with literaw-retouch/patent-review-filters"]
fn saved_classic_remove_preview_matches_production_export() {
    // Big enough for the engine to find source patches at L3; a dark square is the object.
    let mut dng = raw_sized(512, 384);
    let strip = dng.len() - 512 * 384 * 2;
    for y in 172..212 {
        let row = strip + (y * 512 + 236) * 2;
        dng[row..row + 40 * 2]
            .as_chunks_mut::<2>()
            .0
            .fill(1500u16.to_le_bytes());
    }
    let fx = Fixture::with_raw(DevelopHost::default(), &dng);
    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_heal_sidecar(json!([]), params.clone());
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    fx.write_heal_sidecar(remove_op(), params);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (frame, edited_px) = fx.first_final(session);
    assert_ne!(edited_px, neutral_px);
    fx.close(session);
    let summary = fx.export("remove");
    assert_eq!(summary["ok"], 1, "{summary}");
    compare_heal_roi(&fx, "remove", &frame, &edited_px, [36, 52, 24, 24]);
}
