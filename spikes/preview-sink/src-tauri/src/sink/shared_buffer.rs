//! Mode B (T-F02-03): WebView2 SharedBuffer ring of 3 slots, created and posted to script once,
//! plus the capability probe that falls back to Mode C3 (REQ-F02-05, REQ-F02-06, AC-F02-04).
//!
//! Slot lifecycle (`contracts/preview-sink.md` §3): `Free → Writing (Rust) → Ready (event sent,
//! JS owns it while uploading) → Free (release)`. Rust never writes a slot that is not `Free`.

use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::Serialize;

use super::{
    FRAME_HEADER_SIZE, FrameHandle, FrameHeader, FramePixels, PreviewSink, Rect, SinkCaps,
    SinkError, SinkKind,
};

/// Ring size (REQ-F02-05: ≥ 3).
pub const RING_SLOTS: usize = 3;
/// Env var that simulates a runtime without SharedBuffer (AC-F02-04).
pub const FORCE_NO_SHAREDBUFFER_ENV: &str = "SPIKE_FORCE_NO_SHAREDBUFFER";
/// Upper bound of the per-frame notification payload (AC-F02-04).
pub const MAX_EVENT_PAYLOAD_BYTES: usize = 256;
/// Tauri event carrying [`SlotEvent`] (`contracts/preview-sink.md` §3).
pub const PREVIEW_FRAME_EVENT: &str = "dev://preview-frame";

const FREE: u8 = 0;
const WRITING: u8 = 1;
const READY: u8 = 2;

/// Lock-free slot states shared between the render thread and the release command.
#[derive(Debug, Default)]
pub struct SlotRing {
    states: [AtomicU8; RING_SLOTS],
}

impl SlotRing {
    /// Claims a `Free` slot for writing; `None` when all slots are busy.
    pub fn acquire(&self) -> Option<u8> {
        (0_u8..).zip(&self.states).find_map(|(i, s)| {
            s.compare_exchange(FREE, WRITING, Ordering::AcqRel, Ordering::Relaxed)
                .ok()
                .map(|_| i)
        })
    }

    /// Marks a `Writing` slot `Ready` (owned by JS until [`Self::release`]).
    pub fn publish(&self, slot: u8) {
        self.transition(slot, WRITING, READY);
    }

    /// Returns a `Ready` slot to `Free`; returns `false` for unknown or non-`Ready` slots.
    pub fn release(&self, slot: u8) -> bool {
        self.transition(slot, READY, FREE)
    }

    /// Returns a `Writing` slot to `Free` after a failed present.
    fn abort(&self, slot: u8) {
        self.transition(slot, WRITING, FREE);
    }

    fn transition(&self, slot: u8, from: u8, to: u8) -> bool {
        self.states.get(usize::from(slot)).is_some_and(|s| {
            s.compare_exchange(from, to, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        })
    }
}

/// Per-frame notification `{sessionId, gen, paramsVersion, slot, w, h, level, final, dirty?}`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotEvent {
    /// Preview session.
    pub session_id: String,
    /// Frame generation (`gen` on the wire).
    #[serde(rename = "gen")]
    pub frame_gen: u32,
    /// Params version of the mutation.
    pub params_version: u64,
    /// Ring slot holding header + pixels.
    pub slot: u8,
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Pyramid level.
    pub level: u8,
    /// Settled frame flag.
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Optional dirty rect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirty: Option<Rect>,
}

/// Mapped memory of one slot; `_owner` keeps the mapping alive (COM SharedBuffer or a test `Vec`).
pub struct SlotMem {
    ptr: NonNull<u8>,
    len: usize,
    _owner: Box<dyn Send>,
}

// SAFETY: `ptr` points into memory owned by `_owner` (itself `Send`) for `len` bytes; the ring
// state machine gives the render thread exclusive write access while a slot is `Writing`.
unsafe impl Send for SlotMem {}

/// Sends one [`SlotEvent`] to the UI (Tauri emit, or `PostWebMessageAsJson` in the live test).
pub type Notify = Box<dyn FnMut(&SlotEvent) -> Result<(), SinkError> + Send>;

