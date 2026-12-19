//! Mode C1 (QOI) and C2 (JPEG q92) sinks served over `literaw://frame/{session}/{gen}`
//! (REQ-F02-07, REQ-F02-13; event payload per `contracts/preview-sink.md` §3).
//!
//! `present` only copies the pixels; encoding runs on its own thread so the render thread is not
//! blocked (contract invariant 4). Frames still queued when a newer one arrives are skipped.

use std::collections::VecDeque;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use serde::Serialize;

use super::{FrameHandle, FramePixels, PreviewSink, SinkCaps, SinkError, SinkKind};

/// URI scheme of the frame protocol (`http://literaw.localhost` on WebView2).
pub const PROTOCOL_SCHEME: &str = "literaw";
/// JPEG quality of Mode C2.
pub const JPEG_QUALITY: i32 = 92;
/// Encoded frames kept for the UI to fetch; older ones are evicted.
const KEPT_FRAMES: usize = 4;

/// Frame encoding of the protocol sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// Mode C1: lossless QOI.
    Qoi,
    /// Mode C2: JPEG q92, 4:2:0 (lossy, exempt from the pixel check).
    Jpeg,
}

impl Codec {
    const fn content_type(self) -> &'static str {
        match self {
            Self::Qoi => "image/qoi",
            Self::Jpeg => "image/jpeg",
        }
    }
}

/// `dev://preview-frame` payload for C1/C2.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlEvent {
    /// Preview session.
    pub session_id: String,
    /// Frame generation (`gen` on the wire).
    #[serde(rename = "gen")]
    pub frame_gen: u32,
    /// Parameters version.
    pub params_version: u64,
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Pyramid level.
    pub level: u8,
    /// Settled frame.
    #[serde(rename = "final")]
    pub is_final: bool,
    /// `literaw://frame/{session}/{gen}`.
    pub url: String,
    /// Time spent encoding this frame (benchmark stage `encode_or_copy_ms`).
    pub encode_ms: f64,
}

/// Delivers a [`UrlEvent`] to the UI.
pub type Notify = Box<dyn Fn(&UrlEvent) -> Result<(), SinkError> + Send>;

/// Protocol response, independent of the webview that serves it.
#[derive(Debug)]
pub struct FrameResponse {
    /// HTTP status.
    pub status: u16,
    /// Response headers.
    pub headers: [(&'static str, &'static str); 3],
    /// Encoded frame (empty on 404).
    pub body: Vec<u8>,
}

type Stored = (String, u32, Codec, Vec<u8>);

/// Encoded frames shared between the encoder thread and the protocol handler.
#[derive(Debug, Clone, Default)]
pub struct FrameStore(Arc<Mutex<VecDeque<Stored>>>);

impl FrameStore {
    fn insert(&self, frame: Stored) {
        let mut q = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if q.len() == KEPT_FRAMES {
            q.pop_front();
        }
        q.push_back(frame);
    }

    /// Answers a request path `/frame/{session}/{gen}`.
    #[must_use]
    pub fn respond(&self, path: &str) -> FrameResponse {
        let found = path
            .strip_prefix("/frame/")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(sid, g)| Some((sid, g.parse::<u32>().ok()?)))
            .and_then(|(sid, g)| {
                let q = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                q.iter()
                    .rev()
                    .find(|f| f.0 == sid && f.1 == g)
                    .map(|f| (f.2, f.3.clone()))
            });
        let (status, content_type, body) = match found {
            Some((codec, body)) => (200, codec.content_type(), body),
            None => (404, "text/plain", Vec::new()),
        };
        FrameResponse {
            status,
            headers: [
                ("Content-Type", content_type),
                ("Cache-Control", "no-store"),
                // The page origin (`tauri.localhost`) differs from the scheme's origin.
                ("Access-Control-Allow-Origin", "*"),
            ],
            body,
        }
    }
}

