//! T-P11-20: real LibRaw DNG decode and CPU Develop over Tauri's mock webview.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../../literaw-raw/tests/common/mod.rs"]
mod fixture;
#[path = "open_image_ipc/speed.rs"]
mod speed;

use std::fs::{self, File};
use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use literaw_app::export::develop::mount_export;
use literaw_app::ipc::jobs::{JobEvent, JobRegistry};
use literaw_app::ipc::version::SessionRegistry;
use literaw_app::library::{LibChanged, LibScanProgress, Library, LibrarySink};
use literaw_app::profiles::commands::ProfilesDir;
use literaw_app::session::{commands, frames, lens_db::LensDbHandle};
use literaw_color::measure::{delta_e_2000, xyz_to_lab};
use literaw_color::primaries::{D50_XY, D65_XY, REC2020, SRGB, mat_mul, mat_vec};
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

#[tauri::command]
async fn mask_ai_generate(
    app: tauri::AppHandle<MockRuntime>,
    sessions: tauri::State<'_, SessionRegistry>,
    jobs: tauri::State<'_, JobRegistry>,
    session_id: String,
    task: literaw_app::ipc::mask_ai::MaskAiTask,
    options: Option<literaw_app::ipc::mask_ai::MaskAiOptions>,
) -> Result<literaw_app::ipc::mask_ai::MaskAiResult, literaw_app::ipc::error::IpcError> {
    literaw_app::ipc::mask_ai::mask_ai_generate_for(
        &app, &sessions, &jobs, session_id, task, options,
    )
    .await
}

#[tauri::command]
async fn ret_apply_auto(
    app: tauri::AppHandle<MockRuntime>,
    sessions: tauri::State<'_, SessionRegistry>,
    session_id: String,
    level: literaw_app::ipc::retouch_skin::SkinLevel,
    face_ids: Option<Vec<String>>,
    context_id: Option<String>,
) -> Result<literaw_app::ipc::retouch_skin::ApplyAutoResult, literaw_app::ipc::error::IpcError> {
    literaw_app::ipc::retouch_skin::ret_apply_auto_for(
        &app,
        &sessions,
        &session_id,
        level,
        face_ids.as_deref(),
        context_id.as_deref(),
        None,
    )
    .await
}

const WAIT: Duration = Duration::from_secs(10);

/// `ColorMatrix1` of a camera with the working primaries.
fn color_matrix() -> fixture::Entry {
    let cm = (REC2020.xyz_to_rgb().unwrap().as_flattened().iter())
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    (50721, 10, 9, cm)
}

/// A 64×48 Bayer DNG with a colour matrix, held upright (EXIF 6).
fn raw(vignette: bool) -> Vec<u8> {
    let mut tags = vec![color_matrix()];
    if vignette {
        tags.push((34665, 4, 1, vec![0; 4]));
        tags.push((50717, 4, 1, 65_535u32.to_le_bytes().to_vec()));
    }
    let mut dng = fixture::dng_tagged(6, &[], tags);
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
        let level = if vignette {
            // Uniform field attenuated by V = 1 - 0.4 r² with Rn = 40.
            let x = f64::from(u32::try_from(i % 64).unwrap()) - 31.5;
            let y = f64::from(u32::try_from(i / 64).unwrap()) - 23.5;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sample = (12_000.0 * (1.0 - 0.4 * (x * x + y * y) / 1600.0)).round() as u16;
            sample
        } else {
            u16::try_from(level).unwrap()
        };
        pixel.copy_from_slice(&level.to_le_bytes());
    }
    if vignette {
        let exif = dng[10..]
            .chunks_exact_mut(12)
            .take(count)
            .find(|field| field[..2] == 34665u16.to_le_bytes())
            .unwrap();
        let end = u32::try_from(strip + 64 * 48 * 2).unwrap();
        exif[8..12].copy_from_slice(&end.to_le_bytes());
        // EXIF SubIFD: FNumber = 4/1, fixed-lens match uses camera Make/Model.
        dng.extend_from_slice(&[1, 0]);
        dng.extend_from_slice(&33437u16.to_le_bytes());
        dng.extend_from_slice(&[5, 0, 1, 0, 0, 0]);
        dng.extend_from_slice(&(end + 18).to_le_bytes());
        dng.extend_from_slice(&[0; 4]);
        dng.extend_from_slice(&[4, 0, 0, 0, 1, 0, 0, 0]);
    }
    dng
}

const VIGNETTE_DB: &str = r#"<lensdatabase>
  <camera><maker>Literaw</maker><model>Synthetic</model><mount>fixed</mount><cropfactor>1</cropfactor></camera>
  <lens><maker>Literaw</maker><model>Fixture 35mm F4</model><mount>fixed</mount><cropfactor>1</cropfactor>
    <calibration><vignetting model="pa" focal="35" aperture="4" distance="10" k1="-0.4"/></calibration>
  </lens>
  <lens><maker>Literaw</maker><model>Half strength 35mm F4</model><mount>Other</mount><cropfactor>1</cropfactor>
    <calibration><vignetting model="pa" focal="35" aperture="4" distance="10" k1="-0.2"/></calibration>
  </lens>
</lensdatabase>"#;

struct ExportEvents(mpsc::Sender<JobEvent>);
impl literaw_app::ipc::jobs::JobEventSink for ExportEvents {
    fn emit(&self, event: JobEvent) {
        let _ = self.0.send(event);
    }
}

struct Silent;
impl LibrarySink for Silent {
    fn scan_progress(&self, _: LibScanProgress) {}
    fn changed(&self, _: LibChanged) {}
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
    exports: Receiver<JobEvent>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_gpu(DevelopHost::default())
    }

    fn with_gpu(gpu: DevelopHost) -> Self {
        Self::with_raw(gpu, false)
    }

    fn with_raw(gpu: DevelopHost, vignette: bool) -> Self {
        Self::with_image(gpu, vignette, &raw(vignette))
    }

    fn with_image(gpu: DevelopHost, vignette: bool, bytes: &[u8]) -> Self {
        Self::with_cache(gpu, vignette, bytes, 64 << 20)
    }

    fn with_cache(gpu: DevelopHost, vignette: bool, bytes: &[u8], cpu_bytes: u64) -> Self {
        Self::with_services(gpu, vignette, bytes, cpu_bytes, None)
    }

    #[allow(clippy::too_many_lines)]
    fn with_services(
        gpu: DevelopHost,
        vignette: bool,
        bytes: &[u8],
        cpu_bytes: u64,
        ai_policy: Option<literaw_ai::registry::Policy>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let lens_dirs = if vignette {
            fs::write(dir.path().join("fixture.xml"), VIGNETTE_DB).unwrap();
            vec![dir.path().to_path_buf()]
        } else {
            Vec::new()
        };
        let (export_tx, exports) = mpsc::channel();
        let library = Library::open(dir.path().join("index.db"), Arc::new(Silent)).unwrap();
        let index = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            library.open_path(&file).unwrap().image_id.unwrap()
        };
        let raw_id = index("test.dng", bytes);
        let broken_id = index("broken.dng", b"broken");
        literaw_io::library::scan_folder(&library.index(), dir.path(), false).unwrap();
        let (bytes_tx, bytes) = mpsc::channel();
        let cache = Arc::new(MemoryNodeCache::new(CacheBudget {
            gpu_bytes: 0,
            cpu_bytes,
        }));
        let app = mock_builder()
            .manage(library)
            .manage(SessionRegistry::default())
            .manage(Arc::new(SidecarWriter::start()))
            .manage(LensDbHandle::start(lens_dirs))
            .manage(Arc::new(SettingsStore::load(
                dir.path().join("settings.json"),
            )))
            .manage(JobRegistry::with_sink(Arc::new(ExportEvents(export_tx))))
            .manage(Arc::new(
                literaw_core::library::luts::LutLibrary::open(dir.path().join("luts")).unwrap(),
            ))
            .manage(ProfilesDir(dir.path().join("profiles")))
            .channel_interceptor(move |_, _, _, body| {
                if let InvokeResponseBody::Raw(bytes) = body {
                    bytes_tx.send(bytes.clone()).unwrap();
                }
                true
            })
            .invoke_handler(tauri::generate_handler![
                commands::dev_open_image,
                mask_ai_generate,
                literaw_app::ipc::retouch_faces::ret_analyze_faces,
                ret_apply_auto,
                commands::dev_close_image,
                commands::dev_set_viewport,
                commands::dev_frame_consumed,
                commands::dev_set_params,
                literaw_app::profiles::commands::dev_list_profiles,
                literaw_app::profiles::commands::profile_import_dcp,
                literaw_app::ipc::commands::exp_start,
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
        if let Some(policy) = ai_policy {
            let ai = literaw_app::ipc::ai::AiState::new(
                literaw_app::ipc::ai::AiConfig {
                    data_dir: dir.path().to_path_buf(),
                    bundled_dir: dir.path().join("models"),
                    policy,
                    base_url: "https://example.invalid".into(),
                    backoff: [Duration::ZERO; 3],
                },
                Arc::new(app.handle().clone()),
            )
            .unwrap();
            literaw_app::session::scene_masks::mount_scene_masks(
                app.handle(),
                &ai,
                dir.path(),
                dir.path().join("onnxruntime.dll"),
            )
            .unwrap();
        }
        frames::mount_preview_with_gpu(app.handle(), cache.clone(), gpu);
        mount_export(app.handle());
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
            exports,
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
        self.next_within(session, WAIT)
    }

    fn next_within(&self, session: &Value, wait: Duration) -> (Value, Vec<u8>) {
        // A Rust listener gets an event that met another one only at the next event with a
        // listener; the webview does not have this delay.
        let deadline = Instant::now() + wait;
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

    fn export_png(&self, folder: &str, session: Option<&Value>) -> Vec<u8> {
        let (size, pixels) = self.export_sized(folder, session);
        assert_eq!(size, (48, 64));
        pixels
    }

    fn export_sized(&self, folder: &str, session: Option<&Value>) -> ((u32, u32), Vec<u8>) {
        let out = self.dir.path().join(folder);
        let started = self
            .invoke(
                "exp_start",
                json!({
                    "sessionIds": session.map(|id| [id]),
                    "imageIds": session.is_none().then_some([&self.raw_id]),
                    "settings": {
                        "format": {"kind": "png", "bits": "8"}, "colorSpace": "srgb",
                        "sharpen": {"for": "none", "amount": "standard"},
                        "destination": {"kind": "folder", "path": out}
                    }
                }),
            )
            .unwrap();
        loop {
            match self.exports.recv_timeout(WAIT).unwrap() {
                JobEvent::Done(done) if done.job_id.0 == started["jobId"] => {
                    assert_eq!(done.summary["ok"], 1, "{}", done.summary);
                    break;
                }
                JobEvent::Failed(e) => panic!("vignette export failed: {e:?}"),
                _ => {}
            }
        }
        let mut reader =
            png::Decoder::new(BufReader::new(File::open(out.join("test.png")).unwrap()))
                .read_info()
                .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        pixels.truncate(info.buffer_size());
        ((info.width, info.height), pixels)
    }

    fn settled_version(&self, session: &Value, update: &Value) -> Vec<u8> {
        loop {
            let (frame, pixels) = self.next(session);
            self.ack(&frame);
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                return pixels;
            }
        }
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
                        "sharpen": {"for": "none", "amount": "standard"},
                        "destination": {"kind": "folder", "path": out}
                    }
                }),
            )
            .unwrap();
        loop {
            match self.exports.recv_timeout(WAIT).unwrap() {
                JobEvent::Done(event) if event.job_id.0 == started["jobId"] => {
                    return event.summary;
                }
                JobEvent::Failed(event) => panic!("{event:?}"),
                _ => {}
            }
        }
    }

    fn write_heal_sidecar(&self, ops: &Value, params: &Value) {
        self.write_sidecar(&json!({"params": params, "heal": {"ops": ops}}));
    }

    /// Writes the sidecar of the RAW with the sections of `edits`.
    fn write_sidecar(&self, edits: &Value) {
        let raw = self.dir.path().join("test.dng");
        let mut doc = json!({
            "schema_version": SIDECAR_SCHEMA_VERSION,
            "source": {
                "filename": "test.dng", "size": std::fs::metadata(&raw).unwrap().len(),
                "fast_hash": literaw_core::raw::fast_hash_file(&raw).unwrap().0, "kind": "raw",
                "orientation": 6
            }
        });
        for (section, value) in edits.as_object().unwrap() {
            doc[section] = value.clone();
        }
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

/// Each export opens its own Vulkan instance, and the Mesa loader can crash when several tests do
/// that at once: tests that export or open a GPU device take turns.
fn gpu_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn preview_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    static ADAPTER: OnceLock<Option<wgpu::Adapter>> = OnceLock::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let adapter = ADAPTER
        .get_or_init(|| {
            let instance =
                wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = rt
                .block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .ok()?;
            eprintln!("preview adapter: {:?}", adapter.get_info());
            Some(adapter)
        })
        .as_ref()?;
    Some(
        rt.block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("open-image-ipc-gpu"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .unwrap(),
    )
}

// TC-INT-PIPE-005, TC-INT-PIPE-014: real GPU chain renders frames and populates sampling taps,
// TC-UNIT-GEO-005, TC-GOLD-OPT-001: the GPU consumes the corrected RAW seed.
// Losing the GPU mid-flight emits `dev://degraded` and falls back to CPU seamlessly.
#[test]
fn gpu_preview_renders_and_falls_back_to_cpu_after_device_loss() {
    let _turn = gpu_turn();
    let Some((device, queue)) = preview_device() else {
        eprintln!("SKIP gpu_preview_renders_and_falls_back_to_cpu_after_device_loss: no adapter");
        return;
    };
    let choice = GpuChoice {
        adapter: "auto".into(),
        backend: Api::Dx12,
    };
    let host = DevelopHost::with_ready(choice.clone(), DevelopGpu::new(device.clone(), queue));
    let fx = Fixture::with_raw(host, true);

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (l2, before) = fx.first_final(session);
    assert_eq!((&l2["w"], &l2["h"]), (&json!(12), &json!(16)));
    assert!(before[0].abs_diff(before[(8 * 12 + 6) * 4]) <= 2);
    let update = fx
        .invoke(
            "dev_set_params",
            json!({
                "sessionId": session, "patch": {"lens": {"vignette": 50}}
            }),
        )
        .unwrap();
    let half = fx.settled_version(session, &update);
    assert!(half[0] + 2 < before[0], "GPU must upload the new seed");
    assert!(half[(8 * 12 + 6) * 4].abs_diff(before[(8 * 12 + 6) * 4]) <= 1);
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

    let export = fx.export_png("gpu-reference", Some(session));
    assert_preview_export_parity(&half, &export);

    // Destroy the GPU device mid-flight and push a new edit.
    device.destroy();
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"exposure": {"ev": 1.0}}}),
        )
        .unwrap();
    let after_pixels = fx.settled_version(session, &update);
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