/// Mode B sink: copies `header + pixels` into a free slot and notifies JS with a small event.
pub struct SharedBufferSink {
    session_id: String,
    ring: Arc<SlotRing>,
    slots: Vec<SlotMem>,
    notify: Notify,
}

impl SharedBufferSink {
    /// Wraps `RING_SLOTS` already-created slots.
    ///
    /// # Errors
    /// [`SinkError::Unsupported`] if `slots.len() != RING_SLOTS`.
    pub fn new(session_id: &str, slots: Vec<SlotMem>, notify: Notify) -> Result<Self, SinkError> {
        if slots.len() != RING_SLOTS {
            return Err(SinkError::Unsupported("SharedBuffer ring needs 3 slots"));
        }
        Ok(Self {
            session_id: session_id.to_owned(),
            ring: Arc::new(SlotRing::default()),
            slots,
            notify,
        })
    }

    /// Shared ring handle for the `preview_release_slot` command.
    #[must_use]
    pub fn ring(&self) -> Arc<SlotRing> {
        Arc::clone(&self.ring)
    }
}

impl PreviewSink for SharedBufferSink {
    fn caps(&self) -> SinkCaps {
        SinkCaps {
            kind: SinkKind::SharedBuffer,
            max_w: 3840,
            max_h: 2160,
            zero_copy_gpu: false,
            bit_exact: true,
        }
    }

    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError> {
        let _send_span = tracing::info_span!("send", gen = frame.frame_gen, mode = "B").entered();
        let FramePixels::CpuRgba8(src) = frame.pixels else {
            return Err(SinkError::Unsupported("Mode B needs CPU RGBA8 pixels"));
        };
        let px_len = frame.stride as usize * frame.height as usize;
        let src = src
            .get(..px_len)
            .ok_or_else(|| SinkError::Io(format!("pixel slice shorter than {px_len} B")))?;
        let slot_len = self.slots.first().map_or(0, |m| m.len);
        if FRAME_HEADER_SIZE + px_len > slot_len {
            return Err(SinkError::Io(format!(
                "frame {} B exceeds slot {slot_len} B",
                FRAME_HEADER_SIZE + px_len
            )));
        }
        let header = FrameHeader::from_frame(&frame).encode();

        let slot = self.ring.acquire().ok_or(SinkError::Busy)?;
        let mem = &self.slots[usize::from(slot)];
        // SAFETY: the slot is `Writing`, so JS has released it and nothing else touches it; `mem`
        // stays mapped for `mem.len` bytes while `self` lives and `FRAME_HEADER_SIZE + px_len <= len`.
        let dst = unsafe { std::slice::from_raw_parts_mut(mem.ptr.as_ptr(), mem.len) };
        dst[..FRAME_HEADER_SIZE].copy_from_slice(&header);
        dst[FRAME_HEADER_SIZE..FRAME_HEADER_SIZE + px_len].copy_from_slice(src);

        let ev = SlotEvent {
            session_id: self.session_id.clone(),
            frame_gen: frame.frame_gen,
            params_version: frame.params_version,
            slot,
            w: frame.width,
            h: frame.height,
            level: frame.level,
            is_final: frame.is_final,
            dirty: frame.dirty,
        };
        let payload = serde_json::to_vec(&ev).map_or(usize::MAX, |j| j.len());
        if payload > MAX_EVENT_PAYLOAD_BYTES {
            self.ring.abort(slot);
            return Err(SinkError::Io(format!("event payload {payload} B > 256 B")));
        }
        self.ring.publish(slot);
        (self.notify)(&ev).inspect_err(|_| {
            self.ring.release(slot);
        })
    }

    fn release(&mut self, slot: u8) {
        self.ring.release(slot);
    }

    /// Slots are sized once for the max frame; a larger viewport needs a new ring.
    fn resize(&mut self, width: u32, height: u32) -> Result<(), SinkError> {
        let need = FRAME_HEADER_SIZE + width as usize * height as usize * 4;
        if self.slots.iter().all(|m| m.len >= need) {
            Ok(())
        } else {
            Err(SinkError::Unsupported(
                "viewport larger than SharedBuffer slots",
            ))
        }
    }
}