/// Encodes tightly packed RGBA8.
///
/// # Errors
/// [`SinkError::Io`] if the dimensions do not match the buffer or the encoder fails.
pub fn encode(codec: Codec, rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, SinkError> {
    match codec {
        Codec::Qoi => {
            qoi::encode_to_vec(rgba, width, height).map_err(|e| SinkError::Io(e.to_string()))
        }
        Codec::Jpeg => encode_jpeg(rgba, width, height),
    }
}

/// Mode C2 is Windows-only in the spike (AC-F02-09 asks WSLg for C1/C3 only).
#[cfg(not(windows))]
fn encode_jpeg(_rgba: &[u8], _width: u32, _height: u32) -> Result<Vec<u8>, SinkError> {
    Err(SinkError::Unsupported("JPEG (Mode C2) is Windows-only"))
}

#[cfg(windows)]
fn encode_jpeg(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, SinkError> {
    let io = |e: turbojpeg::Error| SinkError::Io(e.to_string());
    let (w, h) = (width as usize, height as usize);
    if rgba.len() != w * h * 4 {
        return Err(SinkError::Io("buffer size does not match frame".into()));
    }
    let mut c = turbojpeg::Compressor::new().map_err(io)?;
    c.set_quality(JPEG_QUALITY).map_err(io)?;
    c.set_subsamp(turbojpeg::Subsamp::Sub2x2).map_err(io)?;
    c.compress_to_vec(turbojpeg::Image {
        pixels: rgba,
        width: w,
        pitch: w * 4,
        height: h,
        format: turbojpeg::PixelFormat::RGBA,
    })
    .map_err(io)
}

struct Job {
    event: UrlEvent,
    rgba: Vec<u8>,
}

/// C1/C2 [`PreviewSink`]: copy on the render thread, encode + publish on a worker thread.
#[derive(Debug)]
pub struct ProtocolSink {
    codec: Codec,
    tx: Option<mpsc::Sender<Job>>,
    worker: Option<JoinHandle<()>>,
}

impl ProtocolSink {
    /// Starts the encoder thread.
    ///
    /// # Errors
    /// [`SinkError::Io`] if the thread cannot be spawned.
    pub fn new(codec: Codec, store: FrameStore, notify: Notify) -> Result<Self, SinkError> {
        let (tx, rx) = mpsc::channel::<Job>();
        let worker = std::thread::Builder::new()
            .name("spike-encode".to_owned())
            .spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        job = newer;
                    }
                    let Job { mut event, rgba } = job;
                    let t = Instant::now();
                    let res = encode(codec, &rgba, event.w, event.h).and_then(|bytes| {
                        event.encode_ms = t.elapsed().as_secs_f64() * 1000.0;
                        store.insert((event.session_id.clone(), event.frame_gen, codec, bytes));
                        notify(&event)
                    });
                    if let Err(err) = res {
                        tracing::warn!(gen = event.frame_gen, %err, "frame dropped");
                    }
                }
            })
            .map_err(|e| SinkError::Io(e.to_string()))?;
        Ok(Self {
            codec,
            tx: Some(tx),
            worker: Some(worker),
        })
    }
}

impl Drop for ProtocolSink {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl PreviewSink for ProtocolSink {
    fn caps(&self) -> SinkCaps {
        SinkCaps {
            kind: match self.codec {
                Codec::Qoi => SinkKind::ProtocolQoi,
                Codec::Jpeg => SinkKind::ProtocolJpeg,
            },
            max_w: 3840,
            max_h: 2160,
            zero_copy_gpu: false,
            bit_exact: self.codec == Codec::Qoi,
        }
    }

    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError> {
        let FramePixels::CpuRgba8(px) = frame.pixels else {
            return Err(SinkError::Unsupported("protocol sink needs CPU pixels"));
        };
        let row = frame.width as usize * 4;
        let (stride, height) = (frame.stride as usize, frame.height as usize);
        if row == 0 || stride < row || px.len() < stride * height {
            return Err(SinkError::Io("frame buffer too small".into()));
        }
        let mut rgba = Vec::with_capacity(row * height);
        for line in px.chunks(stride).take(height) {
            rgba.extend_from_slice(&line[..row]);
        }
        let sid = &frame.session_id.0;
        let event = UrlEvent {
            session_id: sid.clone(),
            frame_gen: frame.frame_gen,
            params_version: frame.params_version,
            w: frame.width,
            h: frame.height,
            level: frame.level,
            is_final: frame.is_final,
            url: format!("{PROTOCOL_SCHEME}://frame/{sid}/{}", frame.frame_gen),
            encode_ms: 0.0,
        };
        self.tx
            .as_ref()
            .and_then(|tx| tx.send(Job { event, rgba }).ok())
            .ok_or_else(|| SinkError::Io("encoder thread gone".into()))
    }