// TC-INT-PIPE-014: a GPU that exists but does not open is reported, once, and the CPU renders.
#[test]
fn unopened_gpu_reports_cpu_fallback_once() {
    let fx = Fixture::with_gpu(DevelopHost::with_open_failure(GpuChoice {
        adapter: "auto".into(),
        backend: Api::Dx12,
    }));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    fx.first_final(session);
    fx.view.emit("test://flush", ()).unwrap();
    let event = fx.degraded.recv_timeout(WAIT).unwrap();
    assert_eq!(event["sessionId"], *session);
    assert_eq!(event["reason"], "cpu_fallback");
    assert!(fx.degraded.try_recv().is_err(), "one report per device");
    fx.close(session);
}

// TC-UNIT-GEO-005, TC-GOLD-OPT-001, TC-INT-PIPE-010: real DNG, automatic fixed-lens
// profile, settled L2 generations and real export over the same snapshot.
#[test]
fn default_raw_vignette_reaches_settled_preview_and_export() {
    let _turn = gpu_turn();
    let fx = Fixture::with_raw(DevelopHost::default(), true);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (initial_frame, corrected) = fx.first_final(session);
    let mut last_gen = initial_frame["gen"].as_u64().unwrap();
    let mut edit = |patch: Value| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        loop {
            let (frame, pixels) = fx.next(session);
            fx.ack(&frame);
            let generation = frame["gen"].as_u64().unwrap();
            assert!(generation > last_gen);
            last_gen = generation;
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                assert_eq!(frame["level"], 2);
                break pixels;
            }
        }
    };
    let off = edit(json!({"lens": {"enable": false}}));
    let center = (8 * 12 + 6) * 4;
    assert!(
        corrected[0] > off[0] + 5,
        "corner: {} vs {}",
        corrected[0],
        off[0]
    );
    assert!(corrected[center].abs_diff(off[center]) <= 1);
    assert!(corrected[0].abs_diff(corrected[center]) <= 2);
    let half = edit(json!({"lens": {"enable": true, "vignette": 50, "ca": false}}));
    assert!(off[0] < half[0] && half[0] < corrected[0]);
    assert_eq!(off, edit(json!({"lens": {"vignette": 0}})));
    assert_eq!(
        off,
        edit(json!({"lens": {"vignette": 100, "profile_id": "none"}}))
    );
    assert_eq!(
        off,
        edit(json!({"lens": {"profile_id": "lf:Literaw/Missing"}}))
    );
    let other = edit(json!({"lens": {"profile_id": "lf:Literaw/Half strength 35mm F4"}}));
    assert!(off[0] < other[0] && other[0] < corrected[0]);
    assert_eq!(
        corrected,
        edit(json!({"lens": {"profile_id": "auto", "ca": true}}))
    );

    let pixels = fx.export_png("default", Some(session));
    assert_preview_export_parity(&corrected, &pixels);

    let adjusted = edit(json!({"exposure": {"ev": 0.75}}));
    assert!(adjusted[0] > corrected[0]);
    let pixels = fx.export_png("session", Some(session));
    assert_preview_export_parity(&adjusted, &pixels);
    fx.close(session);
    assert_eq!(pixels, fx.export_png("sidecar", None));
}

fn assert_preview_export_parity(preview: &[u8], export: &[u8]) {
    assert_l2_parity("N02", preview, export);
}

fn assert_l2_parity(label: &str, preview: &[u8], export: &[u8]) {
    assert_l2_parity_of(label, 12, preview, export);
}

/// As [`assert_l2_parity`] for an L2 frame `width` px wide.
fn assert_l2_parity_of(label: &str, width: usize, preview: &[u8], export: &[u8]) {
    assert_eq!(export.len(), preview.len() / 4 * 16 * 3, "{label}");
    let to_linear = |code: u8| Transfer::Srgb.decode(f64::from(code) / 255.0);
    let d65_to_d50 = literaw_color::cat::bradford_xy(D65_XY, D50_XY).unwrap();
    let rgb_to_xyz = mat_mul(&d65_to_d50, &SRGB.rgb_to_xyz().unwrap());
    let white = D50_XY.to_xyz().unwrap();
    let to_lab = |rgb| xyz_to_lab(mat_vec(&rgb_to_xyz, rgb), white);
    let luma_of = |[r, g, b]: [f64; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let mut deltas = Vec::new();
    let mut luma = Vec::new();
    for (i, pixel) in preview.chunks_exact(4).enumerate() {
        let (x, y) = (i % width * 4, i / width * 4);
        let mut reduced = [0.0; 3];
        for dy in 0..4 {
            for dx in 0..4 {
                let start = ((y + dy) * width * 4 + x + dx) * 3;
                for (channel, code) in reduced.iter_mut().zip(&export[start..start + 3]) {
                    *channel += to_linear(*code) / 16.0;
                }
            }
        }
        let rgb = [pixel[0], pixel[1], pixel[2]];
        deltas.push(delta_e_2000(to_lab(rgb.map(to_linear)), to_lab(reduced)));
        luma.push((
            luma_of(rgb.map(|code| f64::from(code) / 255.0)),
            luma_of(reduced.map(|value| Transfer::Srgb.encode(value))),
        ));
    }
    let n = f64::from(u32::try_from(preview.len() / 4).unwrap());
    let (a, b) = luma
        .iter()
        .fold((0.0, 0.0), |(a, b), &(x, y)| (a + x / n, b + y / n));
    let (va, vb, cov) = luma.iter().fold((0.0, 0.0, 0.0), |(va, vb, cov), &(x, y)| {
        (
            va + (x - a).powi(2) / n,
            vb + (y - b).powi(2) / n,
            cov + (x - a) * (y - b) / n,
        )
    });
    let ssim = (2.0 * a * b + 0.0001) * (2.0 * cov + 0.0009)
        / ((a * a + b * b + 0.0001) * (va + vb + 0.0009));
    deltas.sort_by(f64::total_cmp);
    let p95 = deltas[(95 * deltas.len()).div_ceil(100) - 1];
    let mean = deltas.iter().sum::<f64>() / n;
    eprintln!("{label} preview/export: ΔE00 p95={p95:.4} mean={mean:.4}, SSIM={ssim:.5}");
    assert!(p95 <= 1.0 && mean <= 1.0 && ssim >= 0.98);
}

/// `dng` with its pixels replaced by a `width`×`height` ramp.
fn resized(mut dng: Vec<u8>, width: u32, height: u32) -> Vec<u8> {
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
    fx.write_heal_sidecar(&json!([]), &params);
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    fx.write_heal_sidecar(&ops, &params);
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
    fx.write_heal_sidecar(&remove_op(), &json!({}));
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
    let mut dng = resized(raw(false), 512, 384);
    let strip = dng.len() - 512 * 384 * 2;
    for y in 172..212 {
        let row = strip + (y * 512 + 236) * 2;
        dng[row..row + 40 * 2]
            .as_chunks_mut::<2>()
            .0
            .fill(1500u16.to_le_bytes());
    }
    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);
    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_heal_sidecar(&json!([]), &params);
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    fx.write_heal_sidecar(&remove_op(), &params);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (frame, edited_px) = fx.first_final(session);
    assert_ne!(edited_px, neutral_px);
    fx.close(session);
    let summary = fx.export("remove");
    assert_eq!(summary["ok"], 1, "{summary}");
    compare_heal_roi(&fx, "remove", &frame, &edited_px, [36, 52, 24, 24]);
}

// TC-UNIT-DET-002, TC-INT-PIPE-005, TC-INT-PIPE-010: noisy Bayer DNG through
// dev_open_image / dev_set_params and the production exp_start renderer.
#[test]
fn default_raw_denoise_reaches_settled_preview_and_export() {
    let _turn = gpu_turn();
    check_raw_denoise("N04N CPU", DevelopHost::default());
}

// TC-INT-PIPE-005, TC-INT-PIPE-010: the GPU preview consumes the denoised RAW level.
#[test]
fn default_raw_denoise_reaches_gpu_preview() {
    let _turn = gpu_turn();
    let Some((device, queue)) = preview_device() else {
        eprintln!("SKIP N04N GPU preview: no adapter");
        return;
    };
    let host = DevelopHost::with_ready(
        GpuChoice {
            adapter: "auto".into(),
            backend: Api::Dx12,
        },
        DevelopGpu::new(device, queue),
    );
    check_raw_denoise("N04N GPU", host);
}

fn check_raw_denoise(label: &str, host: DevelopHost) {
    let dng = noisy_raw();

    let fx = Fixture::with_image(host, false, &dng);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (initial, filtered) = fx.first_final(session);
    let mut last_gen = initial["gen"].as_u64().unwrap();
    let mut edit = |patch: Value| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        loop {
            let (frame, pixels) = fx.next(session);
            fx.ack(&frame);
            let generation = frame["gen"].as_u64().unwrap();
            assert!(generation > last_gen);
            last_gen = generation;
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                assert_eq!(frame["level"], 2);
                break pixels;
            }
        }
    };

    let chroma_energy = |pixels: &[u8], channels: usize| {
        let count = f64::from(u32::try_from(pixels.len() / channels).unwrap());
        (0..2)
            .map(|c| {
                let differences = pixels
                    .chunks_exact(channels)
                    .map(|p| f64::from(p[c]) - f64::from(p[c + 1]));
                let mean = differences.clone().sum::<f64>() / count;
                differences.map(|v| (v - mean).powi(2)).sum::<f64>() / count
            })
            .sum::<f64>()
    };

    let exported = fx.export_png("denoised", Some(session));
    let off = edit(json!({"denoise": {"chroma": 0}}));
    let export_off = fx.export_png("no-denoise", Some(session));
    let preview_ratio = chroma_energy(&filtered, 4) / chroma_energy(&off, 4);
    let export_ratio = chroma_energy(&exported, 3) / chroma_energy(&export_off, 3);
    eprintln!(
        "{label} chroma variance ratios: preview={preview_ratio:.5} export={export_ratio:.5}"
    );
    assert!(
        preview_ratio < 0.95,
        "N04N must reduce preview chroma noise"
    );
    assert!(export_ratio < 0.95, "N04N must reduce export chroma noise");
    assert_l2_parity(label, &filtered, &exported);

    assert_eq!(filtered, edit(json!({"denoise": {"chroma": 25}})));
    let strong = edit(json!({"denoise": {"luma": 75, "luma_detail": 0}, "exposure": {"ev": 0.5}}));
    let strong_export = fx.export_png("low-detail", Some(session));
    let retained = edit(json!({"denoise": {"luma_detail": 100}}));
    assert_ne!(strong, retained);
    let edited_export = fx.export_png("detail", Some(session));
    assert_ne!(strong_export, edited_export);
    assert_l2_parity(label, &retained, &edited_export);
    fx.close(session);
    assert_eq!(edited_export, fx.export_png("detail-sidecar", None));
}

fn noisy_raw() -> Vec<u8> {
    let mut dng = raw(false);
    let samples = dng.len() - 64 * 48 * 2;
    let mut rng = 123_u32;
    for (i, sample) in dng[samples..].chunks_exact_mut(2).enumerate() {
        rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let base = 10_000 + u16::try_from(i % 64 / 2 * 40).unwrap();
        let noisy = base + u16::try_from((rng >> 20) % 1400).unwrap();
        sample.copy_from_slice(&noisy.to_le_bytes());
    }
    dng
}