/// `true` when [`FORCE_NO_SHAREDBUFFER_ENV`] is `1`.
#[must_use]
pub fn force_no_sharedbuffer_from_env() -> bool {
    std::env::var(FORCE_NO_SHAREDBUFFER_ENV).is_ok_and(|v| v == "1")
}

/// Capability probe (REQ-F02-06): returns the Mode B sink, or `Err(fallback_reason)` meaning the
/// caller must use Mode C3 (`SinkKind::ChannelRaw`).
///
/// # Errors
/// The `fallback_reason` string when forced off or when `create` fails.
pub fn probe_mode_b<S>(
    force_off: bool,
    create: impl FnOnce() -> Result<S, SinkError>,
) -> Result<S, String> {
    let reason = if force_off {
        format!("{FORCE_NO_SHAREDBUFFER_ENV}=1")
    } else {
        match create() {
            Ok(sink) => return Ok(sink),
            Err(e) => format!("SharedBuffer unavailable: {e}"),
        }
    };
    tracing::warn!(fallback = "ChannelRaw", fallback_reason = %reason, "Mode B -> C3");
    Err(reason)
}

/// WebView2 COM side of Mode B (Windows only).
#[cfg(windows)]
pub mod webview2 {
    use std::ptr::NonNull;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, GetAvailableCoreWebView2BrowserVersionString,
        ICoreWebView2, ICoreWebView2_17, ICoreWebView2Environment, ICoreWebView2Environment12,
        ICoreWebView2SharedBuffer,
    };
    use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

    use super::{RING_SLOTS, SinkError, SlotMem};

    fn io(e: &windows::core::Error) -> SinkError {
        SinkError::Io(e.to_string())
    }

    /// Installed WebView2 Evergreen runtime version (spec Q7).
    ///
    /// # Errors
    /// [`SinkError::Io`] when no runtime is installed.
    pub fn runtime_version() -> Result<String, SinkError> {
        let mut v = PWSTR::null();
        // SAFETY: null folder selects the installed runtime; `v` is a CoTaskMem string that
        // `take_pwstr` frees.
        unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &raw mut v) }
            .map_err(|e| io(&e))?;
        Ok(webview2_com::take_pwstr(v))
    }

    /// Keeps a SharedBuffer (and so its mapping) alive; no method is called on it after creation.
    struct ComOwner(#[allow(dead_code)] ICoreWebView2SharedBuffer);
    // SAFETY: the buffer is only held for its refcount; the single `Release` on drop is a
    // thread-safe refcount decrement.
    unsafe impl Send for ComOwner {}

    /// Creates [`RING_SLOTS`] SharedBuffers of `slot_bytes` once and posts each to script once
    /// with `{"slot":k}` (read-only for JS). Must run on the WebView2 UI thread.
    ///
    /// # Errors
    /// [`SinkError::Unsupported`] when the runtime lacks `ICoreWebView2Environment12` /
    /// `ICoreWebView2_17`; [`SinkError::Io`] when creation or posting fails.
    pub fn create_ring(
        env: &ICoreWebView2Environment,
        webview: &ICoreWebView2,
        slot_bytes: usize,
    ) -> Result<Vec<SlotMem>, SinkError> {
        let env12: ICoreWebView2Environment12 = env
            .cast()
            .map_err(|_| SinkError::Unsupported("ICoreWebView2Environment12"))?;
        let wv17: ICoreWebView2_17 = webview
            .cast()
            .map_err(|_| SinkError::Unsupported("ICoreWebView2_17"))?;
        (0..RING_SLOTS)
            .map(|slot| {
                let meta = HSTRING::from(format!("{{\"slot\":{slot}}}"));
                let mut ptr = std::ptr::null_mut();
                // SAFETY: COM calls on the UI thread (caller contract); `Buffer` returns a pointer
                // valid for `slot_bytes` while `buf` is alive, and `buf` moves into the `SlotMem`.
                let buf = unsafe {
                    let buf = env12
                        .CreateSharedBuffer(slot_bytes as u64)
                        .map_err(|e| io(&e))?;
                    buf.Buffer(&raw mut ptr).map_err(|e| io(&e))?;
                    wv17.PostSharedBufferToScript(
                        &buf,
                        COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
                        PCWSTR(meta.as_ptr()),
                    )
                    .map_err(|e| io(&e))?;
                    buf
                };
                let ptr = NonNull::new(ptr)
                    .ok_or_else(|| SinkError::Io("SharedBuffer returned null".to_owned()))?;
                tracing::info!(slot, bytes = slot_bytes, "SharedBuffer created and posted");
                Ok(SlotMem {
                    ptr,
                    len: slot_bytes,
                    _owner: Box::new(ComOwner(buf)),
                })
            })
            .collect()
    }
}