    fn release(&mut self, _slot: u8) {}

    fn resize(&mut self, _width: u32, _height: u32) -> Result<(), SinkError> {
        Ok(())
    }
}

/// Registers `literaw://` on a Tauri app.
#[cfg(feature = "tauri-app")]
pub fn register<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
    store: FrameStore,
) -> tauri::Builder<R> {
    builder.register_uri_scheme_protocol(PROTOCOL_SCHEME, move |_ctx, request| {
        let res = store.respond(request.uri().path());
        let mut out = tauri::http::Response::new(res.body);
        *out.status_mut() = tauri::http::StatusCode::from_u16(res.status)
            .unwrap_or(tauri::http::StatusCode::INTERNAL_SERVER_ERROR);
        for (k, v) in res.headers {
            out.headers_mut()
                .insert(k, tauri::http::HeaderValue::from_static(v));
        }
        out
    })
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_lossless
)]
mod tests {
    use super::*;

    // Same formulas as `ui/tests/qoi.test.ts`.
    fn images() -> [(&'static str, u32, u32, Vec<u8>); 3] {
        let make = |w: u32, h: u32, f: fn(u32, u32) -> [u8; 4]| -> Vec<u8> {
            (0..h)
                .flat_map(|y| (0..w).flat_map(move |x| f(x, y)))
                .collect()
        };
        [
            (
                "gradient",
                64,
                48,
                make(64, 48, |x, y| [x as u8, y as u8, (x + y) as u8, 255]),
            ),
            (
                "noise",
                31,
                17,
                make(31, 17, |x, y| {
                    let v = (y * 31 + x).wrapping_mul(0x9E37_79B1);
                    v.to_le_bytes()
                }),
            ),
            (
                "flat",
                200,
                3,
                make(200, 3, |x, _| {
                    if x < 150 {
                        [10, 20, 30, 255]
                    } else {
                        [(x % 3) as u8 * 90, 0, 0, 255]
                    }
                }),
            ),
        ]
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../ui/tests/fixtures/{name}.qoi"))
    }

    // TC-UNIT-SPKPRV-003 (QOI, Rust half): the committed fixtures decoded by the JS test are
    // exactly what this encoder produces.
    #[test]
    fn qoi_fixtures_match_encoder() {
        for (name, w, h, px) in images() {
            let bytes = encode(Codec::Qoi, &px, w, h).expect("encode");
            assert_eq!(
                std::fs::read(fixture(name)).expect("fixture"),
                bytes,
                "{name}"
            );
        }
    }

    #[test]
    #[ignore = "rewrites the committed QOI fixtures; run only after changing `images()`"]
    fn write_qoi_fixtures() {
        for (name, w, h, px) in images() {
            let path = fixture(name);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture dir");
            std::fs::write(path, encode(Codec::Qoi, &px, w, h).expect("encode")).expect("write");
        }
    }

    // TC-INT-SPKPRV-007 (static half): CSP adds only the `literaw` scheme to img/connect.
    #[test]
    fn csp_only_adds_literaw() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).expect("conf");
        let csp = conf["app"]["security"]["csp"].as_str().expect("csp");
        assert_eq!(
            csp,
            "default-src 'self'; img-src 'self' blob: data: literaw: http://literaw.localhost; \
             connect-src 'self' ipc: http://ipc.localhost literaw: http://literaw.localhost; \
             style-src 'self' 'unsafe-inline'; script-src 'self'"
        );
    }

    fn frame<'a>(sid: &'a super::super::SessionId, g: u32, px: &'a [u8]) -> FrameHandle<'a> {
        FrameHandle {
            session_id: sid,
            frame_gen: g,
            params_version: u64::from(g),
            level: 0,
            is_final: true,
            width: 16,
            height: 8,
            stride: 16 * 4 + 8,
            dirty: None,
            pixels: FramePixels::CpuRgba8(px),
        }
    }

    #[test]
    fn present_publishes_url_and_serves_no_store() {
        let codecs: &[Codec] = if cfg!(windows) {
            &[Codec::Qoi, Codec::Jpeg]
        } else {
            &[Codec::Qoi]
        };
        for &codec in codecs {
            let store = FrameStore::default();
            let (tx, rx) = mpsc::channel();
            let notify: Notify = Box::new(move |ev| {
                tx.send(ev.clone())
                    .map_err(|e| SinkError::Io(e.to_string()))
            });
            let mut sink = ProtocolSink::new(codec, store.clone(), notify).expect("sink");
            let sid = super::super::SessionId::default();
            let px = vec![200_u8; (16 * 4 + 8) * 8];
            sink.present(frame(&sid, 7, &px)).expect("present");
            let ev = rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("event");
            assert_eq!(ev.url, "literaw://frame/spike-0/7");

            let res = store.respond("/frame/spike-0/7");
            assert_eq!(res.status, 200);
            assert!(res.headers.contains(&("Cache-Control", "no-store")));
            match codec {
                Codec::Qoi => {
                    let (hdr, out) = qoi::decode_to_vec(&res.body).expect("decode");
                    assert_eq!((hdr.width, hdr.height), (16, 8));
                    assert!(out.iter().all(|&b| b == 200), "stride padding leaked");
                }
                Codec::Jpeg => assert_eq!(&res.body[..2], &[0xFF, 0xD8]),
            }
            for bad in ["/frame/spike-0/8", "/frame/other/7", "/frame/spike-0", "/"] {
                assert_eq!(store.respond(bad).status, 404, "{bad}");
            }
        }
    }

    #[test]
    fn store_keeps_only_newest_frames() {
        let store = FrameStore::default();
        for g in 0..10 {
            store.insert(("s".into(), g, Codec::Qoi, vec![1]));
        }
        assert_eq!(store.respond("/frame/s/5").status, 404);
        assert_eq!(store.respond("/frame/s/6").status, 200);
    }

    #[test]
    fn undersized_buffer_is_rejected() {
        let notify: Notify = Box::new(|_| Ok(()));
        let mut sink = ProtocolSink::new(Codec::Qoi, FrameStore::default(), notify).expect("sink");
        let sid = super::super::SessionId::default();
        assert!(sink.present(frame(&sid, 1, &[0; 16])).is_err());
    }
}