// TC-INT-DET-002, TC-INT-PIPE-010 (AC-P09-07, T-P09-16): AI denoise with no backend renders exactly
// like classic in both paths and reports `ai_unavailable` once per session.
#[test]
fn saved_ai_denoise_runs_classic_and_reports_once_per_session() {
    let _turn = gpu_turn();
    check_ai_denoise("N04N AI fallback CPU", DevelopHost::default());
}

// TC-INT-DET-002, TC-INT-PIPE-010: the GPU preview consumes the same classic fallback.
#[test]
fn saved_ai_denoise_matches_classic_on_gpu_preview() {
    let _turn = gpu_turn();
    let Some((device, queue)) = preview_device() else {
        eprintln!("SKIP N04N AI fallback GPU preview: no adapter");
        return;
    };
    let host = DevelopHost::with_ready(
        GpuChoice {
            adapter: "auto".into(),
            backend: Api::Dx12,
        },
        DevelopGpu::new(device, queue),
    );
    check_ai_denoise("N04N AI fallback GPU", host);
}

fn check_ai_denoise(label: &str, host: DevelopHost) {
    let fx = Fixture::with_image(host, false, &noisy_raw());
    let denoise = |mode: &str, luma, chroma| json!({"params": {"denoise": {"mode": mode, "luma": luma, "chroma": chroma, "ai_strength": 73}}});
    let events = || {
        // See `next`: an event that met another one arrives with the following one.
        let mut events = Vec::new();
        for _ in 0..4 {
            fx.view.emit("test://flush", ()).unwrap();
            while let Ok(event) = fx.degraded.recv_timeout(Duration::from_millis(100)) {
                events.push(event);
            }
        }
        events
    };
    let event = |id: &Value| json!({"sessionId": id, "reason": "ai_unavailable"});

    fx.write_sidecar(&denoise("classic", 0, 0));
    let neutral_export = fx.export_png("neutral", None);
    let opened = fx.open(&fx.raw_id);
    let (_, neutral) = fx.first_final(&opened["sessionId"]);
    fx.close(&opened["sessionId"]);

    fx.write_sidecar(&denoise("classic", 40, 50));
    let classic_export = fx.export_png("classic", None);
    let opened = fx.open(&fx.raw_id);
    let (_, classic) = fx.first_final(&opened["sessionId"]);
    fx.close(&opened["sessionId"]);
    assert_ne!(neutral, classic);
    assert_ne!(neutral_export, classic_export);
    assert_eq!(events(), Vec::<Value>::new());

    // The selected AI mode is unavailable even when its classic fallback is identity.
    fx.write_sidecar(&denoise("ai", 0, 0));
    let opened = fx.open(&fx.raw_id);
    let (_, ai_neutral) = fx.first_final(&opened["sessionId"]);
    assert_eq!(neutral, ai_neutral);
    assert_eq!(events(), vec![event(&opened["sessionId"])]);
    fx.close(&opened["sessionId"]);

    fx.write_sidecar(&denoise("ai", 40, 50));
    // No session: the export itself reports.
    assert_eq!(classic_export, fx.export_png("cold", None));
    assert_eq!(events(), vec![event(&json!(fx.raw_id))]);

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, ai) = fx.first_final(session);
    assert_eq!(classic, ai);
    let export = fx.export_png("session", Some(session));
    assert_eq!(classic_export, export);
    assert_l2_parity(label, &ai, &export);
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"exposure": {"ev": 0.5}}}),
        )
        .unwrap();
    let edited = fx.settled_version(session, &update);
    assert_ne!(edited, ai);
    let edited_export = fx.export_png("edited", Some(session));
    assert_l2_parity(&format!("{label} + exposure"), &edited, &edited_export);
    assert_eq!(events(), vec![event(session)]);
    fx.close(session);

    let saved = std::fs::read(sidecar_path(&fx.dir.path().join("test.dng"))).unwrap();
    let saved: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(
        saved["params"]["denoise"],
        denoise("ai", 40, 50)["params"]["denoise"]
    );
    assert_eq!(edited_export, fx.export_png("edited-sidecar", None));
}

// TC-INT-TONE-004, TC-INT-PIPE-010: a DNG with an object crossing the field,
// rendered through the final preview generation and the production PNG job.
#[test]
fn presence_reaches_settled_preview_and_export() {
    let _turn = gpu_turn();
    let mut dng = raw(false);
    let samples = dng.len() - 64 * 48 * 2;
    for (i, sample) in dng[samples..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % 64, i / 64);
        let object = if (16..48).contains(&x) && (12..36).contains(&y) {
            900
        } else {
            0
        };
        let value = u16::try_from(8000 + x * 45 + y * 25 - object).unwrap();
        sample.copy_from_slice(&value.to_le_bytes());
    }
    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (initial, _) = fx.first_final(session);
    let mut last_gen = initial["gen"].as_u64().unwrap();
    let mut edit = |patch| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        loop {
            let (frame, pixels) = fx.next(session);
            fx.ack(&frame);
            let generation = frame["gen"].as_u64().unwrap();
            assert!(generation > last_gen);
            last_gen = generation;
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                assert_eq!(frame["level"], 2);
                break pixels;
            }
        }
    };
    let neutral =
        edit(json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}, "tone": {"shadows": 30}}));
    let base = fx.export_png("tone-only", Some(session));
    let edited = edit(json!({"presence": {"dehaze": 25}}));
    let export = fx.export_png("dehaze", Some(session));
    assert_ne!(neutral, edited);
    assert_ne!(base, export);
    assert_l2_parity("N10 tone + dehaze", &edited, &export);

    let negative = edit(json!({"presence": {"dehaze": -25}}));
    let hazy = fx.export_png("haze", Some(session));
    assert_ne!(edited, negative);
    assert_ne!(base, hazy);
    assert_l2_parity("N10 added haze", &negative, &hazy);
    fx.close(session);
    assert_eq!(hazy, fx.export_png("presence-sidecar", None));
}

// AC-P08-08, TC-INT-PRF-001, TC-UNIT-PRF-004, TC-INT-PIPE-010
#[test]
fn n13_resolves_local_luts_in_preview_and_export() {
    use literaw_app::ipc::look;
    use literaw_core::library::luts::LutLibrary;
    use literaw_io::lut::{LutInputSpace, cube, lutbin};

    const FILM_ID: &str = "b_test_neg";
    let _turn = gpu_turn();
    let fx = Fixture::new();
    let dir = fx.dir.path().join("luts");
    let lib = LutLibrary::open(&dir).unwrap();
    let film = cube::parse(b"LUT_1D_SIZE 2\n0.02 0.02 0.02\n0.95 0.95 0.95\n").unwrap();
    let film_bin = lutbin::encode(&film, LutInputSpace::SceneLogLiteraw).unwrap();
    fs::write(lib.lutbin_path(FILM_ID), film_bin).unwrap();
    fs::write(
        dir.join("index.json"),
        json!([{
            "id": FILM_ID, "name": "Synthetic film", "kind": "lut1d",
            "size1d": 2, "inputSpace": "scene_log_literaw", "sourceFormat": "builtin",
            "builtin": true, "licenseNote": "Original synthetic fixture"
        }])
        .to_string(),
    )
    .unwrap();
    let imported = look::import_cube(
        &lib,
        b"LUT_1D_SIZE 2\n0.015 0.015 0.015\n0.86 0.86 0.86\n",
        "Synthetic display LUT",
        LutInputSpace::DisplayRec709G24,
    )
    .unwrap();
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (initial, _) = fx.first_final(session);
    let mut last_gen = initial["gen"].as_u64().unwrap();
    let mut render = |name, patch| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        let preview = loop {
            let (frame, pixels) = fx.next(session);
            fx.ack(&frame);
            let generation = frame["gen"].as_u64().unwrap();
            assert!(generation > last_gen);
            last_gen = generation;
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                assert_eq!(frame["level"], 2);
                break pixels;
            }
        };
        let export = fx.export_png(name, Some(session));
        assert_l2_parity(name, &preview, &export);
        (preview, export)
    };
    let base = render(
        "grading",
        json!({
            "denoise": {"chroma": 0}, "sharpen": {"amount": 0},
            "grading": {"global": {"h": 48, "s": 5}}
        }),
    );
    let film = render("film", json!({"look": {"film_sim": FILM_ID}}));
    let user = render(
        "user",
        json!({"look": {"film_sim": null, "lut_id": imported.id}}),
    );
    let stack = render("stack", json!({"look": {"film_sim": FILM_ID}}));
    for (a, b) in [
        (&base, &film),
        (&base, &user),
        (&film, &stack),
        (&user, &stack),
    ] {
        assert_ne!(a.0, b.0, "preview must apply the edit");
        assert_ne!(a.1, b.1, "export must apply the edit");
    }
    assert_eq!(base, render("zero", json!({"look": {"amount": 0}})));

    look::remove(&lib, &imported.id).unwrap();
    let missing = render("missing", json!({"look": {"amount": 100}}));
    assert_eq!(missing, film);
    assert_eq!(base, render("missing-zero", json!({"look": {"amount": 0}})));
    assert_eq!(
        film,
        render("missing-again", json!({"look": {"amount": 100}}))
    );
    fx.view.emit("test://flush", ()).unwrap();
    assert_eq!(
        fx.degraded.recv_timeout(WAIT).unwrap(),
        json!({"sessionId": session, "reason": "lut_missing", "path": "/look/lut_id"})
    );
    assert!(fx.degraded.try_recv().is_err());
    fx.close(session);
    assert_eq!(film.1, fx.export_png("lut-sidecar", None));
    let sidecar = fs::read_to_string(literaw_io::sidecar::sidecar_path(
        &fx.dir.path().join("test.dng"),
    ))
    .unwrap();
    assert!(sidecar.contains(&imported.id) && sidecar.contains(FILM_ID));
}
// TC-INT-MASK-003, TC-INT-PIPE-010: masks saved in the sidecar reach the settled preview and the
// production export with the same pixels, before and after the crop changes.
#[test]
fn saved_masks_preview_matches_production_export() {
    let fx = Fixture::new();
    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    let masks = json!([
        {
            "id": "m1", "type": "radial", "c": [0.5, 0.4], "rx": 0.25, "ry": 0.25,
            "angle_deg": 0.0, "edge": 0.8, "adjust": {"exposure": 1.0, "dehaze": 20}
        },
        {
            "id": "m2", "type": "luminance", "lo": 0.0, "hi": 1.0, "smooth": 0.2,
            "adjust": {"noise": 40, "saturation": -30}
        }
    ]);
    fx.write_sidecar(&json!({"params": params}));
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    fx.write_sidecar(&json!({"params": params, "masks": masks}));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, masked_px) = fx.first_final(session);
    assert_ne!(
        masked_px, neutral_px,
        "saved masks must affect preview pixels"
    );
    let exported = fx.export_png("session", Some(session));
    assert_l2_parity("N14", &masked_px, &exported);

    let result = fx
        .invoke(
            "dev_set_params",
            json!({
                "sessionId": session,
                "patch": {"geometry": {"crop": {"x": 0.0, "y": 0.125, "w": 1.0, "h": 0.75}}}
            }),
        )
        .unwrap();
    let (frame, cropped_px) = loop {
        let (frame, rgba) = fx.next(session);
        fx.ack(&frame);
        if frame["final"] == true && frame["version"] == result["paramsVersion"] {
            break (frame, rgba);
        }
    };
    fx.close(session);
    let summary = fx.export("masks-crop");
    assert_eq!(summary["ok"], 1, "{summary}");
    compare_heal_roi(&fx, "masks-crop", &frame, &cropped_px, [4, 2, 5, 7]);
}
// TC-GOLD-TONE-001, TC-INT-PIPE-010 (T-P05-35): a DNG of a grey ramp with a colour cast, Auto WB
// from a saved sidecar through the production export and the settled preview.
#[test]
fn auto_wb_reaches_settled_preview_and_export() {
    let _turn = gpu_turn();
    // AsShotNeutral 1,1,1, while the light on the grey scene needs [1.6, 1, 1.4].
    let neutral = [1u32, 1, 1, 1, 1, 1]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let cm = (REC2020.xyz_to_rgb().unwrap().as_flattened().iter())
        .flat_map(|v| {
            #[allow(clippy::cast_possible_truncation)]
            let numerator = (v * 10_000.0).round() as i32;
            [numerator.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
        })
        .collect();
    let mut dng = fixture::dng_tagged(6, &[], vec![(50721, 10, 9, cm), (50728, 5, 3, neutral)]);
    let samples = dng.len() - 64 * 48 * 2;
    for (i, sample) in dng[samples..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % 64, i / 64);
        let grey = f64::from(u32::try_from(16_000 + x * 60 + y * 20).unwrap());
        let mul = match (x % 2, y % 2) {
            (0, 0) => 1.6,
            (1, 1) => 1.4,
            _ => 1.0,
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        sample.copy_from_slice(&((grey / mul) as u16).to_le_bytes());
    }
    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);
    fx.write_sidecar(&json!({"params": {"wb": {"mode": "auto"}}}));
    // Nothing has previewed this image: the export computes the statistics itself.
    let cold = fx.export_png("cold", None);

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, auto) = fx.first_final(session);
    assert_l2_parity("N05 auto WB", &auto, &cold);
    let info = fx
        .invoke("dev_wb_info", json!({"sessionId": session}))
        .unwrap();
    assert_ne!(info["auto"], Value::Null, "{info}");
    assert_ne!(info["auto"], info["asShot"], "{info}");

    let edit = |patch: Value| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        fx.settled_version(session, &update)
    };
    // Largest channel difference at the centre of the grey ramp.
    let spread = |rgba: &[u8]| {
        let px = &rgba[(8 * 12 + 6) * 4..][..3];
        px.iter().max().unwrap() - px.iter().min().unwrap()
    };
    let as_shot = edit(json!({"wb": {"mode": "as_shot"}}));
    assert!(
        spread(&as_shot) > 20 && spread(&auto) <= 3,
        "grey spread: as-shot {}, auto {}",
        spread(&as_shot),
        spread(&auto)
    );
    assert_eq!(auto, edit(json!({"wb": {"mode": "auto"}})));
    let session_export = fx.export_png("session", Some(session));
    assert_eq!(cold, session_export);
    fx.close(session);
    assert_eq!(cold, fx.export_png("sidecar", None));
}