/// Attaches Mode B to a Tauri webview via `with_webview` and emits [`PREVIEW_FRAME_EVENT`].
/// Call from a non-main thread (it waits for the main-thread closure).
///
/// # Errors
/// See [`webview2::create_ring`]; [`SinkError::Io`] if the main thread does not answer in 5 s.
#[cfg(all(windows, feature = "tauri-app"))]
pub fn attach_tauri<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    session_id: &str,
    max_w: u32,
    max_h: u32,
) -> Result<SharedBufferSink, SinkError> {
    use tauri::{Emitter, Manager};
    let bytes = FRAME_HEADER_SIZE + max_w as usize * max_h as usize * 4;
    let (tx, rx) = std::sync::mpsc::channel();
    webview
        .with_webview(move |pw| {
            // SAFETY: `with_webview` runs this closure on the WebView2 UI thread.
            let core = unsafe { pw.controller().CoreWebView2() };
            let res = core
                .map_err(|e| SinkError::Io(e.to_string()))
                .and_then(|wv| webview2::create_ring(&pw.environment(), &wv, bytes));
            let _ = tx.send(res);
        })
        .map_err(|e| SinkError::Io(e.to_string()))?;
    let slots = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| SinkError::Io(e.to_string()))??;
    let app = webview.app_handle().clone();
    SharedBufferSink::new(
        session_id,
        slots,
        Box::new(move |ev| {
            app.emit(PREVIEW_FRAME_EVENT, ev)
                .map_err(|e| SinkError::Io(e.to_string()))
        }),
    )
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::type_complexity
)]
mod tests {
    // TC-INT-SPKPRV-003 (platform-independent part: ring, payload, fallback).
    use super::*;
    use std::sync::Mutex;

    fn mem_slots(bytes: usize) -> Vec<SlotMem> {
        (0..RING_SLOTS)
            .map(|_| {
                let mut v = vec![0_u8; bytes];
                let ptr = NonNull::new(v.as_mut_ptr()).expect("vec ptr");
                SlotMem {
                    ptr,
                    len: bytes,
                    _owner: Box::new(v),
                }
            })
            .collect()
    }

    fn slot_bytes(sink: &SharedBufferSink, slot: u8) -> Vec<u8> {
        let m = &sink.slots[usize::from(slot)];
        // SAFETY: test-owned Vec, alive for the sink's lifetime; no concurrent writer.
        unsafe { std::slice::from_raw_parts(m.ptr.as_ptr(), m.len) }.to_vec()
    }