#[cfg(all(test, windows))]
#[allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::too_many_lines
)]
mod live {
    // TC-INT-SPKPRV-007 + S1/R2 of C1/C2 on a live WebView2 runtime. The page runs the real
    // harness modules (`runBenchmark`, FrameSource adapters, WebGL2 view) under the CSP of
    // `tauri.conf.json`; frames come from the real render scheduler. Only the Tauri host is
    // replaced: input and events travel over WebView2 web messages, not Tauri IPC.
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::process::Command;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, CreateCoreWebView2Environment, ICoreWebView2,
        ICoreWebView2Environment,
    };
    use webview2_com::{
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, WebMessageReceivedEventHandler,
        WebResourceRequestedEventHandler,
    };
    use windows::Win32::Foundation::{E_FAIL, RECT};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR, w};

    use super::*;
    use crate::barcode::BarcodeConfig;
    use crate::renderer::{RendererConfig, WgpuBackendChoice};
    use crate::scheduler::{FrameRequest, RenderScheduler, SchedulerConfig};
    use crate::telemetry::{SpanRecorder, compute_dist};

    const WIDTH: u32 = 2560; // R2
    const HEIGHT: u32 = 1440;
    const GPU_LOAD_MS: f64 = 8.0;

    const INDEX: &str = r#"<!doctype html><meta charset="utf-8">