// TC-INT-SKIN-004, TC-INT-SKIN-005, TC-INT-PIPE-010 (T-R01-14):
// Real DNG with two faces + shared RetouchAnalysisStore: preview L2 settled matches production
// export, strength edit updates both preview and closed-sidecar export, Face 2 stays untouched.
#[test]
#[allow(clippy::too_many_lines)]
fn saved_skin_retouch_preview_matches_production_export() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            PointN, Pose, RectN,
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{coord::RenderRegion, stroke::GuideSource},
        params::{Geometry, mask::MaskError},
    };

    const W: u32 = 256;
    const H: u32 = 192;
    const WF: f32 = 256.0;
    const HF: f32 = 192.0;

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }
    let mut dng = fixture::dng_tagged(
        1,
        &[],
        vec![(
            50721,
            10,
            9,
            REC2020
                .xyz_to_rgb()
                .unwrap()
                .as_flattened()
                .iter()
                .flat_map(|v| {
                    #[allow(clippy::cast_possible_truncation)]
                    let n = (v * 10_000.0).round() as i32;
                    [n.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
                })
                .collect(),
        )],
    );
    // Replace pixel strip with a 256x192 Bayer frame containing gentle sinusoidal texture.
    dng = resized(dng, W, H);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    let strip = (dng[10..].chunks_exact(12).take(count))
        .find(|field| field[..2] == 273u16.to_le_bytes())
        .map(|field| u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for y in 0..H {
        for x in 0..W {
            let v = 12_000.0
                + 1800.0 * (f64::from(x) * 0.08).sin() * (f64::from(y) * 0.07).cos()
                + 2200.0 * (f64::from(x) * 0.035 + f64::from(y) * 0.025).sin();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let code = v.round().clamp(1000.0, 60_000.0) as u16;
            let i = strip + ((y * W + x) as usize) * 2;
            dng[i..i + 2].copy_from_slice(&code.to_le_bytes());
        }
    }

    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);

    let make_face = |id: u64, x0: f32, fw: f32| Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: x0 / WF,
            y: 24.0 / HF,
            w: fw / WF,
            h: 144.0 / HF,
        },
        score: 1.0,
        presence: Some(1.0),
        keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
        landmarks: None,
        iod_px: fw / 2.0,
        face_w_px: fw,
        face_h_px: 144.0,
        pose: Pose {
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
        },
        quality: FaceQuality::default(),
        roi_passes: 1,
    };
    let faces = Arc::new(FaceSet {
        faces: vec![make_face(1, 16.0, 96.0), make_face(2, 144.0, 96.0)],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / WF, 0.0, 0.0], [0.0, 1.0 / HF, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1 = vec![0u8; (W * H) as usize];
    let mut f2 = vec![0u8; (W * H) as usize];
    let mut owner = vec![255u8; (W * H) as usize];
    for y in 28..164 {
        for x in 20..108 {
            let i = (y * W + x) as usize;
            f1[i] = 255;
            owner[i] = 0;
        }
        for x in 148..236 {
            let i = (y * W + x) as usize;
            f2[i] = 255;
            owner[i] = 1;
        }
    }
    let coords = Arc::new(GeomMap::of_image(
        &Geometry::default(),
        &SourceFrame {
            size: (W, H),
            exif: 1,
            focal_35mm: None,
        },
        None,
    ));
    let analysis = Arc::new(FeatureAnalysis {
        key: *blake3::hash(b"open-image-r01-14").as_bytes(),
        source_size_l0: [W, H],
        coords,
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [9; 32],
            mask_w: W,
            mask_h: H,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [(MaskClass::FaceSkin, make_plane(f1))].into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [(MaskClass::FaceSkin, make_plane(f2))].into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    });
    fx.app
        .state::<RetouchAnalysisStore>()
        .set(&fx.raw_id, faces, analysis);

    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_sidecar(&json!({"params": params}));
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    let make_layers = |amount: u8| {
        json!([{
            "id": "r1",
            "type": "skin_smooth",
            "enabled": true,
            "opacity": 100,
            "face_ref": {"faceId": "0000000000000009", "bboxNorm": [0.0625, 0.125, 0.375, 0.75]},
            "ai": {
                "task": "face_parts",
                "classes": ["face_skin"],
                "model": "fixture@1",
                "capability": "lite"
            },
            "params": {"mode": "highpass", "amount": amount, "texture": 50, "dnb": 40}
        }])
    };
    fx.write_sidecar(&json!({"params": params, "retouch": {"layers": make_layers(40)}}));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, smooth40_px) = fx.first_final(session);
    assert_ne!(
        smooth40_px, neutral_px,
        "R01 skin_smooth must affect preview"
    );
    let (size, export40) = fx.export_sized("skin40", Some(session));
    assert_eq!(size, (W, H));

    assert_l2_parity_of("N15 R01", (W / 4) as usize, &smooth40_px, &export40);

    // Face 2 (right half) is untouched in preview.
    for y in 10..38usize {
        for x in 40..58usize {
            let i = (y * 64 + x) * 4;
            assert_eq!(smooth40_px[i..i + 4], neutral_px[i..i + 4]);
        }
    }

    // Change strength -> settled preview updates -> close -> closed-sidecar export matches!
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"retouch": {"layers": make_layers(90)}}}),
        )
        .unwrap();
    let smooth90_px = fx.settled_version(session, &update);
    assert_ne!(
        smooth90_px, smooth40_px,
        "strength change must update preview"
    );
    let (size, export90_open) = fx.export_sized("skin90-open", Some(session));
    assert_eq!(size, (W, H));
    fx.close(session);
    let (size, export90_closed) = fx.export_sized("skin90-closed", None);
    assert_eq!(size, (W, H));
    assert_eq!(
        export90_open, export90_closed,
        "closed-sidecar export must match open-session export"
    );
    assert_ne!(export90_closed, export40);
}

// TC-GOLD-BLM-002, TC-GOLD-SKIN-041, TC-INT-PIPE-010 (T-R02-15):
// Real DNG with blemish spot + dark circle + skin_smooth on Face 1 and missing-cheek Face 2:
// preview L2 settled matches production export, live param update updates preview & export,
// and closed-sidecar export matches open-session export.
#[test]
#[allow(clippy::too_many_lines)]
fn saved_r02_blemish_and_dark_circle_preview_matches_production_export() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{coord::RenderRegion, stroke::GuideSource},
        params::{Geometry, mask::MaskError},
    };

    const W: u32 = 256;
    const H: u32 = 192;
    const WF: f32 = 256.0;
    const HF: f32 = 192.0;

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }
    let mut dng = fixture::dng_tagged(
        1,
        &[],
        vec![(
            50721,
            10,
            9,
            REC2020
                .xyz_to_rgb()
                .unwrap()
                .as_flattened()
                .iter()
                .flat_map(|v| {
                    #[allow(clippy::cast_possible_truncation)]
                    let n = (v * 10_000.0).round() as i32;
                    [n.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
                })
                .collect(),
        )],
    );
    dng = resized(dng, W, H);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    let strip = (dng[10..].chunks_exact(12).take(count))
        .find(|field| field[..2] == 273u16.to_le_bytes())
        .map(|field| u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for y in 0..H {
        for x in 0..W {
            let fx = f64::from(x);
            let fy = f64::from(y);
            let mut v = 18_000.0 + 1200.0 * (fx * 0.06).sin() * (fy * 0.05).cos();
            // Dark spot on Face 1 at (64, 132).
            let ds = (fx - 64.0).hypot(fy - 132.0);
            v -= 6500.0 * (-0.5 * (ds / 3.0).powi(2)).exp();
            // Dark under-eye circles on Face 1 at (48, 72) and (84, 72).
            let ue_l = ((fx - 48.0) / 14.0).hypot((fy - 72.0) / 8.0);
            let ue_r = ((fx - 84.0) / 14.0).hypot((fy - 72.0) / 8.0);
            let ue = (-0.5 * ue_l.powi(2)).exp().max((-0.5 * ue_r.powi(2)).exp());
            v -= 6000.0 * ue;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let code = v.round().clamp(1000.0, 60_000.0) as u16;
            let i = strip + ((y * W + x) as usize) * 2;
            dng[i..i + 2].copy_from_slice(&code.to_le_bytes());
        }
    }

    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);

    let mut lm1 = Box::new(
        [Point3N {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; LANDMARK_COUNT],
    );
    let set_patch = |lm: &mut [Point3N; LANDMARK_COUNT], ids: &[u16], x0: f32, x1: f32| {
        let corners = [
            (x0 / WF, 96.0 / HF),
            (x1 / WF, 96.0 / HF),
            (x1 / WF, 124.0 / HF),
            (x0 / WF, 124.0 / HF),
        ];
        for (idx, &id) in ids.iter().enumerate() {
            let (x, y) = corners[idx.min(corners.len() - 1)];
            lm[usize::from(id)] = Point3N { x, y, z: 0.0 };
        }
    };
    set_patch(&mut lm1, SKIN_PATCH_LEFT, 36.0, 60.0);
    set_patch(&mut lm1, SKIN_PATCH_RIGHT, 72.0, 96.0);

    let make_face =
        |id: u64, x0: f32, fw: f32, landmarks: Option<Box<[Point3N; LANDMARK_COUNT]>>| Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: x0 / WF,
                y: 24.0 / HF,
                w: fw / WF,
                h: 144.0 / HF,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks,
            iod_px: fw / 2.0,
            face_w_px: fw,
            face_h_px: 144.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        };
    let faces = Arc::new(FaceSet {
        faces: vec![
            make_face(1, 16.0, 100.0, Some(lm1)),
            make_face(2, 144.0, 100.0, None),
        ],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let make_plane = |data: Vec<u8>| {
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / WF, 0.0, 0.0], [0.0, 1.0 / HF, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let mut f1 = vec![0u8; (W * H) as usize];
    let mut f1_ue_l = vec![0u8; (W * H) as usize];
    let mut f1_ue_r = vec![0u8; (W * H) as usize];
    let mut f2 = vec![0u8; (W * H) as usize];
    let mut owner = vec![255u8; (W * H) as usize];
    for y in 28..164 {
        for x in 20..112 {
            let i = (y * W + x) as usize;
            f1[i] = 255;
            owner[i] = 0;
        }
        for x in 148..240 {
            let i = (y * W + x) as usize;
            f2[i] = 255;
            owner[i] = 1;
        }
    }
    for y in 62..84 {
        for x in 36..62 {
            f1_ue_l[(y * W + x) as usize] = 255;
        }
        for x in 70..96 {
            f1_ue_r[(y * W + x) as usize] = 255;
        }
    }
    let coords = Arc::new(GeomMap::of_image(
        &Geometry::default(),
        &SourceFrame {
            size: (W, H),
            exif: 1,
            focal_35mm: None,
        },
        None,
    ));
    let analysis = Arc::new(FeatureAnalysis {
        key: *blake3::hash(b"open-image-r02-15").as_bytes(),
        source_size_l0: [W, H],
        coords,
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [13; 32],
            mask_w: W,
            mask_h: H,
            global: BTreeMap::default(),
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (MaskClass::FaceSkin, make_plane(f1)),
                        (MaskClass::UnderEyeL, make_plane(f1_ue_l)),
                        (MaskClass::UnderEyeR, make_plane(f1_ue_r)),
                    ]
                    .into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [(MaskClass::FaceSkin, make_plane(f2))].into(),
                },
            ],
            face_owner: Some(make_plane(owner)),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    });
    fx.app
        .state::<RetouchAnalysisStore>()
        .set(&fx.raw_id, faces, analysis);

    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_sidecar(&json!({"params": params}));
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    let make_layers = |blem_amount: u8, dc_amount: u8| {
        json!([
            {
                "id": "r_blem",
                "type": "blemish",
                "enabled": true,
                "opacity": 100,
                "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.0625, 0.125, 0.39, 0.75]},
                "ai": {
                    "task": "face_parts",
                    "classes": ["face_skin", "protect"],
                    "model": "fixture@1",
                    "capability": "lite"
                },
                "params": {
                    "amount": blem_amount,
                    "sensitivity": 50,
                    "keep_moles": true,
                    "keep_freckles": true,
                    "spots": [{
                        "id": "000000000001",
                        "x": (64.5 / WF), "y": (132.5 / HF), "r": 0.03,
                        "kind": "acne", "selected": true,
                        "src": {"x": (84.5 / WF), "y": (132.5 / HF)}
                    }]
                }
            },
            {
                "id": "r_dc",
                "type": "dark_circle",
                "enabled": true,
                "opacity": 100,
                "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.0625, 0.125, 0.39, 0.75]},
                "ai": {
                    "task": "face_parts",
                    "classes": ["under_eye_l", "under_eye_r"],
                    "model": "fixture@1",
                    "capability": "lite"
                },
                "params": {"amount": dc_amount}
            },
            {
                "id": "r_dc_f2",
                "type": "dark_circle",
                "enabled": true,
                "opacity": 100,
                "face_ref": {"faceId": "0000000000000002", "bboxNorm": [0.5625, 0.125, 0.39, 0.75]},
                "ai": {
                    "task": "face_parts",
                    "classes": ["under_eye_l", "under_eye_r"],
                    "model": "fixture@1",
                    "capability": "lite"
                },
                "params": {"amount": 100}
            },
            {
                "id": "r_smooth",
                "type": "skin_smooth",
                "enabled": true,
                "opacity": 100,
                "face_ref": {"faceId": "0000000000000001", "bboxNorm": [0.0625, 0.125, 0.39, 0.75]},
                "ai": {
                    "task": "face_parts",
                    "classes": ["face_skin"],
                    "model": "fixture@1",
                    "capability": "lite"
                },
                "params": {"mode": "highpass", "amount": 40, "texture": 60, "dnb": 20}
            }
        ])
    };
    fx.write_sidecar(&json!({"params": params, "retouch": {"layers": make_layers(100, 50)}}));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, r02_px) = fx.first_final(session);
    assert_ne!(
        r02_px, neutral_px,
        "R02 blemish + dark_circle must affect preview"
    );
    let (size, export_v1) = fx.export_sized("r02-v1", Some(session));
    assert_eq!(size, (W, H));
    assert_l2_parity_of("N15 R02", (W / 4) as usize, &r02_px, &export_v1);

    // Face 2 (no landmarks -> no cheek reference) stays untouched in preview.
    for y in 10..38usize {
        for x in 40..58usize {
            let i = (y * 64 + x) * 4;
            assert_eq!(r02_px[i..i + 4], neutral_px[i..i + 4]);
        }
    }

    // Live update of R02 amounts -> settled preview updates -> closed-sidecar export matches open.
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"retouch": {"layers": make_layers(40, 95)}}}),
        )
        .unwrap();
    let r02_v2_px = fx.settled_version(session, &update);
    assert_ne!(r02_v2_px, r02_px, "R02 strength change must update preview");
    let (size, export_v2_open) = fx.export_sized("r02-v2-open", Some(session));
    assert_eq!(size, (W, H));
    fx.close(session);
    let (size, export_v2_closed) = fx.export_sized("r02-v2-closed", None);
    assert_eq!(size, (W, H));
    assert_eq!(
        export_v2_open, export_v2_closed,
        "closed-sidecar R02 export must match open-session export"
    );
    assert_ne!(export_v2_closed, export_v1);
}