    fn frame(g: u32, px: &[u8], w: u32, h: u32) -> FrameHandle<'_> {
        static SID: std::sync::OnceLock<super::super::SessionId> = std::sync::OnceLock::new();
        FrameHandle {
            session_id: SID.get_or_init(Default::default),
            frame_gen: g,
            params_version: u64::from(g) * 10,
            level: 0,
            is_final: g.is_multiple_of(2),
            width: w,
            height: h,
            stride: w * 4,
            dirty: None,
            pixels: FramePixels::CpuRgba8(px),
        }
    }

    fn sink_with_log(bytes: usize) -> (SharedBufferSink, Arc<Mutex<Vec<(SlotEvent, usize)>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let log2 = Arc::clone(&log);
        let notify: Notify = Box::new(move |ev| {
            let len = serde_json::to_vec(ev).expect("json").len();
            log2.lock().expect("lock").push((ev.clone(), len));
            Ok(())
        });
        (
            SharedBufferSink::new("spike-0", mem_slots(bytes), notify).expect("sink"),
            log,
        )
    }

    #[test]
    fn ring_state_machine() {
        let ring = SlotRing::default();
        let a = ring.acquire().expect("slot a");
        let b = ring.acquire().expect("slot b");
        let c = ring.acquire().expect("slot c");
        assert_eq!(ring.acquire(), None, "only 3 slots");
        assert!(!ring.release(a), "Writing slot cannot be released");
        ring.publish(a);
        assert!(ring.release(a));
        assert!(!ring.release(a), "double release rejected");
        assert!(!ring.release(9), "unknown slot rejected");
        assert_eq!(ring.acquire(), Some(a));
        ring.abort(b);
        assert_eq!(ring.acquire(), Some(b));
        let _ = c;
    }

    #[test]
    fn present_writes_header_and_pixels_and_small_event() {
        let (w, h) = (8, 4);
        let (mut sink, log) = sink_with_log(FRAME_HEADER_SIZE + (w * h * 4) as usize);
        let px: Vec<u8> = (0..w * h * 4).map(|i| (i % 251) as u8).collect();
        sink.present(frame(7, &px, w, h)).expect("present");

        let log = log.lock().expect("lock");
        let (ev, len) = &log[0];
        assert_eq!((ev.frame_gen, ev.w, ev.h, ev.params_version), (7, w, h, 70));
        assert!(*len <= MAX_EVENT_PAYLOAD_BYTES, "payload {len} B");

        let bytes = slot_bytes(&sink, ev.slot);
        let hdr = FrameHeader::decode(&bytes).expect("header");
        assert_eq!(
            (hdr.frame_gen, hdr.width, hdr.height, hdr.stride),
            (7, w, h, w * 4)
        );
        assert_eq!(&bytes[FRAME_HEADER_SIZE..], &px[..]);
    }

    #[test]
    fn busy_when_js_holds_all_slots_then_reuses_released_slot() {
        let (w, h) = (4, 2);
        let (mut sink, log) = sink_with_log(FRAME_HEADER_SIZE + (w * h * 4) as usize);
        let px = vec![1_u8; (w * h * 4) as usize];
        for g in 1..=3 {
            sink.present(frame(g, &px, w, h)).expect("present");
        }
        assert!(matches!(
            sink.present(frame(4, &px, w, h)),
            Err(SinkError::Busy)
        ));
        let first = log.lock().expect("lock")[0].0.slot;
        sink.release(first);
        sink.present(frame(5, &px, w, h))
            .expect("present after release");
        assert_eq!(log.lock().expect("lock")[3].0.slot, first, "slot reused");
    }

    #[test]
    fn oversized_frame_is_rejected_without_leaking_a_slot() {
        let (mut sink, _log) = sink_with_log(FRAME_HEADER_SIZE + 16);
        let px = vec![0_u8; 64];
        assert!(matches!(
            sink.present(frame(1, &px, 4, 4)),
            Err(SinkError::Io(_))
        ));
        assert!(sink.resize(4, 4).is_err());
        assert!(sink.resize(2, 2).is_ok());
        for _ in 0..RING_SLOTS {
            assert!(sink.ring.acquire().is_some(), "no slot leaked");
        }
    }

    #[test]
    fn forced_off_falls_back_to_c3_with_reason() {
        let mut called = false;
        let res: Result<(), String> = probe_mode_b(true, || {
            called = true;
            Ok(())
        });
        let reason = res.expect_err("must fall back");
        assert!(!called, "SharedBuffer must not be created when forced off");
        assert!(reason.contains(FORCE_NO_SHAREDBUFFER_ENV), "{reason}");
    }

    #[test]
    fn creation_error_falls_back_with_reason() {
        let res: Result<(), String> = probe_mode_b(false, || {
            Err(SinkError::Unsupported("ICoreWebView2Environment12"))
        });
        assert!(
            res.expect_err("fallback")
                .contains("ICoreWebView2Environment12")
        );
        assert_eq!(probe_mode_b(false, || Ok(5)), Ok(5));
    }
}