<style>canvas{max-width:100%}</style><canvas id="c"></canvas>
<script type="module" src="/main.js"></script>"#;

    const MAIN_JS: &str = r#"
import { runBenchmark } from "/lib/benchRunner";
import { WebGl2PreviewView } from "/lib/glView";
import { QoiFrameSource } from "/lib/frameSource/qoi";
import { JpegFrameSource } from "/lib/frameSource/jpeg";
const send = (m) => chrome.webview.postMessage(JSON.stringify(m));
const raf = () => new Promise((r) => requestAnimationFrame(r));
async function refreshHz() {
  const d = []; let last = await raf();
  for (let i = 0; i < 60; i++) { const t = await raf(); d.push(t - last); last = t; }
  return Math.round(1000 / d.sort((a, b) => a - b)[30]);
}
async function run({ mode, env, inputs, validation }) {
  let blocked = false;
  try { await fetch("https://example.com/"); } catch { blocked = true; }
  globalThis.spikeEnv = { ...env, refresh_hz: await refreshHz() };
  const source = mode === "C1" ? new QoiFrameSource() : new JpegFrameSource();
  const out = await runBenchmark(
    { mode, scenario: "S1", width: env.width, height: env.height, machine: "M-A",
      gpuLoadMs: env.gpu_load_ms, inputs, rateHz: 60, validationMode: validation,
      pixelExactCheck: mode === "C1", sessionId: "spike-0",
      dispatchInput: (gen, final) => send({ t: "input", gen, final }) },
    source, new WebGl2PreviewView(document.getElementById("c")));
  send({ t: "result", blocked, result: out.result, errors: out.schemaValidation.errors });
}
addEventListener("error", (e) => send({ t: "error", message: String(e.message) }));
addEventListener("unhandledrejection", (e) => send({ t: "error", message: String(e.reason) }));
chrome.webview.addEventListener("message", (e) => {
  if (e.data.type === "start") run(e.data);
});
send({ t: "ready" });
"#;

    const CORE_STUB: &str = r#"
export const convertFileSrc = (path, scheme) => `http://${scheme}.localhost/${path}`;
export function invoke(cmd) {
  if (cmd === "spike_get_env") return Promise.resolve(globalThis.spikeEnv);
  if (cmd !== "spike_finish_run") return Promise.reject(new Error(cmd));
  return new Promise((resolve) => {
    const h = (e) => {
      if (e.data.type !== "summary") return;
      chrome.webview.removeEventListener("message", h);
      resolve(e.data.summary);
    };
    chrome.webview.addEventListener("message", h);
    chrome.webview.postMessage(JSON.stringify({ t: "finish" }));
  });
}
"#;

    const EVENT_STUB: &str = r#"