// TC-INT-SKIN-072, TC-INT-SKIN-073, TC-INT-PIPE-010 (T-R03-13):
// Real DNG with skin_redness, skin_even, skin_tone + skin_smooth across two faces:
// preview L2 settled matches production export, multi-face body fallback holds, live param
// updates match open/closed export, and corporate context (max_delta_L = 4) caps both paths.
#[test]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn saved_r03_skin_tone_preview_matches_production_export() {
    use std::collections::BTreeMap;

    use literaw_ai::{
        face::{
            Affine2, AnalysisSpace, Face, FaceId, FaceQuality, FaceSet, FaceTimings, Keypoints6,
            LANDMARK_COUNT, Point3N, PointN, Pose, RectN,
            regions::{
                CHEEK_LEFT, CHEEK_RIGHT, EYE_CORNER_OUTER_LEFT, EYE_CORNER_OUTER_RIGHT, FACE_OVAL,
                SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT,
            },
        },
        parsing::{Capability, FaceMasks, MaskClass, MaskPlane, MaskSet, MaskSource},
        runtime::{Precision, ProviderClass},
    };
    use literaw_app::ipc::retouch_faces::RetouchAnalysisStore;
    use literaw_color::oklab::OklabWork;
    use literaw_core::{
        compare::SourceFrame,
        geom::GeomMap,
        graph::develop::FeatureAnalysis,
        mask::{coord::RenderRegion, stroke::GuideSource},
        params::{Geometry, mask::MaskError},
    };

    const W: u32 = 256;
    const H: u32 = 192;
    const WF: f32 = 256.0;
    const HF: f32 = 192.0;

    struct NoGuide;
    impl GuideSource for NoGuide {
        fn oklab(&self, _: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
            Ok(Vec::new())
        }
    }

    let ok = OklabWork::new().unwrap();
    let in_face = |cx: f32, cy: f32, fw: f32, x: u32, y: u32| {
        let dx = (x as f32 + 0.5 - cx) / (0.48 * fw);
        let dy = (y as f32 + 0.5 - cy) / (0.52 * fw);
        dx * dx + dy * dy <= 1.0
    };
    let in_neck = |cx: f32, cy: f32, fw: f32, x: u32, y: u32| {
        !in_face(cx, cy, fw, x, y)
            && (x as f32 - cx).abs() <= 0.25 * fw
            && (cy + 0.48 * fw..=cy + 0.85 * fw).contains(&(y as f32))
    };
    let in_body = |x: u32, y: u32| {
        in_neck(68.0, 74.0, 96.0, x, y) || ((28..112).contains(&x) && (132..180).contains(&y))
    };

    let mut dng = fixture::dng_tagged(
        1,
        &[],
        vec![(
            50721,
            10,
            9,
            REC2020
                .xyz_to_rgb()
                .unwrap()
                .as_flattened()
                .iter()
                .flat_map(|v| {
                    #[allow(clippy::cast_possible_truncation)]
                    let n = (v * 10_000.0).round() as i32;
                    [n.to_le_bytes(), 10_000i32.to_le_bytes()].concat()
                })
                .collect(),
        )],
    );
    dng = resized(dng, W, H);
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    let strip = (dng[10..].chunks_exact(12).take(count))
        .find(|field| field[..2] == 273u16.to_le_bytes())
        .map(|field| u32::from_le_bytes(field[8..12].try_into().unwrap()) as usize)
        .unwrap();
    for y in 0..H {
        for x in 0..W {
            let (fx, fy) = (x as f32, y as f32);
            let da = 0.010 * (fx * 0.08).sin() * (fy * 0.07).cos();
            let db = 0.010 * (fx * 0.06 + fy * 0.05).cos();
            let red = 0.042 * (-0.5 * ((fx - 68.0).hypot(fy - 78.0) / 8.0).powi(2)).exp();
            // Bright enough (L_ok = 0.85) that cool_white at 100 hits the corporate +4 L* cap.
            let lab = if in_body(x, y) || in_neck(192.0, 74.0, 88.0, x, y) {
                [0.76, 0.048 + 0.5 * da, 0.072 + 0.5 * db]
            } else {
                [0.85, 0.052 + da + red, 0.062 + db]
            };
            let rgb = ok.to_work(lab.map(f64::from));
            let c = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let code = (rgb[c] * 48_000.0).round().clamp(1000.0, 60_000.0) as u16;
            let i = strip + ((y * W + x) as usize) * 2;
            dng[i..i + 2].copy_from_slice(&code.to_le_bytes());
        }
    }

    let fx = Fixture::with_image(DevelopHost::default(), false, &dng);

    let make_face = |id: u64, cx: f32, cy: f32, fw: f32| {
        let at = |u: f32, v: f32| Point3N {
            x: (cx + u * fw) / WF,
            y: (cy + v * fw) / HF,
            z: 0.0,
        };
        let mut points = Box::new([at(0.0, 0.0); LANDMARK_COUNT]);
        points[usize::from(CHEEK_LEFT)] = at(0.28, 0.22);
        points[usize::from(CHEEK_RIGHT)] = at(-0.28, 0.22);
        points[usize::from(EYE_CORNER_OUTER_LEFT)] = at(0.16, -0.08);
        points[usize::from(EYE_CORNER_OUTER_RIGHT)] = at(-0.16, -0.08);
        points[152] = at(0.0, 0.50);
        for (patch, [u, v]) in [
            (SKIN_PATCH_LEFT, [0.22, 0.08]),
            (SKIN_PATCH_RIGHT, [-0.22, 0.08]),
            (SKIN_PATCH_FOREHEAD, [0.0, -0.28]),
        ] {
            let ring = [[-0.08, -0.05], [0.08, -0.05], [0.08, 0.05], [-0.08, 0.05]];
            for (&idx, [du, dv]) in patch.iter().zip(ring) {
                points[usize::from(idx)] = at(u + du, v + dv);
            }
        }
        for (k, &idx) in FACE_OVAL.iter().enumerate() {
            let theta = std::f32::consts::TAU * k as f32 / FACE_OVAL.len() as f32;
            points[usize::from(idx)] = at(0.48 * theta.cos(), 0.52 * theta.sin());
        }
        Face {
            face_id: FaceId(id),
            bbox: RectN {
                x: (cx - 0.5 * fw) / WF,
                y: (cy - 0.55 * fw) / HF,
                w: fw / WF,
                h: 1.1 * fw / HF,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.0, y: 0.0 }; 6]),
            landmarks: Some(points),
            iod_px: fw * 0.45,
            face_w_px: fw,
            face_h_px: fw,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        }
    };
    let faces = Arc::new(FaceSet {
        faces: vec![
            make_face(1, 68.0, 74.0, 96.0),
            make_face(2, 192.0, 74.0, 88.0),
        ],
        space: AnalysisSpace {
            width_px_full: W,
            height_px_full: H,
            orientation: 1,
            lens_profile_hash: [0; 32],
        },
        rejected_count: 0,
        models: vec!["fixture@1".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    });
    let plane = |f: &dyn Fn(u32, u32) -> u8| {
        let data: Vec<u8> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y))
            .collect();
        MaskPlane::new(
            W,
            H,
            Affine2 {
                m: [[1.0 / WF, 0.0, 0.0], [0.0, 1.0 / HF, 0.0]],
            },
            data.into(),
            1.0,
            MaskSource::Polygon,
        )
    };
    let coords = Arc::new(GeomMap::of_image(
        &Geometry::default(),
        &SourceFrame {
            size: (W, H),
            exif: 1,
            focal_35mm: None,
        },
        None,
    ));
    let mut global = BTreeMap::new();
    global.insert(
        MaskClass::BodySkin,
        plane(&|x, y| u8::from(in_body(x, y)) * 255),
    );
    let analysis = Arc::new(FeatureAnalysis {
        key: *blake3::hash(b"open-image-r03-13").as_bytes(),
        source_size_l0: [W, H],
        coords,
        guide: Arc::new(NoGuide),
        masks: Arc::new(MaskSet {
            capability: Capability::Reduced,
            faceset_hash: [19; 32],
            mask_w: W,
            mask_h: H,
            global,
            faces: vec![
                FaceMasks {
                    face_id: FaceId(1),
                    planes: [
                        (
                            MaskClass::FaceSkin,
                            plane(&|x, y| u8::from(in_face(68.0, 74.0, 96.0, x, y)) * 255),
                        ),
                        (
                            MaskClass::Neck,
                            plane(&|x, y| u8::from(in_neck(68.0, 74.0, 96.0, x, y)) * 255),
                        ),
                    ]
                    .into(),
                },
                FaceMasks {
                    face_id: FaceId(2),
                    planes: [
                        (
                            MaskClass::FaceSkin,
                            plane(&|x, y| u8::from(in_face(192.0, 74.0, 88.0, x, y)) * 255),
                        ),
                        (
                            MaskClass::Neck,
                            plane(&|x, y| u8::from(in_neck(192.0, 74.0, 88.0, x, y)) * 255),
                        ),
                    ]
                    .into(),
                },
            ],
            face_owner: Some(plane(&|x, y| {
                if in_face(68.0, 74.0, 96.0, x, y) {
                    0
                } else if in_face(192.0, 74.0, 88.0, x, y) {
                    1
                } else {
                    255
                }
            })),
            models: Vec::new(),
            impl_version: 1,
        }),
        faces: Vec::new(),
    });
    fx.app
        .state::<RetouchAnalysisStore>()
        .set(&fx.raw_id, faces, analysis);

    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_sidecar(&json!({"params": params}));
    let neutral = fx.open(&fx.raw_id);
    let (_, neutral_px) = fx.first_final(&neutral["sessionId"]);
    fx.close(&neutral["sessionId"]);

    let make_layers = |redness: u8, even: u8, tone: u8, f2_opacity: u8| {
        let f1_ref = json!({"faceId": "0000000000000001", "bboxNorm": [0.078, 0.11, 0.375, 0.55]});
        let f2_ref = json!({"faceId": "0000000000000002", "bboxNorm": [0.578, 0.13, 0.344, 0.50]});
        let ai = |classes: &[&str]| {
            json!({
                "task": "face_parts",
                "classes": classes,
                "model": "fixture@1",
                "capability": "lite"
            })
        };
        json!([
            {
                "id": "r_tone",
                "type": "skin_tone",
                "enabled": true,
                "opacity": 100,
                "face_ref": f1_ref,
                "ai": ai(&["face_skin", "body_skin"]),
                "params": {"preset": "cool_white", "amount": tone, "apply_to": "all_skin"}
            },
            {
                "id": "r_smooth",
                "type": "skin_smooth",
                "enabled": true,
                "opacity": 100,
                "face_ref": f1_ref,
                "ai": ai(&["face_skin"]),
                "params": {"mode": "highpass", "amount": 40, "texture": 60, "dnb": 20}
            },
            {
                "id": "r_even",
                "type": "skin_even",
                "enabled": true,
                "opacity": 100,
                "face_ref": f1_ref,
                "ai": ai(&["face_skin", "neck", "body_skin"]),
                "params": {"amount": even, "body_match": 80}
            },
            {
                "id": "r_red",
                "type": "skin_redness",
                "enabled": true,
                "opacity": 100,
                "face_ref": f1_ref,
                "ai": ai(&["face_skin"]),
                "params": {"amount": redness}
            },
            {
                "id": "r_tone_f2",
                "type": "skin_tone",
                "enabled": true,
                "opacity": f2_opacity,
                "face_ref": f2_ref,
                "ai": ai(&["face_skin"]),
                "params": {"preset": "cool_white", "amount": 100, "apply_to": "all_skin"}
            }
        ])
    };
    let layers_v1 = make_layers(90, 80, 100, 0);
    fx.write_sidecar(&json!({"params": params, "retouch": {"layers": layers_v1}}));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, r03_px) = fx.first_final(session);
    assert_ne!(r03_px, neutral_px, "R03 layers must affect preview");
    let (size, export_v1) = fx.export_sized("r03-v1", Some(session));
    assert_eq!(size, (W, H));
    assert_l2_parity_of("N15 R03", (W / 4) as usize, &r03_px, &export_v1);

    // Face 2 at opacity 0 and the shared body mask (two faces) stay untouched in preview.
    let l2_w = (W / 4) as usize;
    for y in 12..24usize {
        for x in 42..54usize {
            let i = (y * l2_w + x) * 4;
            assert_eq!(r03_px[i..i + 4], neutral_px[i..i + 4]);
        }
    }
    for y in 36..44usize {
        for x in 10..24usize {
            let i = (y * l2_w + x) * 4;
            assert_eq!(r03_px[i..i + 4], neutral_px[i..i + 4]);
        }
    }

    // Live update of R03 layers -> settled preview updates -> closed-sidecar export matches open.
    let update = fx
        .invoke(
            "dev_set_params",
            json!({"sessionId": session, "patch": {"retouch": {"layers": make_layers(40, 50, 70, 80)}}}),
        )
        .unwrap();
    let r03_v2_px = fx.settled_version(session, &update);
    assert_ne!(
        r03_v2_px, r03_px,
        "R03 parameter change must update preview"
    );
    let (size, export_v2_open) = fx.export_sized("r03-v2-open", Some(session));
    assert_eq!(size, (W, H));
    assert_l2_parity_of("N15 R03 v2", l2_w, &r03_v2_px, &export_v2_open);
    fx.close(session);
    let (size, export_v2_closed) = fx.export_sized("r03-v2-closed", None);
    assert_eq!(size, (W, H));
    assert_eq!(
        export_v2_open, export_v2_closed,
        "closed-sidecar R03 export must match open-session export"
    );
    assert_ne!(export_v2_closed, export_v1);

    // Corporate context sidecar (max_delta_L = 4) renders with L2 parity and open == closed export.
    fx.write_sidecar(&json!({
        "params": params,
        "meta": {"context_id": "corporate"},
        "retouch": {"layers": layers_v1}
    }));
    let corp_open = fx.open(&fx.raw_id);
    let corp_session = &corp_open["sessionId"];
    let (_, corp_px) = fx.first_final(corp_session);
    let (size, corp_export_open) = fx.export_sized("r03-corp-open", Some(corp_session));
    assert_eq!(size, (W, H));
    assert_l2_parity_of("N15 R03 corporate", l2_w, &corp_px, &corp_export_open);
    fx.close(corp_session);
    let (size, corp_export_closed) = fx.export_sized("r03-corp-closed", None);
    assert_eq!(size, (W, H));
    assert_eq!(
        corp_export_open, corp_export_closed,
        "closed-sidecar corporate R03 export must match open-session export"
    );
}