#[cfg(all(test, windows))]
#[allow(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
mod live {
    // TC-INT-SPKPRV-003 (live WebView2 runtime): 3 SharedBuffers created + posted once, then
    // 300 R2 frames through the reused ring; JS checks header, gen order and every pixel.
    use super::*;
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use webview2_com::Microsoft::Web::WebView2::Win32::CreateCoreWebView2Environment;
    use webview2_com::{
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, WebMessageReceivedEventHandler,
    };
    use windows::Win32::Foundation::{E_FAIL, RECT};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR, w};

    use crate::sink::SessionId;

    const FRAMES: u32 = 300;
    const SEED: u32 = 0x9E37_79B1;

    // Pixel i of frame g is the u32 `(g * SEED) ^ i` (LE); any stale/torn byte fails the check.
    const PAGE: &str = r"<!doctype html><script>
const slots = []; let posts = 0, last = 0;
const send = (m) => chrome.webview.postMessage(JSON.stringify(m));
chrome.webview.addEventListener('sharedbufferreceived', (e) => {
  posts++; slots[e.additionalData.slot] = e.getBuffer();
  if (posts === 3) send({t: 'armed'});
});
chrome.webview.addEventListener('message', (e) => {
  const ev = e.data, buf = slots[ev.slot];
  let err = '';
  if (!buf) err = 'no-slot';
  else {
    const dv = new DataView(buf);
    if (dv.getUint32(0, true) !== 0x4C525046) err = 'magic';
    else if (dv.getUint32(20, true) !== ev.gen) err = 'header-gen';
    else if (ev.gen <= last) err = 'time-travel';
    else {
      const px = new Uint32Array(buf, 32, ev.w * ev.h), seed = Math.imul(ev.gen, 0x9E3779B1);
      for (let i = 0; i < px.length; i++) if (px[i] !== ((seed ^ i) >>> 0)) { err = 'pixel@' + i; break; }
    }
  }
  last = Math.max(last, ev.gen);
  send({t: 'done', slot: ev.slot, gen: ev.gen, err, posts});
});
send({t: 'ready'});
</script>";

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

    fn wait_for(rx: &mpsc::Receiver<serde_json::Value>, t: &str) {
        let t0 = Instant::now();
        loop {
            pump();
            if let Ok(m) = rx.try_recv()
                && m["t"] == t
            {
                return;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(30),
                "timeout waiting for {t}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn pct(v: &mut [f64], p: f64) -> f64 {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * p).round() as usize]
    }

    fn ms(t: Instant) -> f64 {
        t.elapsed().as_secs_f64() * 1000.0
    }

    #[test]
    fn live_ring_300_frames_bit_exact() {
        let (w, h) = (2560_u32, 1440_u32); // R2
        let version = webview2::runtime_version().expect("WebView2 runtime");

        // SAFETY: test thread becomes the STA UI thread that owns the window and WebView2.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .expect("CoInitializeEx");
        // SAFETY: predefined STATIC class, no parent; the window lives until process exit.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("spike-mode-b"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                640,
                480,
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
        let env = rx.recv().expect("env").expect("env present");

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
                    right: 640,
                    bottom: 480,
                })
                .expect("bounds");
            controller.CoreWebView2().expect("webview")
        };

        let (msg_tx, msg_rx) = mpsc::channel::<serde_json::Value>();
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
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
        let mut token = 0_i64;
        let page = HSTRING::from(PAGE);
        // SAFETY: UI-thread COM calls; `page` outlives the call.
        unsafe {
            webview
                .add_WebMessageReceived(&handler, &raw mut token)
                .expect("add handler");
            webview
                .NavigateToString(PCWSTR(page.as_ptr()))
                .expect("navigate");
        }
        wait_for(&msg_rx, "ready");

        let t_create = Instant::now();
        let slots = webview2::create_ring(&env, &webview, FRAME_HEADER_SIZE + (w * h * 4) as usize)
            .expect("SharedBuffer ring");
        let create_ring_ms = ms(t_create);
        wait_for(&msg_rx, "armed");

        let (ev_tx, ev_rx) = mpsc::channel::<(SlotEvent, Instant)>();
        let notify: Notify = Box::new(move |ev| {
            ev_tx
                .send((ev.clone(), Instant::now()))
                .map_err(|e| SinkError::Io(e.to_string()))
        });
        let mut sink = SharedBufferSink::new("spike-0", slots, notify).expect("sink");
        let ring = sink.ring();

        let render = std::thread::spawn(move || {
            let sid = SessionId::default();
            let mut px = vec![0_u8; (w * h * 4) as usize];
            let (mut present_ms, mut busy) = (Vec::new(), 0_u32);
            for g in 1..=FRAMES {
                let seed = g.wrapping_mul(SEED);
                for (i, c) in px.chunks_exact_mut(4).enumerate() {
                    c.copy_from_slice(&(seed ^ i as u32).to_le_bytes());
                }
                loop {
                    let t = Instant::now();
                    let res = sink.present(FrameHandle {
                        session_id: &sid,
                        frame_gen: g,
                        params_version: u64::from(g),
                        level: 0,
                        is_final: g == FRAMES,
                        width: w,
                        height: h,
                        stride: w * 4,
                        dirty: None,
                        pixels: FramePixels::CpuRgba8(&px),
                    });
                    match res {
                        Ok(()) => {
                            present_ms.push(ms(t));
                            break;
                        }
                        Err(SinkError::Busy) => {
                            busy += 1;
                            std::thread::sleep(Duration::from_micros(200));
                        }
                        Err(e) => panic!("present gen {g}: {e}"),
                    }
                }
            }
            (present_ms, busy, sink)
        });

        let (mut sent, mut rtt_ms, mut errors) = (HashMap::new(), Vec::new(), Vec::new());
        let (mut done, mut posts_seen, mut max_payload) = (0_u32, 0_u64, 0_usize);
        let t0 = Instant::now();
        while done < FRAMES {
            assert!(
                t0.elapsed() < Duration::from_mins(2),
                "timeout at {done} frames"
            );
            pump();
            while let Ok((ev, t)) = ev_rx.try_recv() {
                let json = HSTRING::from(serde_json::to_string(&ev).expect("json"));
                max_payload = max_payload.max(json.len());
                // SAFETY: UI-thread COM call; `json` outlives it.
                unsafe { webview.PostWebMessageAsJson(PCWSTR(json.as_ptr())) }.expect("post");
                sent.insert(ev.frame_gen, t);
            }
            while let Ok(m) = msg_rx.try_recv() {
                if m["t"] != "done" {
                    continue;
                }
                let g = m["gen"].as_u64().expect("gen") as u32;
                assert!(
                    ring.release(m["slot"].as_u64().expect("slot") as u8),
                    "release"
                );
                rtt_ms.push(ms(sent[&g]));
                posts_seen = m["posts"].as_u64().expect("posts");
                if let Some(err) = m["err"].as_str().filter(|e| !e.is_empty()) {
                    errors.push(format!("gen {g}: {err}"));
                }
                done += 1;
            }
            std::thread::yield_now();
        }
        let elapsed_s = t0.elapsed().as_secs_f64();
        let (mut present_ms, busy, sink) = render.join().expect("render thread");
        drop(sink);

        let report = serde_json::json!({
            "tc": "TC-INT-SPKPRV-003",
            "webview2_runtime": version,
            "w": w, "h": h, "frames": FRAMES,
            "slot_bytes": FRAME_HEADER_SIZE + (w * h * 4) as usize,
            "shared_buffers_posted_seen_by_js": posts_seen,
            "create_ring_ms": create_ring_ms,
            "max_event_payload_bytes": max_payload,
            "errors": errors.len(),
            "busy_retries": busy,
            "present_copy_ms": { "p50": pct(&mut present_ms, 0.5), "p95": pct(&mut present_ms, 0.95) },
            "publish_to_release_ms": { "p50": pct(&mut rtt_ms, 0.5), "p95": pct(&mut rtt_ms, 0.95) },
            "fps": f64::from(FRAMES) / elapsed_s,
        });
        println!("MODE_B_REPORT {report}");
        assert!(errors.is_empty(), "validation errors: {errors:?}");
        assert_eq!(
            posts_seen, 3,
            "SharedBuffers must be posted exactly once each"
        );
        assert!(max_payload <= MAX_EVENT_PAYLOAD_BYTES);
    }
}