export async function listen(_name, cb) {
  const h = (e) => { if (e.data.type === "preview") cb({ payload: e.data.ev }); };
  chrome.webview.addEventListener("message", h);
  return () => chrome.webview.removeEventListener("message", h);
}
"#;

    /// Serves a `ui/src/lib` TypeScript module with types stripped by Node.
    fn module(path: &str) -> Option<Vec<u8>> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ui/src")
            .join(format!("{}.ts", path.trim_start_matches('/')));
        let script = "process.stdout.write(require('module').stripTypeScriptTypes(require('fs').readFileSync(process.argv[1],'utf8')))";
        let out = Command::new("node")
            .args(["-e", script])
            .arg(file)
            .output()
            .expect("node");
        if !out.status.success() {
            eprintln!("{path}: {}", String::from_utf8_lossy(&out.stderr));
            return None;
        }
        let js = String::from_utf8(out.stdout)
            .expect("utf8")
            .replace("\"@tauri-apps/api/core\"", "\"/stub/core\"")
            .replace("\"@tauri-apps/api/event\"", "\"/stub/event\"");
        Some(js.into_bytes())
    }

    fn csp() -> String {
        let conf: Value =
            serde_json::from_str(include_str!("../../tauri.conf.json")).expect("conf");
        conf["app"]["security"]["csp"]
            .as_str()
            .expect("csp")
            .to_owned()
    }

    /// Answers one intercepted request as `(status, headers, body)`.
    fn route(uri: &str, store: &FrameStore) -> (u16, String, Vec<u8>) {
        if let Some(rest) = uri.strip_prefix("http://literaw.localhost") {
            let res = store.respond(rest);
            let headers = res
                .headers
                .iter()
                .map(|(k, v)| format!("{k}: {v}\r\n"))
                .collect();
            return (res.status, headers, res.body);
        }
        let path = uri
            .strip_prefix("http://tauri.localhost")
            .unwrap_or_default();
        let js = |body: &str| Some(("text/javascript", body.as_bytes().to_vec()));
        let found = match path {
            "/index.html" => Some(("text/html", INDEX.as_bytes().to_vec())),
            "/main.js" => js(MAIN_JS),
            "/stub/core" => js(CORE_STUB),
            "/stub/event" => js(EVENT_STUB),
            p if p.starts_with("/lib/") => module(p).map(|b| ("text/javascript", b)),
            _ => None,
        };
        match found {
            Some((ct, body)) => (
                200,
                format!(
                    "Content-Type: {ct}\r\nContent-Security-Policy: {}\r\n",
                    csp()
                ),
                body,
            ),
            None => (404, String::new(), Vec::new()),
        }
    }

    fn pump() {
        let mut msg = MSG::default();
        // SAFETY: standard message pump on the thread that owns the window and WebView2.
        unsafe {
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
    }

    fn post(webview: &ICoreWebView2, msg: &Value) {
        let json = HSTRING::from(msg.to_string());
        // SAFETY: UI-thread COM call; `json` outlives it.
        unsafe { webview.PostWebMessageAsJson(PCWSTR(json.as_ptr())) }.expect("post");
    }

    struct Browser {
        webview: ICoreWebView2,
        messages: mpsc::Receiver<Value>,
        requested: mpsc::Receiver<String>,
    }

    fn open_browser(store: FrameStore) -> Browser {
        // SAFETY: test thread becomes the STA UI thread that owns the window and WebView2.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .expect("CoInitializeEx");
        // Visible and topmost: an occluded window throttles requestAnimationFrame.
        // SAFETY: predefined STATIC class, no parent; the window lives until process exit.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                w!("STATIC"),
                w!("spike-mode-c"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                0,
                0,
                1280,
                800,
                None,
                None,
                None,
                None,
            )
        }
        .expect("hwnd");

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(|handler| {
                // SAFETY: async create on the STA thread; completion arrives via the pump.
                unsafe { CreateCoreWebView2Environment(&handler) }
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, env| {
                hr?;
                tx.send(env).map_err(|_| E_FAIL.into())
            }),
        )
        .expect("environment");
        let env: ICoreWebView2Environment = rx.recv().expect("env").expect("env present");

        let (tx, rx) = mpsc::channel();
        let env2 = env.clone();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                // SAFETY: `hwnd` is a live window owned by this thread.
                unsafe { env2.CreateCoreWebView2Controller(hwnd, &handler) }
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |hr, c| {
                hr?;
                tx.send(c).map_err(|_| E_FAIL.into())
            }),
        )
        .expect("controller");
        let controller = rx.recv().expect("ctl").expect("ctl present");
        // SAFETY: UI-thread COM calls on live objects.
        let webview = unsafe {
            controller
                .SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 1264,
                    bottom: 760,
                })
                .expect("bounds");
            controller.CoreWebView2().expect("webview")
        };
        // The controller must outlive the test body.
        std::mem::forget(controller);

        let (msg_tx, messages) = mpsc::channel::<Value>();
        let on_message = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut s = PWSTR::null();
                // SAFETY: out-param CoTaskMem string, freed by `take_pwstr`.
                unsafe { args.TryGetWebMessageAsString(&raw mut s) }?;
                if let Ok(v) = serde_json::from_str(&webview2_com::take_pwstr(s)) {
                    let _ = msg_tx.send(v);
                }
            }
            Ok(())
        }));
        let (uri_tx, requested) = mpsc::channel::<String>();
        let on_request = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut s = PWSTR::null();
            // SAFETY: UI-thread COM calls; the URI string is freed by `take_pwstr`.
            unsafe { args.Request()?.Uri(&raw mut s) }?;
            let uri = webview2_com::take_pwstr(s);
            let (status, headers, body) = route(&uri, &store);
            let _ = uri_tx.send(uri);
            let headers = HSTRING::from(headers);
            // SAFETY: the stream copies `body`; `headers` outlives the call.
            unsafe {
                let stream = SHCreateMemStream(Some(&body));
                let response = env.CreateWebResourceResponse(
                    stream.as_ref(),
                    i32::from(status),
                    w!("spike"),
                    PCWSTR(headers.as_ptr()),
                )?;
                args.SetResponse(&response)?;
            }
            Ok(())
        }));
        let mut token = 0_i64;
        // SAFETY: UI-thread COM calls on live objects.
        unsafe {
            webview
                .add_WebMessageReceived(&on_message, &raw mut token)
                .expect("message handler");
            webview
                .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
                .expect("filter");
            webview
                .add_WebResourceRequested(&on_request, &raw mut token)
                .expect("request handler");
        }
        Browser {
            webview,
            messages,
            requested,
        }
    }

    /// One S1 run; returns the page's `result` message.
    fn run(browser: &Browser, store: &FrameStore, codec: Codec, validation: bool) -> Value {
        let inputs = if validation { 300 } else { 600 };
        let recorder = SpanRecorder::new();
        let (ev_tx, ev_rx) = mpsc::channel::<UrlEvent>();
        let notify: Notify = Box::new(move |ev| {
            ev_tx
                .send(ev.clone())
                .map_err(|e| SinkError::Io(e.to_string()))
        });
        let sink = ProtocolSink::new(codec, store.clone(), notify).expect("sink");
        let scheduler = RenderScheduler::spawn_with_recorder(
            SchedulerConfig {
                renderer: RendererConfig {
                    width: WIDTH,
                    height: HEIGHT,
                    backend: WgpuBackendChoice::from_env(),
                    adapter_filter: RendererConfig::adapter_filter_from_env(),
                    gpu_load_ms: GPU_LOAD_MS,
                    gpu_load_pixels: 4_000_000,
                    barcode: BarcodeConfig::default(),
                    device_lost_at: None,
                },
                session_id: "spike-0".into(),
            },
            Box::new(sink),
            Some(recorder.clone()),
        )
        .expect("scheduler");
        let adapter = scheduler.adapter_summary().clone();
        let mut scheduler = Some(scheduler);
        let mut encode_ms = Vec::new();
        let start = json!({
            "type": "start",
            "mode": if codec == Codec::Qoi { "C1" } else { "C2" },
            "inputs": inputs,
            "validation": validation,
            "env": {
                "os": "windows",
                "os_build": os_build(),
                "gpu": adapter.name,
                "gpu_driver": format!("{} {}", adapter.driver, adapter.driver_info),
                "wgpu_backend": adapter.wgpu_backend.to_lowercase(),
                "webview": crate::sink::shared_buffer::webview2::runtime_version()
                    .expect("WebView2 runtime"),
                "width": WIDTH,
                "height": HEIGHT,
                "gpu_load_ms": GPU_LOAD_MS,
            },
        });

        let url = HSTRING::from("http://tauri.localhost/index.html");
        // SAFETY: UI-thread COM call; `url` outlives it.
        unsafe { browser.webview.Navigate(PCWSTR(url.as_ptr())) }.expect("navigate");
        let t0 = Instant::now();
        loop {
            assert!(t0.elapsed() < Duration::from_mins(3), "run timed out");
            pump();
            while let Ok(ev) = ev_rx.try_recv() {
                encode_ms.push(ev.encode_ms);
                post(&browser.webview, &json!({ "type": "preview", "ev": ev }));
            }
            while let Ok(m) = browser.messages.try_recv() {
                match m["t"].as_str() {
                    Some("ready") => post(&browser.webview, &start),
                    Some("input") => {
                        let g = m["gen"].as_u64().expect("gen") as u32;
                        scheduler
                            .as_ref()
                            .expect("running")
                            .submit(FrameRequest::new(g, u64::from(g), m["final"] == true));
                    }
                    Some("finish") => {
                        let s = scheduler.take().expect("running");
                        s.wait_idle(Duration::from_secs(30)).expect("idle");
                        let stats = s.shutdown().expect("shutdown");
                        let mut stages =
                            serde_json::to_value(recorder.export().summary).expect("stages");
                        stages["encode_or_copy_ms"] =
                            serde_json::to_value(compute_dist(&encode_ms)).expect("dist");
                        stages
                            .as_object_mut()
                            .expect("object")
                            .retain(|_, v| !v.is_null());
                        post(
                            &browser.webview,
                            &json!({ "type": "summary", "summary": {
                                "frames_dropped_error": stats.frames_dropped_error,
                                "stages": stages,
                            }}),
                        );
                    }
                    Some("result") => return m,
                    Some("error") => panic!("page error: {m}"),
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    fn os_build() -> String {
        Command::new("cmd")
            .args(["/c", "ver"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .expect("ver")
    }

    #[test]
    #[ignore = "needs a Windows desktop session, a GPU and Node; takes a few minutes"]
    fn live_s1_r2_c1_c2() {
        let store = FrameStore::default();
        let browser = open_browser(store.clone());
        let mut invalid = Vec::new();
        for codec in [Codec::Qoi, Codec::Jpeg] {
            // Run 0 is the discarded warm-up (plan §2.3); run "V" is the 300-frame validation.
            for label in ["0", "1", "2", "3", "V"] {
                let m = run(&browser, &store, codec, label == "V");
                println!(
                    "MODE_C_RUN {codec:?} run={label} blocked_external={} {}",
                    m["blocked"], m["result"]
                );
                if m["errors"].as_array().is_none_or(|e| !e.is_empty()) {
                    invalid.push(format!("{codec:?} {label}: schema {}", m["errors"]));
                }
                if m["blocked"] != true {
                    invalid.push(format!("{codec:?} {label}: CSP let example.com through"));
                }
                let v = &m["result"]["validation"];
                if label == "V" && (v["bad_frames"] != 0 || v["torn"] != 0 || v["time_travel"] != 0)
                {
                    invalid.push(format!("{codec:?}: validation {v}"));
                }
            }
        }
        let hosts: BTreeSet<String> = browser
            .requested
            .try_iter()
            .map(|u| u.split('/').take(3).collect::<Vec<_>>().join("/"))
            .collect();
        println!("MODE_C_HOSTS {hosts:?}");
        assert!(
            hosts
                .iter()
                .all(|h| h == "http://tauri.localhost" || h == "http://literaw.localhost"),
            "external request: {hosts:?}"
        );
        assert!(invalid.is_empty(), "{invalid:#?}");
    }
}