/// A smooth chromatic ramp with a region where the red photosites clip. A small amount of
/// fine chromatic detail makes the interpolation methods observable at fit-screen.
fn clipped_raw(xtrans: bool) -> Vec<u8> {
    const XTRANS: [[u8; 6]; 6] = [
        [1, 2, 1, 1, 0, 1],
        [0, 1, 0, 2, 1, 2],
        [1, 2, 1, 1, 0, 1],
        [1, 0, 1, 1, 2, 1],
        [2, 1, 2, 0, 1, 0],
        [1, 0, 1, 1, 2, 1],
    ];
    let mut dng = raw(false);
    let end = u32::try_from(dng.len()).unwrap();
    let count = usize::from(u16::from_le_bytes([dng[8], dng[9]]));
    for field in dng[10..].chunks_exact_mut(12).take(count) {
        if xtrans {
            match u16::from_le_bytes([field[0], field[1]]) {
                33421 => field[8..12].copy_from_slice(&[6, 0, 6, 0]),
                33422 => {
                    field[4..8].copy_from_slice(&36u32.to_le_bytes());
                    field[8..12].copy_from_slice(&end.to_le_bytes());
                }
                _ => {}
            }
        }
    }
    let start = usize::try_from(end).unwrap() - 64 * 48 * 2;
    for (i, sample) in dng[start..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % 64, i / 64);
        let c = if xtrans {
            usize::from(XTRANS[y % 6][x % 6])
        } else {
            (x % 2) + (y % 2)
        };
        let light = 13_000 + x * 510 + y * 270;
        let detail = (x * 29 + y * 19) % 17 * [90, 45, 65][c];
        let v = (light * [17, 10, 8][c] / 10 + detail).min(65_535);
        sample.copy_from_slice(&u16::try_from(v).unwrap().to_le_bytes());
    }
    if xtrans {
        dng.extend_from_slice(XTRANS.as_flattened());
    }
    dng
}

// TC-UNIT-DEMOS-004, TC-GOLD-TONE-002, TC-INT-PIPE-010
#[test]
fn n04_settled_bayer_and_xtrans_follow_the_saved_and_live_edits() {
    let _turn = gpu_turn();
    let gpu = preview_device();
    check_n04_settled("CPU", &DevelopHost::default(), gpu.is_some());
    if let Some((device, queue)) = gpu {
        let host = DevelopHost::with_ready(
            GpuChoice {
                adapter: "auto".into(),
                backend: Api::Dx12,
            },
            DevelopGpu::new(device, queue),
        );
        check_n04_settled("GPU", &host, true);
    }
}

fn check_n04_settled(backend: &str, host: &DevelopHost, has_gpu: bool) {
    for (label, xtrans, fast, hq, mapped_hq) in [
        ("Bayer", false, "rcd", "hq", "markesteijn3"),
        ("X-Trans", true, "markesteijn1", "markesteijn3", "hq"),
    ] {
        let fx = Fixture::with_image(host.clone(), false, &clipped_raw(xtrans));
        fx.write_sidecar(&json!({"params": {
            "denoise": {"chroma": 0}, "sharpen": {"amount": 0},
            "exposure": {"hl_reconstruct": "off", "ev": -1.5}
        }}));
        let opened = fx.open(&fx.raw_id);
        let session = &opened["sessionId"];
        let (first, half) = fx.next(session);
        assert_eq!(first["final"], false);
        fx.ack(&first);
        let (settled, off) = fx.next(session);
        assert_eq!(settled["level"], 2);
        assert_eq!(settled["final"], true);
        assert!(settled["gen"].as_u64().unwrap() > first["gen"].as_u64().unwrap());
        fx.ack(&settled);
        let edit = |patch: Value| {
            let update = fx
                .invoke(
                    "dev_set_params",
                    json!({"sessionId": session, "patch": patch}),
                )
                .unwrap();
            fx.settled_version(session, &update)
        };
        let clip = edit(json!({"exposure": {"hl_reconstruct": "clip"}}));
        let opposed = edit(json!({"exposure": {"hl_reconstruct": "opposed"}}));
        assert!(
            off != clip && off != opposed && clip != opposed,
            "{backend} {label}: H modes must reach the settled frame"
        );
        assert_eq!(
            off.len(),
            12 * 16 * 4,
            "{backend} {label}: L2 covers the whole sensor"
        );
        assert_eq!(
            half.len(),
            6 * 8 * 4,
            "{backend} {label}: fast opening frame"
        );
        assert_eq!(
            opposed,
            edit(json!({"demosaic": {"method": fast}})),
            "{backend} {label}: Auto at fit"
        );
        if has_gpu {
            assert_l2_parity(
                &format!("{backend} {label} fast opposed"),
                &opposed,
                &fx.export_png("fast", Some(session)),
            );
        }
        let high = edit(json!({"demosaic": {"method": hq}}));
        assert_ne!(
            high, opposed,
            "{backend} {label}: explicit high quality seed"
        );
        assert_eq!(
            high,
            edit(json!({"demosaic": {"method": mapped_hq}})),
            "{backend} {label}: mismatched CFA fallback"
        );
        if has_gpu {
            assert_l2_parity(
                &format!("{backend} {label} high opposed"),
                &high,
                &fx.export_png("opposed", Some(session)),
            );
        }
        let off = edit(json!({"exposure": {"hl_reconstruct": "off"}}));
        let clip = edit(json!({"exposure": {"hl_reconstruct": "clip"}}));
        assert_eq!(
            high,
            edit(json!({"exposure": {"hl_reconstruct": "opposed"}}))
        );
        if has_gpu {
            let opposed = fx.export_png("saved", Some(session));
            let _ = edit(json!({"exposure": {"hl_reconstruct": "off"}}));
            assert_l2_parity(
                &format!("{backend} {label} high off"),
                &off,
                &fx.export_png("off", Some(session)),
            );
            let _ = edit(json!({"exposure": {"hl_reconstruct": "clip"}}));
            assert_l2_parity(
                &format!("{backend} {label} high clip"),
                &clip,
                &fx.export_png("clip", Some(session)),
            );
            let _ = edit(json!({"exposure": {"hl_reconstruct": "opposed"}}));
            fx.close(session);
            assert_eq!(opposed, fx.export_png("reopened", None));
        }
    }
}

/// 640×480 RGGB checkerboard with soft edges, R and B magnified by `k` about the centre.
#[allow(clippy::many_single_char_names)] // image notation: w, h, x, y, k, u, v
fn ca_raw(k_r: f64, k_b: f64) -> Vec<u8> {
    let (w, h) = (640u32, 480u32);
    let mut dng = resized(raw(false), w, h);
    let strip = dng.len() - (w * h * 2) as usize;
    let wave = |d: f64| (std::f64::consts::TAU * d / 128.0).sin();
    for (i, pixel) in dng[strip..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % w as usize, i / w as usize);
        let k = match (x % 2, y % 2) {
            (0, 0) => k_r,
            (1, 1) => k_b,
            _ => 1.0,
        };
        let u = (f64::from(u32::try_from(x).unwrap()) + 0.5 - 320.0) / k;
        let v = (f64::from(u32::try_from(y).unwrap()) + 0.5 - 240.0) / k;
        let level = 22_000.0 + 14_000.0 * (2.0 * wave(u) * wave(v)).tanh();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        pixel.copy_from_slice(&(level.round() as u16).to_le_bytes());
    }
    dng
}

fn abs_diff_sum(a: &[u8], b: &[u8]) -> u64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum()
}

// TC-GOLD-OPT-001, TC-INT-GEO-001, TC-INT-PIPE-010: a fringed DNG without a lens profile gets the
// estimated TCA in the settled preview and in the export, until `lens.ca` or `lens.enable` is off.
#[test]
fn auto_tca_reaches_settled_preview_and_export() {
    let _turn = gpu_turn();
    check_auto_tca("TCA CPU", DevelopHost::default(), 1.0016, 0.9984);
    // Another image in the same process has its own estimate.
    check_auto_tca("TCA CPU swapped", DevelopHost::default(), 0.9984, 1.0016);
}

// TC-INT-GEO-001, TC-INT-PIPE-010: the GPU preview warps with the same factors.
#[test]
fn auto_tca_reaches_gpu_preview() {
    let _turn = gpu_turn();
    let Some((device, queue)) = preview_device() else {
        eprintln!("SKIP auto_tca_reaches_gpu_preview: no adapter");
        return;
    };
    let choice = GpuChoice {
        adapter: "auto".into(),
        backend: Api::Dx12,
    };
    let host = DevelopHost::with_ready(choice, DevelopGpu::new(device, queue));
    check_auto_tca("TCA GPU", host, 1.0016, 0.9984);
}

fn check_auto_tca(label: &str, host: DevelopHost, k_r: f64, k_b: f64) {
    let ideal = Fixture::with_image(DevelopHost::default(), false, &ca_raw(1.0, 1.0));
    ideal.write_sidecar(&json!({"params": {"lens": {"ca": false}}}));
    let reference = ideal.export_sized("ideal", None).1;

    let fx = Fixture::with_image(host, false, &ca_raw(k_r, k_b));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (frame, on_preview) = fx.first_final(session);
    let on = fx.export_sized("on", Some(session)).1;
    let edit = |patch: Value| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        fx.settled_version(session, &update)
    };
    let off_preview = edit(json!({"lens": {"ca": false}}));
    let off = fx.export_sized("off", Some(session)).1;
    let (fringe_on, fringe_off) = (
        abs_diff_sum(&on, &reference),
        abs_diff_sum(&off, &reference),
    );
    eprintln!("{label} fringe: off={fringe_off} on={fringe_on}");
    assert!(fringe_on * 10 <= fringe_off * 3, "AC-P10-04: ≥ 70 % less");
    assert_ne!(on_preview, off_preview);
    let width = usize::try_from(frame["w"].as_u64().unwrap()).unwrap();
    assert_l2_parity_of(&format!("{label} off"), width, &off_preview, &off);
    assert_l2_parity_of(&format!("{label} on"), width, &on_preview, &on);

    assert_eq!(
        off_preview,
        edit(json!({"lens": {"ca": true, "enable": false}}))
    );
    assert_eq!(off, fx.export_sized("disabled", Some(session)).1);

    // Crop and quarter turn: 480×640 upright, turned again, then the middle half.
    let turned = json!({
        "lens": {"enable": true},
        "geometry": {"rotate": 90, "crop": {"x": 0.25, "y": 0.25, "w": 0.5, "h": 0.5}}
    });
    let cropped_preview = edit(turned);
    let (size, cropped) = fx.export_sized("cropped", Some(session));
    assert_eq!(size, (320, 240));
    assert_l2_parity_of(&format!("{label} crop"), 80, &cropped_preview, &cropped);
    let uncorrected = edit(json!({"lens": {"ca": false}}));
    assert_ne!(cropped_preview, uncorrected);
    assert_ne!(cropped, fx.export_sized("cropped-off", Some(session)).1);

    // Another pyramid level keeps the correction.
    fx.invoke(
        "dev_set_viewport",
        json!({
            "sessionId": session, "x": 0, "y": 0, "w": 160, "h": 120, "zoom": 0.5,
            "canvasPx": {"w": 80, "h": 60}, "quality": "settled"
        }),
    )
    .unwrap();
    let level_1 = |ca: bool| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": {"lens": {"ca": ca}}}),
            )
            .unwrap();
        loop {
            let (frame, pixels) = fx.next(session);
            fx.ack(&frame);
            if frame["version"] == update["paramsVersion"] && frame["final"] == true {
                assert_eq!(frame["level"], 1);
                break pixels;
            }
        }
    };
    assert_ne!(level_1(true), level_1(false));
    fx.close(session);
}

// TC-INT-SEG-004, TC-INT-AI-010
#[test]
fn production_scene_mask_generates_renders_and_regenerates() {
    // The sensor's x-axis is the upright image's y-axis. Use a soft horizon
    // with a bright, flat sky and a textured, darker foreground.
    let mut dng = raw(false);
    let strip = dng.len() - 64 * 48 * 2;
    for (i, pixel) in dng[strip..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % 64 / 2, i / 64 / 2);
        let value = if x < 14 {
            21000 + x * 85 + y * 20
        } else if x < 18 {
            21000 - (x - 13) * 3600
        } else {
            4100 + (x * 31 + y * 117) % 900
        };
        pixel.copy_from_slice(&u16::try_from(value).unwrap().to_le_bytes());
    }
    let fx = Fixture::with_services(
        DevelopHost::default(),
        false,
        &dng,
        64 << 20,
        Some(literaw_ai::registry::Policy::production()),
    );
    let params = json!({"denoise": {"chroma": 0}, "sharpen": {"amount": 0}});
    fx.write_sidecar(&json!({"params": params}));
    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (_, unmasked) = fx.first_final(session);
    let original = fx.export_png("unmasked", Some(session));

    let args = json!({"sessionId": session, "task": "sky"});
    let begin = Instant::now();
    let started = fx.invoke("mask_ai_generate", args.clone()).unwrap();
    let miss = begin.elapsed();
    assert!(started["jobId"].is_string(), "{started}");
    let done = scene_result(&fx, Some(&started["jobId"]));
    assert_eq!(done["task"], "sky");
    let begin = Instant::now();
    let cached = fx.invoke("mask_ai_generate", args).unwrap();
    let hit = begin.elapsed();
    assert!(cached["maskId"].is_string(), "{cached}");
    eprintln!("mask_ai_generate Tauri IPC: job {miss:?}, cache {hit:?}");
    if std::env::var_os("LITERAW_TEST_SCENE_IPC_TIMING").is_some() {
        assert!(miss <= Duration::from_millis(20), "{miss:?}");
        assert!(hit <= Duration::from_millis(50), "{hit:?}");
    }

    let sessions = fx.app.state::<SessionRegistry>();
    let edit = sessions.get(session.as_str().unwrap()).unwrap();
    let updated = edit
        .mask_set_adjust(done["maskId"].as_str().unwrap(), &json!({"exposure": 0.3}))
        .unwrap();
    let preview = fx.settled_version(session, &json!({"paramsVersion": updated.params_version}));
    let exported = fx.export_png("masked", Some(session));
    assert_ne!(unmasked, preview, "A05 must change the preview");
    assert_ne!(original, exported, "A05 must change the export");
    assert_l2_parity("A05", &preview, &exported);
    let mut mask = edit.params().params.0["masks"][0].clone();
    assert_eq!(mask["ai"]["task"], "sky");
    fx.close(session);

    // Reopen with an old algorithm reference and without a content-addressed plane.
    // The current A05 analysis cache is still present and can supply regeneration.
    mask["ai"]["model"] = json!("classic@0");
    mask["ai"].as_object_mut().unwrap().remove("maskset_hash");
    fx.write_sidecar(&json!({"params": params, "masks": [mask.clone()]}));
    let reopened = fx.open(&fx.raw_id);
    let session = &reopened["sessionId"];
    let regenerated = scene_result(&fx, None);
    assert_eq!(regenerated["sessionId"], *session);
    assert_eq!(regenerated["maskId"], mask["id"]);
    assert_eq!(regenerated["regenerated"], true);
    let restored = fx.settled_version(session, &regenerated);
    assert_eq!(restored, preview);
    assert_eq!(fx.export_png("restored", Some(session)), exported);
    fx.close(session);
}

fn scene_result(fx: &Fixture, job_id: Option<&Value>) -> Value {
    loop {
        match fx.exports.recv_timeout(WAIT).unwrap() {
            JobEvent::Done(done)
                if done.summary["kind"] == "ai.mask"
                    && job_id.is_none_or(|id| done.job_id.0 == *id) =>
            {
                return done.summary;
            }
            JobEvent::Failed(e) => panic!("scene job failed: {e:?}"),
            JobEvent::Cancelled(e) => panic!("scene job cancelled: {e:?}"),
            _ => {}
        }
    }
}

/// Smooth chromatic 128×96 Bayer DNG (EXIF 6 → 96×128 upright, L2 = 24×32) so DCP matrices,
/// HSM/Look tables, intensity and EV offset produce clear, smooth responses.
fn chromatic_raw() -> Vec<u8> {
    let (w, h) = (128u32, 96u32);
    let mut dng = resized(raw(false), w, h);
    let strip = dng.len() - (w * h * 2) as usize;
    for (i, pixel) in dng[strip..].chunks_exact_mut(2).enumerate() {
        let (x, y) = (i % w as usize, i / w as usize);
        let nx = f64::from(u32::try_from(x).unwrap()) / f64::from(w - 1);
        let ny = f64::from(u32::try_from(y).unwrap()) / f64::from(h - 1);
        let sample = match (x % 2, y % 2) {
            (0, 0) => 10_000.0 + 14_000.0 * nx,
            (1, 1) => 10_000.0 + 13_000.0 * (1.0 - 0.5 * (nx + ny)),
            _ => 11_000.0 + 11_000.0 * ny,
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        pixel.copy_from_slice(&(sample.round() as u16).to_le_bytes());
    }
    dng
}

fn encode_b64_standard(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn write_custom_lrprofile(profiles_dir: &std::path::Path) -> String {
    let dir = profiles_dir.join("lrprofile");
    fs::create_dir_all(&dir).unwrap();
    // 6×2×1 HSM table: hue shift +22°, sat ×1.25, val ×1.08 on saturated colours.
    let mut raw_floats = Vec::with_capacity(6 * 2 * 12);
    for _h in 0..6 {
        // S = 0: neutral
        for v in [0.0_f32, 1.0, 1.0] {
            raw_floats.extend_from_slice(&v.to_le_bytes());
        }
        // S = 1: strong shift
        for v in [22.0_f32, 1.25, 1.08] {
            raw_floats.extend_from_slice(&v.to_le_bytes());
        }
    }
    let json = json!({
        "schema_version": 1,
        "id": "camera_test_warm",
        "name_key": "edit.profile.name.camera_test_warm",
        "source": "lrprofile",
        "camera_match": [],
        "hsm": {
            "hue_divs": 6,
            "sat_divs": 2,
            "val_divs": 1,
            "encoding": "linear",
            "data_b64": encode_b64_standard(&raw_floats)
        },
        "base_ev_offset": 0.35,
        "license": "LicenseRef-LiteRAW-Project",
        "provenance": "Synthetic test profile for T-P04-22"
    });
    fs::write(
        dir.join("camera_test_warm.lrprofile.json"),
        json.to_string(),
    )
    .unwrap();
    "camera_test_warm".into()
}

// TC-GOLD-COLOR-003, TC-INT-COLOR-002, TC-INT-PIPE-010: imported DCP and local LrProfile reach
// both CPU preview and production export with intensity 0/100/200 and reopen from sidecar.
#[test]
fn dcp_and_lrprofile_reach_cpu_preview_and_export() {
    let _turn = gpu_turn();
    check_profile_flow("Profile CPU", DevelopHost::default());
}

// TC-GOLD-COLOR-003, TC-INT-COLOR-002, TC-INT-PIPE-010: GPU preview renders the same DCP/LrProfile.
#[test]
fn dcp_and_lrprofile_reach_gpu_preview_and_export() {
    let _turn = gpu_turn();
    let Some((device, queue)) = preview_device() else {
        eprintln!("SKIP dcp_and_lrprofile_reach_gpu_preview_and_export: no adapter");
        return;
    };
    let choice = GpuChoice {
        adapter: "auto".into(),
        backend: Api::Dx12,
    };
    let host = DevelopHost::with_ready(choice, DevelopGpu::new(device, queue));
    check_profile_flow("Profile GPU", host);
}

#[allow(clippy::too_many_lines)]
fn check_profile_flow(label: &str, host: DevelopHost) {
    let fx = Fixture::with_image(host, false, &chromatic_raw());
    let (_, dcp_bytes) = dcp_gen::dcp_syn_valid()
        .into_iter()
        .find(|(name, _)| *name == "look_36x8x16_srgb.dcp")
        .unwrap();
    let dcp_src = fx.dir.path().join("look.dcp");
    fs::write(&dcp_src, &dcp_bytes).unwrap();
    let dcp_id = fx
        .invoke(
            "profile_import_dcp",
            json!({"path": dcp_src.display().to_string()}),
        )
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    assert!(dcp_id.starts_with("dcp:"));

    // Broken DCP is still rejected by P04 validation.
    let bad_src = fx.dir.path().join("bad.dcp");
    fs::write(&bad_src, b"not-a-dcp").unwrap();
    let bad_err = fx
        .invoke(
            "profile_import_dcp",
            json!({"path": bad_src.display().to_string()}),
        )
        .unwrap_err();
    assert_eq!(bad_err["code"], "E_INVALID_ARG");

    let lr_id = write_custom_lrprofile(&fx.dir.path().join("profiles"));

    let opened = fx.open(&fx.raw_id);
    let session = &opened["sessionId"];
    let (frame, base_preview) = fx.first_final(session);
    let width = usize::try_from(frame["w"].as_u64().unwrap()).unwrap();
    let export_rgb = |folder: &str, sess: Option<&Value>| {
        let (size, pixels) = fx.export_sized(folder, sess);
        assert_eq!(size, (96, 128));
        pixels
    };
    let base_export = export_rgb("base", Some(session));
    assert_l2_parity_of(
        &format!("{label} vn_neutral"),
        width,
        &base_preview,
        &base_export,
    );

    let edit = |patch: Value| {
        let update = fx
            .invoke(
                "dev_set_params",
                json!({"sessionId": session, "patch": patch}),
            )
            .unwrap();
        fx.settled_version(session, &update)
    };

    // Intensity 100 (default): DCP matrices + HSM + Look + baseline_exposure_offset change pixels.
    let dcp_100_preview = edit(json!({"profile": {"id": dcp_id, "intensity": 100}}));
    let dcp_100_export = export_rgb("dcp100", Some(session));
    assert_ne!(
        dcp_100_preview, base_preview,
        "{label}: DCP 100 must change preview"
    );
    assert_ne!(
        dcp_100_export, base_export,
        "{label}: DCP 100 must change export"
    );
    assert_l2_parity_of(
        &format!("{label} dcp100"),
        width,
        &dcp_100_preview,
        &dcp_100_export,
    );

    // Intensity 0: matrix + EV offset only (differs from vn_neutral AND from intensity 100).
    let dcp_0_preview = edit(json!({"profile": {"intensity": 0}}));
    let dcp_0_export = export_rgb("dcp0", Some(session));
    assert_ne!(
        dcp_0_preview, base_preview,
        "{label}: DCP 0 still uses DCP matrices/EV"
    );
    assert_ne!(
        dcp_0_preview, dcp_100_preview,
        "{label}: DCP 0 skips tables"
    );
    assert_l2_parity_of(
        &format!("{label} dcp0"),
        width,
        &dcp_0_preview,
        &dcp_0_export,
    );

    // Intensity 200: extrapolates tables further from intensity 0 than intensity 100.
    let dcp_200_preview = edit(json!({"profile": {"intensity": 200}}));
    let dcp_200_export = export_rgb("dcp200", Some(session));
    assert_ne!(
        dcp_200_preview, dcp_100_preview,
        "{label}: DCP 200 extrapolates"
    );
    assert_ne!(
        dcp_200_export, dcp_100_export,
        "{label}: DCP 200 export extrapolates"
    );
    assert_l2_parity_of(
        &format!("{label} dcp200"),
        width,
        &dcp_200_preview,
        &dcp_200_export,
    );

    // Custom LrProfile with HSM + base_ev_offset.
    let lr_preview = edit(json!({"profile": {"id": lr_id, "intensity": 100}}));
    let lr_export = export_rgb("lrprofile", Some(session));
    assert_ne!(
        lr_preview, base_preview,
        "{label}: LrProfile must change preview"
    );
    assert_ne!(
        lr_preview, dcp_100_preview,
        "{label}: LrProfile differs from DCP"
    );
    assert_l2_parity_of(
        &format!("{label} lrprofile"),
        width,
        &lr_preview,
        &lr_export,
    );

    // Switch back to DCP at intensity 100, close session, reopen from sidecar & verify parity.
    let saved_preview = edit(json!({"profile": {"id": dcp_id, "intensity": 100}}));
    assert_eq!(saved_preview, dcp_100_preview);
    fx.close(session);

    let sidecar_export = export_rgb("sidecar", None);
    assert_eq!(
        sidecar_export, dcp_100_export,
        "{label}: sidecar export matches session"
    );

    let reopened = fx.open(&fx.raw_id);
    let session2 = &reopened["sessionId"];
    let (_, reopened_preview) = fx.first_final(session2);
    assert_eq!(
        reopened_preview, dcp_100_preview,
        "{label}: reopened preview matches"
    );
    fx.close(session2);
}

mod retouch_startup {
    use super::*;
    use literaw_ai::cache::AiResultCache;
    use literaw_ai::face::{
        AnalysisSpace, BlazeFaceShort, FACE_IMPL_VERSION, Face, FaceId, FaceLandmarks478,
        FaceOptions, FaceQuality, FaceSet, FaceTimings, Keypoints6, Point3N, PointN, Pose, RectN,
        encode_face_set, face_cache_key, face_params_hash,
    };
    use literaw_ai::registry::Policy;
    use literaw_ai::runtime::{Precision, ProviderClass};
    use literaw_core::graph::{
        NodeId, analysis_ctx_hash, default_registry, develop::analysis_lens_hash,
    };
    use sha2::{Digest, Sha256};

    const MODELS: [&str; 2] = [BlazeFaceShort::MODEL_ID, FaceLandmarks478::MODEL_ID];
    const MODEL: &[u8] = b"cache-only fixture; no inference";
    const W: u32 = 192;
    const H: u32 = 160;

    fn fixture() -> Fixture {
        let mut policy = Policy::production();
        let mut lock: Value = serde_json::from_slice(&policy.bundled_lock).unwrap();
        lock["models"]
            .as_array_mut()
            .unwrap()
            .retain(|entry| MODELS.iter().any(|id| entry["id"] == *id));
        let mut digest = String::with_capacity(64);
        for b in Sha256::digest(MODEL) {
            let _ = std::fmt::Write::write_fmt(&mut digest, format_args!("{b:02x}"));
        }
        for entry in lock["models"].as_array_mut().unwrap() {
            entry["ship"] = json!(true);
            entry["verdict"] = json!("GREEN");
            entry["files"] = json!([{
                "name": "fixture.onnx",
                "format": "onnx",
                "precision": "fp32",
                "size": MODEL.len(),
                "sha256": digest,
                "bundled": true,
            }]);
        }
        policy.bundled_lock = serde_json::to_vec(&lock).unwrap();

        let mut dng = resized(raw(false), W, H);
        let start = dng.len() - (W * H * 2) as usize;
        for (i, pixel) in dng[start..].chunks_exact_mut(2).enumerate() {
            let sample = match (i % 2, (i / W as usize) % 2) {
                (0, 0) => 25_000u16,
                (1, 1) => 12_000,
                _ => 17_000,
            };
            pixel.copy_from_slice(&sample.to_le_bytes());
        }
        Fixture::with_services(DevelopHost::default(), false, &dng, 64 << 20, Some(policy))
    }

    fn seed_face_cache(fx: &Fixture) {
        use literaw_core::{compare::SourceFrame, geom::GeomMap, params::DevelopParams};
        let mut landmarks: Vec<_> =
            include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj")
                .lines()
                .filter_map(|line| line.strip_prefix("v "))
                .map(|line| {
                    let mut xyz = line
                        .split_ascii_whitespace()
                        .map(|v| v.parse::<f32>().unwrap());
                    Point3N {
                        x: 0.5 + 0.047 * xyz.next().unwrap(),
                        y: 0.49 - 0.038 * xyz.next().unwrap(),
                        z: 0.0,
                    }
                })
                .collect();
        landmarks.extend([landmarks[33]; 5]);
        landmarks.extend([landmarks[263]; 5]);
        let face = Face {
            face_id: FaceId(1),
            bbox: RectN {
                x: 0.13,
                y: 0.15,
                w: 0.74,
                h: 0.74,
            },
            score: 1.0,
            presence: Some(1.0),
            keypoints: Keypoints6([PointN { x: 0.5, y: 0.5 }; 6]),
            landmarks: Some(landmarks.into_boxed_slice().try_into().ok().unwrap()),
            iod_px: 46.0,
            face_w_px: 116.0,
            face_h_px: 142.0,
            pose: Pose {
                yaw_deg: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
            },
            quality: FaceQuality::default(),
            roi_passes: 1,
        };
        let models = MODELS.map(|id| {
            let dir = fx.dir.path().join("models").join(id).join("1.0.0");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("fixture.onnx"), MODEL).unwrap();
            format!("{id}@1.0.0")
        });
        let map = GeomMap::of_image(
            &DevelopParams::default().geometry,
            &SourceFrame {
                size: (W, H),
                exif: 6,
                focal_35mm: None,
            },
            None,
        );
        let lens = analysis_lens_hash(&map);
        let hash = literaw_core::raw::fast_hash_file(&fx.dir.path().join("test.dng"))
            .unwrap()
            .0;
        let context = analysis_ctx_hash(
            default_registry().get(NodeId("A01")).unwrap(),
            &hash,
            6,
            &lens,
        );
        let key = face_cache_key(
            &face_params_hash(&FaceOptions::default()),
            &context,
            &models.each_ref().map(String::as_str),
            FACE_IMPL_VERSION,
        );
        let faces = FaceSet {
            faces: vec![face],
            space: AnalysisSpace {
                width_px_full: H,
                height_px_full: W,
                orientation: 6,
                lens_profile_hash: lens,
            },
            rejected_count: 0,
            models: models.into(),
            precision: Precision::Fp32,
            provider_class: ProviderClass::Cpu,
            impl_version: FACE_IMPL_VERSION,
            timings_ms: FaceTimings::default(),
        };
        AiResultCache::open(
            fx.dir.path().join("ai"),
            fx.dir.path().join("index.db"),
            16 << 20,
        )
        .unwrap()
        .store(&key, &encode_face_set(&faces));
    }

    fn analyze(fx: &Fixture, session: &Value) -> Result<Value, String> {
        let result = fx
            .invoke("ret_analyze_faces", json!({"sessionId": session}))
            .unwrap();
        let Some(id) = result.get("jobId") else {
            return Ok(result);
        };
        loop {
            match fx.exports.recv_timeout(WAIT).unwrap() {
                JobEvent::Done(done) if done.job_id.0 == *id => return Ok(done.summary),
                JobEvent::Failed(failed) if failed.job_id.0 == *id => {
                    return Err(failed.error.code.as_str().to_owned());
                }
                _ => {}
            }
        }
    }

    // TC-INT-SKIN-001 — real open, A02/A03 and automatic layer with the startup state.
    #[test]
    fn production_retouch_open_analyze_apply_close() {
        use literaw_app::ipc::retouch_faces::FaceIpcState;
        let fx = fixture();
        seed_face_cache(&fx);
        let open = fx.open(&fx.raw_id);
        let id = &open["sessionId"];
        let sid = id.as_str().unwrap();
        assert_eq!(
            analyze(&fx, id).unwrap()["faces"][0]["faceId"],
            "0000000000000001"
        );
        let state = fx.app.state::<Arc<FaceIpcState>>();
        let applied = fx
            .invoke(
                "ret_apply_auto",
                json!({"sessionId": id, "level": "natural"}),
            )
            .unwrap();
        assert!(
            !applied["layerIds"].as_array().unwrap().is_empty(),
            "{applied}"
        );
        assert!(
            fx.app
                .state::<literaw_app::ipc::retouch_faces::RetouchAnalysisStore>()
                .get(&fx.raw_id)
                .is_some()
        );
        let session = fx.app.state::<SessionRegistry>().get(sid).unwrap();
        let deadline = Instant::now() + WAIT;
        let metrics = loop {
            let metrics = session.skin_metrics();
            if !metrics.faces.is_empty() || Instant::now() > deadline {
                break metrics;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(metrics.faces.len(), 1, "the real backend measured the face");
        assert_eq!(
            metrics.liquify.len(),
            1,
            "the real backend measured liquify for the face"
        );
        let faces = state.require_faces(sid).unwrap();
        let overlay = session
            .liquify_overlay(&faces.faces, "0000000000000001")
            .unwrap();
        assert!(!overlay.ellipse_points.is_empty());
        let jobs = fx.app.state::<JobRegistry>();
        let blemish = session
            .blemish_detect(
                &jobs,
                &faces.faces,
                literaw_app::ipc::retouch_blemish::DetectOptions {
                    sensitivity: 50,
                    keep_moles: true,
                    keep_freckles: true,
                },
                None,
            )
            .unwrap();
        if let literaw_app::ipc::retouch_blemish::BlemishDetectResponse::Job { job_id } = blemish {
            loop {
                match fx.exports.recv_timeout(WAIT).unwrap() {
                    JobEvent::Done(done) if done.job_id == job_id => {
                        assert!(done.summary["detectionId"].as_str().is_some());
                        break;
                    }
                    JobEvent::Failed(failed) if failed.job_id == job_id => {
                        panic!("blemish detect failed: {:?}", failed.error);
                    }
                    _ => {}
                }
            }
        }
        drop(session);
        fx.invoke(
            "dev_set_params",
            json!({"sessionId": id, "patch": {"geometry": {"rotate": 90}}}),
        )
        .unwrap();
        assert_eq!(
            state.require_faces(sid).unwrap_err().code.as_str(),
            "E_INVALID_STATE"
        );
        assert!(
            fx.app
                .state::<literaw_app::ipc::retouch_faces::RetouchAnalysisStore>()
                .get(&fx.raw_id)
                .is_none()
        );
        fx.close(id);
        assert_eq!(
            state.require_faces(sid).unwrap_err().code.as_str(),
            "E_NOT_FOUND"
        );
    }

    // TC-INT-SKIN-001 — absent mandatory A02 model completes the job with the documented error.
    #[test]
    fn production_retouch_missing_model_keeps_preview_available() {
        let fx = fixture();
        let open = fx.open(&fx.raw_id);
        let id = &open["sessionId"];
        assert_eq!(analyze(&fx, id), Err("E_MODEL_REQUIRED".into()));
        let error = fx
            .invoke(
                "ret_apply_auto",
                json!({"sessionId": id, "level": "natural"}),
            )
            .unwrap_err();
        assert_eq!(error["code"], "E_MODEL_REQUIRED");
        fx.first_final(id);
        fx.close(id);
    }
}
