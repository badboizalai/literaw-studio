//! Rendered frames → `PreviewSink` (SPEC-F02, ADR-012) + `dev://preview-frame` (SPEC-P11
//! REQ-P11-23, DEC-028; T-P11-15, T-P11-20, T-P11-21). The render side of a session owns one
//! [`FrameQueue`] and calls it from `ImageLoad::render`.
//!
//! [`probe_sink`] picks Mode B (`SharedBuffer`, Windows WebView2 ring of 3 slots) when available,
//! falling back to Mode C3 (`ChannelRaw`) on Linux or when the runtime lacks
//! `ICoreWebView2Environment12` / `ICoreWebView2_17` (REQ-F02-06).

use std::collections::BTreeMap;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_core::graph::{LutLoader, NodeCache, Roi};
use literaw_core::nodes::color_base::ProfileLoader;
use literaw_core::pyramid::PreviewPyramid;
use literaw_core::settings::SettingsStore;
use literaw_gpu::adapters::Api;
use literaw_gpu::develop::{DevelopHost, GpuChoice};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use tauri_specta::Event;

use super::events::DevSidecarState;
use super::history_commands::DevHistoryChanged;
use crate::commands::onboarding::settings_backend_to_api;
use crate::develop::auto_commands::AutoToneFrames;
use crate::develop::color_sample_commands::SampleFrames;
use crate::develop::wb_commands::WbFrames;
use crate::ipc::events::{
    DevDegraded, DevOpenFailed, DevParamsChanged, DevRenderState, emit_checked,
};
use crate::ipc::frames::{Bin, MAX_FRAME_LEN};
use crate::ipc::retouch_faces::{FaceIpcState, RetouchAnalysisStore, retouch_analysis_store};

/// Which of the two images of a session a frame shows (SPEC-U04, CHG-0044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FrameVariant {
    /// The edited image.
    #[default]
    After,
    /// The Before frame of `dev_compare_set`.
    Before,
}

/// Region of frame V in L0 pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FrameRoi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// A tone-mapped frame: RGBA8 sRGB, not premultiplied.
pub struct FrameHandle<'a> {
    pub session_id: &'a str,
    /// One counter per session for both variants, so it alone tells frames apart (CHG-0044).
    pub generation: u32,
    pub variant: FrameVariant,
    /// What the frame covers; `None` = the whole image.
    pub roi: Option<FrameRoi>,
    /// `paramsVersion` the frame reflects.
    pub params_version: u32,
    pub level: u8,
    pub is_final: bool,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    /// Changed region; `None` = the whole frame.
    pub dirty: Option<Roi>,
    pub pixels: &'a [u8],
}

/// Preview transport kind (ADR-012, SPEC-F02 `contracts/preview-sink.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkKind {
    /// Mode B: WebView2 3-slot SharedBuffer ring (Windows).
    SharedBuffer,
    /// Mode C3: raw RGBA8 + 32-byte `LRPF` header over Tauri `Channel`.
    ChannelRaw,
}

/// Default probe order of ADR-012: SharedBuffer first, ChannelRaw fallback.
pub const DEFAULT_SINK_ORDER: &[SinkKind] = &[SinkKind::SharedBuffer, SinkKind::ChannelRaw];

/// Ring size of Mode B (REQ-F02-05: >= 3).
pub const RING_SLOTS: usize = 3;

/// `LRPF` header of `SPEC-F02` `contracts/preview-sink.md` §2, little-endian.
const HEADER_LEN: usize = 32;
const MAGIC: u32 = 0x4C52_5046;
const FORMAT_RGBA8_SRGB: u16 = 1;
const FLAG_FINAL: u16 = 1;
const FLAG_DIRTY: u16 = 2;

/// Payload size per SharedBuffer slot: 26 MiB pixels + 32 B header (3 slots = 78 MiB <= 80 MiB G5,
/// fits up to 102 MP L2 frames).
pub const SHARED_SLOT_PAYLOAD: usize = 26 * 1024 * 1024;
pub const SHARED_SLOT_BYTES: usize = HEADER_LEN + SHARED_SLOT_PAYLOAD;

/// Env var that disables SharedBuffer and forces ChannelRaw fallback (REQ-F02-06).
pub const FORCE_NO_SHAREDBUFFER_ENV: &str = "LITERAW_FORCE_NO_SHAREDBUFFER";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SinkError {
    #[error("busy")]
    Busy,
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    #[error("io: {0}")]
    Io(String),
}

pub trait PreviewSink: Send {
    /// Hands the frame to the display without blocking; returns the slot it went into, if the
    /// sink has slots.
    ///
    /// # Errors
    /// [`SinkError::Busy`] with no free slot.
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<Option<u8>, SinkError>;

    /// Releases a previously presented slot (Mode B); no-op for sinks without slots.
    fn release(&mut self, _slot: u8) {}

    /// Largest raw RGBA8 payload (excluding the 32-byte header) this sink accepts.
    fn max_payload_bytes(&self) -> usize {
        MAX_FRAME_LEN - HEADER_LEN
    }
}

impl PreviewSink for Box<dyn PreviewSink> {
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<Option<u8>, SinkError> {
        (**self).present(frame)
    }

    fn release(&mut self, slot: u8) {
        (**self).release(slot);
    }

    fn max_payload_bytes(&self) -> usize {
        (**self).max_payload_bytes()
    }
}

/// `dev://preview-frame` (`SPEC-F04` `contracts/events.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "dev://preview-frame")]
#[serde(rename_all = "camelCase")]
pub struct DevPreviewFrame {
    pub session_id: String,
    #[serde(rename = "gen")]
    pub generation: u32,
    pub slot: Option<u8>,
    pub w: u32,
    pub h: u32,
    pub version: u32,
    pub level: u8,
    #[serde(rename = "final")]
    pub is_final: bool,
    #[serde(default)]
    pub variant: FrameVariant,
    /// Region of frame V the frame covers, L0 px; absent = the whole image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roi: Option<FrameRoi>,
}

/// Sends the frames of one session, those of each variant in generation order.
pub struct FrameSender<S, E> {
    sink: S,
    emit: E,
    /// Last generation sent, indexed by [`FrameVariant`].
    sent: [u32; 2],
}

impl<S: PreviewSink, E: FnMut(DevPreviewFrame)> FrameSender<S, E> {
    pub fn new(sink: S, emit: E) -> Self {
        Self {
            sink,
            emit,
            sent: [0; 2],
        }
    }

    /// `false` if the frame is older than one of its variant already sent and was dropped.
    ///
    /// # Errors
    /// The sink's; no event is emitted then.
    pub fn send(&mut self, frame: FrameHandle<'_>) -> Result<bool, SinkError> {
        let variant = frame.variant as usize;
        if frame.generation < self.sent[variant] {
            return Ok(false);
        }
        let mut event = DevPreviewFrame {
            session_id: frame.session_id.to_owned(),
            generation: frame.generation,
            slot: None,
            w: frame.width,
            h: frame.height,
            version: frame.params_version,
            level: frame.level,
            is_final: frame.is_final,
            variant: frame.variant,
            roi: frame.roi,
        };
        event.slot = self.sink.present(frame)?;
        self.sent[variant] = event.generation;
        (self.emit)(event);
        Ok(true)
    }

    pub fn release(&mut self, slot: u8) {
        self.sink.release(slot);
    }
}

fn encode_header(frame: &FrameHandle<'_>) -> [u8; HEADER_LEN] {
    let mut out = [0u8; HEADER_LEN];
    let mut flags = 0u16;
    if frame.is_final {
        flags |= FLAG_FINAL;
    }
    if frame.dirty.is_some() {
        flags |= FLAG_DIRTY;
    }
    out[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    out[4..8].copy_from_slice(&frame.width.to_le_bytes());
    out[8..12].copy_from_slice(&frame.height.to_le_bytes());
    out[12..16].copy_from_slice(&frame.stride.to_le_bytes());
    out[16..18].copy_from_slice(&FORMAT_RGBA8_SRGB.to_le_bytes());
    out[18..20].copy_from_slice(&flags.to_le_bytes());
    out[20..24].copy_from_slice(&frame.generation.to_le_bytes());
    out[24..32].copy_from_slice(&u64::from(frame.params_version).to_le_bytes());
    out
}

/// Sink C3 of ADR-012: header + RGBA8 as one message of the channel given to `dev_open_image`.
pub struct ChannelRaw(pub Channel<Bin>);

impl PreviewSink for ChannelRaw {
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<Option<u8>, SinkError> {
        let len = frame.stride as usize * frame.height as usize;
        if frame.stride < frame.width * 4 || frame.pixels.len() != len {
            return Err(SinkError::Unsupported("frame layout"));
        }
        if len > MAX_FRAME_LEN - HEADER_LEN {
            return Err(SinkError::Unsupported("frame size"));
        }
        let mut out = Vec::with_capacity(HEADER_LEN + len);
        out.extend_from_slice(&encode_header(&frame));
        out.extend_from_slice(frame.pixels);
        self.0
            .send(Bin(out))
            .map_err(|e| SinkError::Io(e.to_string()))?;
        Ok(None)
    }
}

const SLOT_FREE: u8 = 0;
const SLOT_WRITING: u8 = 1;
const SLOT_READY: u8 = 2;

/// Lock-free 3-slot ring state machine (`Free -> Writing -> Ready -> Free`, ADR-012 Mode B).
#[derive(Debug, Default)]
pub struct SlotRing {
    states: [AtomicU8; RING_SLOTS],
}

impl SlotRing {
    /// Claims a `Free` slot for writing; `None` when all slots are held by the UI.
    #[must_use]
    pub fn acquire(&self) -> Option<u8> {
        (0_u8..).zip(&self.states).find_map(|(i, s)| {
            s.compare_exchange(SLOT_FREE, SLOT_WRITING, Ordering::AcqRel, Ordering::Relaxed)
                .ok()
                .map(|_| i)
        })
    }

    /// Marks a `Writing` slot `Ready` (owned by JS until [`Self::release`]).
    pub fn publish(&self, slot: u8) {
        self.transition(slot, SLOT_WRITING, SLOT_READY);
    }

    /// Returns a `Ready` slot to `Free`; `false` for unknown or non-`Ready` slots.
    pub fn release(&self, slot: u8) -> bool {
        self.transition(slot, SLOT_READY, SLOT_FREE)
    }

    fn transition(&self, slot: u8, from: u8, to: u8) -> bool {
        self.states.get(usize::from(slot)).is_some_and(|s| {
            s.compare_exchange(from, to, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        })
    }
}

/// Mapped memory of one SharedBuffer slot; `_owner` keeps the mapping alive.
pub struct SlotMem {
    ptr: NonNull<u8>,
    len: usize,
    _owner: Box<dyn Send + Sync>,
}

// SAFETY: `ptr` points to `len` valid bytes owned by `_owner` (`Send + Sync`); `SlotRing`
// enforces exclusive writer access during `Writing` and read-only JS access during `Ready`.
unsafe impl Send for SlotMem {}
// SAFETY: same invariant as `Send` above; concurrent access to the same slot is prevented by
// `SlotRing`'s atomic state transitions.
unsafe impl Sync for SlotMem {}

impl SlotMem {
    /// Allocates a heap-backed slot for unit tests.
    ///
    /// # Errors
    /// [`SinkError::Unsupported`] when `len` is too small for the 32-byte header.
    pub fn from_vec(mut buf: Vec<u8>) -> Result<Self, SinkError> {
        let len = buf.len();
        if len <= HEADER_LEN {
            return Err(SinkError::Unsupported("slot too small"));
        }
        let ptr = NonNull::new(buf.as_mut_ptr())
            .ok_or_else(|| SinkError::Io("slot buffer pointer null".into()))?;
        Ok(Self {
            ptr,
            len,
            _owner: Box::new(buf),
        })
    }

    /// Read-only view of the slot bytes (for tests when no writer holds the slot).
    #[cfg(test)]
    #[must_use]
    pub fn snapshot(&self) -> Vec<u8> {
        // SAFETY: `self.ptr` is valid for `self.len` bytes for the lifetime of `self._owner`.
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr(), self.len) }.to_vec()
    }
}

/// Shared 3-slot ring posted once per WebView2 window and reused across sessions.
pub struct SharedRing {
    ring: SlotRing,
    slots: Vec<SlotMem>,
    slot_len: usize,
}

impl SharedRing {
    /// Validates and wraps [`RING_SLOTS`] equal-sized slots.
    ///
    /// # Errors
    /// [`SinkError::Unsupported`] if slot count or sizes are invalid.
    pub fn new(slots: Vec<SlotMem>) -> Result<Self, SinkError> {
        if slots.len() != RING_SLOTS {
            return Err(SinkError::Unsupported("SharedBuffer ring needs 3 slots"));
        }
        let slot_len = slots[0].len;
        if slot_len <= HEADER_LEN || slots.iter().any(|s| s.len != slot_len) {
            return Err(SinkError::Unsupported("invalid SharedBuffer slot size"));
        }
        Ok(Self {
            ring: SlotRing::default(),
            slots,
            slot_len,
        })
    }

    #[must_use]
    pub fn slot_len(&self) -> usize {
        self.slot_len
    }

    pub fn release(&self, slot: u8) -> bool {
        self.ring.release(slot)
    }

    #[cfg(test)]
    #[must_use]
    pub fn snapshot(&self, slot: u8) -> Option<Vec<u8>> {
        self.slots.get(usize::from(slot)).map(SlotMem::snapshot)
    }
}

/// Mode B sink (ADR-012): writes the 32-byte `LRPF` header + RGBA8 pixels into a free slot of the
/// shared ring; `DevPreviewFrame` carries `slot: Some(k)`.
pub struct SharedBufferSink {
    ring: Arc<SharedRing>,
}

impl SharedBufferSink {
    #[must_use]
    pub fn new(ring: Arc<SharedRing>) -> Self {
        Self { ring }
    }
}

impl PreviewSink for SharedBufferSink {
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<Option<u8>, SinkError> {
        let len = frame.stride as usize * frame.height as usize;
        if frame.stride < frame.width * 4 || frame.pixels.len() != len {
            return Err(SinkError::Unsupported("frame layout"));
        }
        if HEADER_LEN + len > self.ring.slot_len {
            return Err(SinkError::Unsupported("frame size"));
        }
        let header = encode_header(&frame);
        let slot = self.ring.ring.acquire().ok_or(SinkError::Busy)?;
        let mem = &self.ring.slots[usize::from(slot)];
        // SAFETY: `slot` is in `SLOT_WRITING`, so neither JS nor another writer touches it;
        // `mem.ptr` is valid for `mem.len` bytes and `HEADER_LEN + len <= mem.len`.
        let dst = unsafe { std::slice::from_raw_parts_mut(mem.ptr.as_ptr(), mem.len) };
        dst[..HEADER_LEN].copy_from_slice(&header);
        dst[HEADER_LEN..HEADER_LEN + len].copy_from_slice(frame.pixels);
        self.ring.ring.publish(slot);
        Ok(Some(slot))
    }

    fn release(&mut self, slot: u8) {
        self.ring.release(slot);
    }

    fn max_payload_bytes(&self) -> usize {
        self.ring.slot_len.saturating_sub(HEADER_LEN)
    }
}

/// WebView2 COM creation of the 3-slot SharedBuffer ring (Windows only, ADR-012 / BOM #23).
#[cfg(windows)]
mod win_shared_buffer {
    use std::ptr::NonNull;
    use std::sync::Arc;
    use std::time::Duration;

    use tauri::Runtime;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY, ICoreWebView2, ICoreWebView2_17,
        ICoreWebView2Environment, ICoreWebView2Environment12, ICoreWebView2SharedBuffer,
    };
    use windows::core::{HSTRING, Interface, PCWSTR};

    use super::{RING_SLOTS, SharedRing, SinkError, SlotMem};

    struct ComOwner(#[allow(dead_code)] ICoreWebView2SharedBuffer);
    // SAFETY: `ICoreWebView2SharedBuffer` is only retained for its refcount so the mapped buffer
    // stays valid; COM `IUnknown::Release` on drop is thread-safe.
    unsafe impl Send for ComOwner {}
    // SAFETY: no methods are called on the COM interface after creation on the UI thread.
    unsafe impl Sync for ComOwner {}

    fn create_ring(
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
        let io = |e: windows::core::Error| SinkError::Io(e.to_string());
        (0..RING_SLOTS)
            .map(|slot| {
                let meta = HSTRING::from(format!("{{\"slot\":{slot}}}"));
                let mut ptr = std::ptr::null_mut();
                let slot_u64 =
                    u64::try_from(slot_bytes).map_err(|_| SinkError::Unsupported("slot size"))?;
                // SAFETY: called on the WebView2 UI thread via `with_webview`; `Buffer` returns a
                // pointer valid for `slot_bytes` while `buf` lives inside `ComOwner`.
                let buf = unsafe {
                    let buf = env12.CreateSharedBuffer(slot_u64).map_err(io)?;
                    buf.Buffer(&raw mut ptr).map_err(io)?;
                    wv17.PostSharedBufferToScript(
                        &buf,
                        COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
                        PCWSTR(meta.as_ptr()),
                    )
                    .map_err(io)?;
                    buf
                };
                let ptr = NonNull::new(ptr)
                    .ok_or_else(|| SinkError::Io("SharedBuffer returned null".into()))?;
                Ok(SlotMem {
                    ptr,
                    len: slot_bytes,
                    _owner: Box::new(ComOwner(buf)),
                })
            })
            .collect()
    }

    pub(super) fn attach_webview<R: Runtime>(
        win: &tauri::WebviewWindow<R>,
        slot_bytes: usize,
    ) -> Result<Arc<SharedRing>, SinkError> {
        let (tx, rx) = std::sync::mpsc::channel();
        win.with_webview(move |pw| {
            // SAFETY: `with_webview` executes this closure on the WebView2 UI thread.
            let core = unsafe { pw.controller().CoreWebView2() };
            let res = core
                .map_err(|e| SinkError::Io(e.to_string()))
                .and_then(|wv| create_ring(&pw.environment(), &wv, slot_bytes))
                .and_then(SharedRing::new)
                .map(Arc::new);
            let _ = tx.send(res);
        })
        .map_err(|e| SinkError::Io(e.to_string()))?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| SinkError::Io(e.to_string()))?
    }
}

/// Capability probe (SPEC-F02 `contracts/preview-sink.md` §1, §6; ADR-012): tries `prefer` in
/// order and returns the chosen sink plus the fallback reasons of skipped kinds.
pub fn probe_sink_with(
    prefer: &[SinkKind],
    force_no_shared: bool,
    create_shared: impl FnOnce() -> Result<Arc<SharedRing>, SinkError>,
    channel: Channel<Bin>,
) -> (Box<dyn PreviewSink>, SinkKind, Vec<(SinkKind, String)>) {
    let mut create_shared = Some(create_shared);
    let mut reasons = Vec::new();
    for &kind in prefer {
        match kind {
            SinkKind::SharedBuffer => {
                if force_no_shared {
                    reasons.push((
                        SinkKind::SharedBuffer,
                        format!("{FORCE_NO_SHAREDBUFFER_ENV}=1"),
                    ));
                    continue;
                }
                if let Some(make) = create_shared.take() {
                    match make() {
                        Ok(ring) => {
                            return (
                                Box::new(SharedBufferSink::new(ring)),
                                SinkKind::SharedBuffer,
                                reasons,
                            );
                        }
                        Err(err) => {
                            reasons.push((SinkKind::SharedBuffer, err.to_string()));
                        }
                    }
                }
            }
            SinkKind::ChannelRaw => {
                return (Box::new(ChannelRaw(channel)), SinkKind::ChannelRaw, reasons);
            }
        }
    }
    (Box::new(ChannelRaw(channel)), SinkKind::ChannelRaw, reasons)
}

/// Probes `prefer` (usually [`DEFAULT_SINK_ORDER`]) against `win`; falls back to [`ChannelRaw`]
/// on Linux, in mock runtimes, when [`FORCE_NO_SHAREDBUFFER_ENV`]`=1`, or when WebView2 lacks
/// `ICoreWebView2Environment12` / `ICoreWebView2_17`.
pub fn probe_sink<R: Runtime>(
    win: Option<&WebviewWindow<R>>,
    prefer: &[SinkKind],
    channel: Channel<Bin>,
) -> (Box<dyn PreviewSink>, SinkKind, Vec<(SinkKind, String)>) {
    let force_off = std::env::var(FORCE_NO_SHAREDBUFFER_ENV).is_ok_and(|v| v == "1");
    let (sink, kind, reasons) = probe_sink_with(
        prefer,
        force_off,
        || {
            #[cfg(windows)]
            {
                let win = win.ok_or(SinkError::Unsupported("no main webview"))?;
                win_shared_buffer::attach_webview(win, SHARED_SLOT_BYTES)
            }
            #[cfg(not(windows))]
            {
                let _ = win;
                Err(SinkError::Unsupported(
                    "SharedBuffer requires Windows WebView2",
                ))
            }
        },
        channel,
    );
    for (skipped, reason) in &reasons {
        tracing::warn!(
            skipped = ?skipped,
            chosen = ?kind,
            reason = %reason,
            "preview sink fallback"
        );
    }
    (sink, kind, reasons)
}

/// `level`, or the finest coarser one whose whole frame fits both [`SharedBufferSink`] and
/// [`ChannelRaw`].
pub(super) fn level_that_fits(pyramid: &PreviewPyramid, level: u8) -> u8 {
    let limit = SHARED_SLOT_PAYLOAD.min(MAX_FRAME_LEN - HEADER_LEN);
    (level..4)
        .find(|&l| {
            let (w, h) = pyramid.dims(l);
            w as usize * h as usize * 4 <= limit
        })
        .unwrap_or(4)
}

/// A rendered frame of the whole image, waiting to be sent.
pub struct OwnedFrame {
    pub generation: u32,
    pub variant: FrameVariant,
    pub params_version: u32,
    pub level: u8,
    pub is_final: bool,
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
}

type Emit = Box<dyn FnMut(DevPreviewFrame) + Send>;

#[derive(Default)]
struct Waiting {
    /// `(gen, slot)` pairs the UI has not acknowledged yet.
    in_flight: Vec<(u32, Option<u8>)>,
    /// The newest unsent frame of each variant, indexed by [`FrameVariant`].
    next: [Option<OwnedFrame>; 2],
}

/// Frames of one session: bounds frames in flight (1 for `ChannelRaw`, [`RING_SLOTS`] for
/// `SharedBuffer`) and coalesces newer frames per variant so a slow UI skips instead of queueing.
pub struct FrameQueue {
    session_id: String,
    max_in_flight: usize,
    sender: Mutex<FrameSender<Box<dyn PreviewSink>, Emit>>,
    waiting: Arc<Mutex<Waiting>>,
}

impl FrameQueue {
    #[must_use]
    pub fn new(session_id: String, sink: ChannelRaw, emit: Emit) -> Self {
        Self::with_sink(session_id, Box::new(sink), 1, emit)
    }

    #[must_use]
    pub fn with_sink(
        session_id: String,
        sink: Box<dyn PreviewSink>,
        max_in_flight: usize,
        mut emit: Emit,
    ) -> Self {
        let waiting = Arc::new(Mutex::new(Waiting::default()));
        let track = Arc::clone(&waiting);
        // Record the assigned SharedBuffer slot before the UI can receive the event and call
        // `dev_frame_consumed`, so releasing the slot never races with `send`.
        let wrapped: Emit = Box::new(move |event| {
            if let Some(slot) = event.slot {
                let mut state = track.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(entry) = state
                    .in_flight
                    .iter_mut()
                    .find(|(g, _)| *g == event.generation)
                {
                    entry.1 = Some(slot);
                }
            }
            emit(event);
        });
        Self {
            session_id,
            max_in_flight: max_in_flight.max(1),
            sender: Mutex::new(FrameSender::new(sink, wrapped)),
            waiting,
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends `frame` now if a flight slot is available, else keeps it as the newest pending frame.
    pub fn push(&self, frame: OwnedFrame) {
        let mut waiting = self.waiting();
        if waiting.in_flight.len() >= self.max_in_flight {
            let slot = frame.variant as usize;
            waiting.next[slot] = Some(frame);
            return;
        }
        waiting.in_flight.push((frame.generation, None));
        drop(waiting);
        self.send(frame);
    }

    /// The UI is done with frame `generation`; releases its SharedBuffer slot (if any) and sends
    /// the oldest waiting frame. Anything not currently in flight is ignored.
    pub fn consumed(&self, generation: u32) {
        let (slot, next) = {
            let mut waiting = self.waiting();
            let Some(pos) = waiting.in_flight.iter().position(|(g, _)| *g == generation) else {
                return;
            };
            let (_, slot) = waiting.in_flight.remove(pos);
            let next = pop_next(&mut waiting, self.max_in_flight);
            (slot, next)
        };
        if let Some(slot) = slot {
            self.sender
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .release(slot);
        }
        if let Some(frame) = next {
            self.send(frame);
        }
    }

    /// Releases every slot still in flight when a session closes.
    pub fn release_all(&self) {
        let slots: Vec<u8> = {
            let mut waiting = self.waiting();
            waiting.next = [None, None];
            waiting
                .in_flight
                .drain(..)
                .filter_map(|(_, slot)| slot)
                .collect()
        };
        if !slots.is_empty() {
            let mut sender = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
            for slot in slots {
                sender.release(slot);
            }
        }
    }

    /// Removes `generation` from `in_flight` without releasing a slot (used when `send` failed
    /// before a slot was published) and pops the next waiting frame.
    fn finish_unsent(&self, generation: u32, requeue: Option<OwnedFrame>) -> Option<OwnedFrame> {
        let mut waiting = self.waiting();
        if let Some(pos) = waiting.in_flight.iter().position(|(g, _)| *g == generation) {
            waiting.in_flight.remove(pos);
        }
        if let Some(frame) = requeue {
            let slot = frame.variant as usize;
            if waiting.next[slot].is_none() {
                waiting.next[slot] = Some(frame);
            }
            return None;
        }
        pop_next(&mut waiting, self.max_in_flight)
    }

    fn send(&self, frame: OwnedFrame) {
        let mut next = Some(frame);
        while let Some(frame) = next {
            let sent = self
                .sender
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(FrameHandle {
                    session_id: &self.session_id,
                    generation: frame.generation,
                    variant: frame.variant,
                    roi: None,
                    params_version: frame.params_version,
                    level: frame.level,
                    is_final: frame.is_final,
                    width: frame.width,
                    height: frame.height,
                    stride: frame.width * 4,
                    dirty: None,
                    pixels: &frame.rgba8,
                });
            match sent {
                Ok(true) => return,
                Ok(false) => {
                    next = self.finish_unsent(frame.generation, None);
                }
                Err(SinkError::Busy) => {
                    next = self.finish_unsent(frame.generation, Some(frame));
                }
                Err(e) => {
                    tracing::warn!(session = self.session_id, error = %e, "frame not sent");
                    next = self.finish_unsent(frame.generation, None);
                }
            }
        }
    }
}

impl Drop for FrameQueue {
    fn drop(&mut self) {
        self.release_all();
    }
}

fn pop_next(waiting: &mut Waiting, max_in_flight: usize) -> Option<OwnedFrame> {
    if waiting.in_flight.len() >= max_in_flight {
        return None;
    }
    let next = waiting
        .next
        .iter_mut()
        .filter(|f| f.is_some())
        .min_by_key(|f| f.as_ref().map(|f| f.generation))
        .and_then(Option::take)?;
    waiting.in_flight.push((next.generation, None));
    Some(next)
}

/// An event of an open image.
pub enum DevEvent {
    Params(DevParamsChanged),
    Sidecar(DevSidecarState),
    History(DevHistoryChanged),
    Render(DevRenderState),
    Degraded(DevDegraded),
    Failed(DevOpenFailed),
    Frame(DevPreviewFrame),
}

type RingProbe = Arc<dyn Fn() -> Result<Arc<SharedRing>, SinkError> + Send + Sync>;

/// Cached per-window SharedBuffer probe result so the 3 buffers are posted once per webview.
#[derive(Default)]
enum RingState {
    #[default]
    Unprobed,
    Ready(Arc<SharedRing>),
    Unavailable,
}

/// What open images share: the way to the webview, the node cache, the shared GPU host, the
/// SharedBuffer ring probe, and the frames the sampling commands read. Kept in Tauri state.
#[derive(Clone)]
pub struct Previews {
    pub(super) scene_masks: Option<(
        Arc<super::scene_masks::SceneSegState>,
        crate::ipc::jobs::JobRegistry,
    )>,
    pub(super) emit: Arc<dyn Fn(DevEvent) + Send + Sync>,
    pub(super) cache: Arc<dyn NodeCache>,
    pub(super) lut_loader: Option<LutLoader>,
    pub(super) profile_loader: ProfileLoader,
    pub(super) retouch_analysis: RetouchAnalysisStore,
    pub(super) face_ipc: Option<Arc<FaceIpcState>>,
    pub(super) gpu: DevelopHost,
    pub(super) gpu_choice: Arc<dyn Fn() -> GpuChoice + Send + Sync>,
    pub(super) samples: SampleFrames,
    pub(super) wb: WbFrames,
    pub(super) auto_tone: AutoToneFrames,
    ring_probe: RingProbe,
    ring_state: Arc<Mutex<RingState>>,
    queues: Arc<Mutex<BTreeMap<String, Arc<FrameQueue>>>>,
}

impl Previews {
    fn queues(&self) -> MutexGuard<'_, BTreeMap<String, Arc<FrameQueue>>> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Connects `session_id` to the preferred sink via [`probe_sink_with`] (`SharedBuffer` on
    /// Windows WebView2 when available, `ChannelRaw` fallback).
    pub(super) fn connect(&self, session_id: &str, channel: Channel<Bin>) -> Arc<FrameQueue> {
        let force_off = std::env::var(FORCE_NO_SHAREDBUFFER_ENV).is_ok_and(|v| v == "1");
        let (sink, kind, reasons) = probe_sink_with(
            DEFAULT_SINK_ORDER,
            force_off,
            || self.shared_ring(),
            channel,
        );
        for (skipped, reason) in &reasons {
            tracing::debug!(
                session = session_id,
                skipped = ?skipped,
                chosen = ?kind,
                reason = %reason,
                "preview sink fallback"
            );
        }
        let max_in_flight = match kind {
            SinkKind::SharedBuffer => RING_SLOTS,
            SinkKind::ChannelRaw => 1,
        };
        let emit = Arc::clone(&self.emit);
        let queue = Arc::new(FrameQueue::with_sink(
            session_id.to_owned(),
            sink,
            max_in_flight,
            Box::new(move |event| emit(DevEvent::Frame(event))),
        ));
        self.queues()
            .insert(session_id.to_owned(), Arc::clone(&queue));
        queue
    }

    fn shared_ring(&self) -> Result<Arc<SharedRing>, SinkError> {
        let mut state = self
            .ring_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match &*state {
            RingState::Ready(ring) => return Ok(Arc::clone(ring)),
            RingState::Unavailable => {
                return Err(SinkError::Unsupported("SharedBuffer unavailable"));
            }
            RingState::Unprobed => {}
        }
        match (self.ring_probe)() {
            Ok(ring) => {
                *state = RingState::Ready(Arc::clone(&ring));
                Ok(ring)
            }
            Err(err) => {
                *state = RingState::Unavailable;
                tracing::warn!(reason = %err, "SharedBuffer probe failed; using ChannelRaw");
                Err(err)
            }
        }
    }

    /// Frees everything held for `session_id`.
    pub(super) fn release(&self, session_id: &str) {
        if let Some(queue) = self.queues().remove(session_id) {
            queue.release_all();
        }
        self.samples.remove(session_id);
        self.wb.remove(session_id);
        self.auto_tone.remove(session_id);
        self.cache.clear_session(session_id);
    }

    pub(super) fn consumed(&self, session_id: &str, generation: u32) {
        // Its own statement, so sending does not hold the lock of every session.
        let queue = self.queues().get(session_id).cloned();
        if let Some(queue) = queue {
            queue.consumed(generation);
        }
    }

    /// Current GPU adapter/backend choice (from `SettingsStore` when mounted).
    #[must_use]
    pub(super) fn gpu_choice(&self) -> GpuChoice {
        (self.gpu_choice)()
    }
}

/// Puts [`Previews`] and the stores of the sampling commands into the state of `app`.
pub fn mount_preview<R: Runtime>(app: &AppHandle<R>, cache: Arc<dyn NodeCache>) {
    mount_preview_with_gpu(app, cache, DevelopHost::default());
}

/// Like [`mount_preview`], with a caller-supplied [`DevelopHost`] (used by tests to inject a
/// software adapter or a device that will be destroyed mid-flight).
pub fn mount_preview_with_gpu<R: Runtime>(
    app: &AppHandle<R>,
    cache: Arc<dyn NodeCache>,
    gpu: DevelopHost,
) {
    let handle = app.clone();
    let probe_handle = app.clone();
    let settings = app
        .try_state::<Arc<SettingsStore>>()
        .map(|s| Arc::clone(&s));
    let gpu_choice: Arc<dyn Fn() -> GpuChoice + Send + Sync> = Arc::new(move || {
        settings.as_ref().map_or_else(
            || GpuChoice {
                adapter: "auto".into(),
                backend: Api::Dx12,
            },
            |store| {
                let g = store.get().gpu;
                GpuChoice {
                    adapter: g.adapter,
                    backend: settings_backend_to_api(g.backend),
                }
            },
        )
    });
    let ring_probe: RingProbe = Arc::new(move || {
        #[cfg(windows)]
        {
            let win = probe_handle
                .get_webview_window("main")
                .ok_or(SinkError::Unsupported("no main webview"))?;
            win_shared_buffer::attach_webview(&win, SHARED_SLOT_BYTES)
        }
        #[cfg(not(windows))]
        {
            let _ = &probe_handle;
            Err(SinkError::Unsupported(
                "SharedBuffer requires Windows WebView2",
            ))
        }
    });
    let previews = Previews {
        scene_masks: app
            .try_state::<Arc<super::scene_masks::SceneSegState>>()
            .zip(app.try_state::<crate::ipc::jobs::JobRegistry>())
            .map(|(service, jobs)| (Arc::clone(&service), jobs.inner().clone())),
        lut_loader: crate::ipc::look::render_loader(app),
        profile_loader: crate::profiles::store::render_loader(app),
        retouch_analysis: retouch_analysis_store(app),
        face_ipc: app
            .try_state::<Arc<FaceIpcState>>()
            .map(|state| Arc::clone(state.inner())),
        emit: Arc::new(move |event| {
            let sent = match event {
                DevEvent::Params(e) => emit_checked(&handle, &e),
                DevEvent::Sidecar(e) => emit_checked(&handle, &e),
                DevEvent::History(e) => emit_checked(&handle, &e),
                DevEvent::Render(e) => emit_checked(&handle, &e),
                DevEvent::Degraded(e) => emit_checked(&handle, &e),
                DevEvent::Failed(e) => emit_checked(&handle, &e),
                DevEvent::Frame(e) => emit_checked(&handle, &e),
            };
            if let Err(e) = sent {
                tracing::warn!(error = %e, "develop event not sent");
            }
        }),
        cache,
        gpu,
        gpu_choice,
        samples: SampleFrames::default(),
        wb: WbFrames::default(),
        auto_tone: AutoToneFrames::default(),
        ring_probe,
        ring_state: Arc::default(),
        queues: Arc::default(),
    };
    app.manage(previews.samples.clone());
    app.manage(previews.wb.clone());
    app.manage(previews.auto_tone.clone());
    app.manage(previews);
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn test_ring(slot_bytes: usize) -> Arc<SharedRing> {
        let slots = (0..RING_SLOTS)
            .map(|_| SlotMem::from_vec(vec![0u8; slot_bytes]).expect("slot"))
            .collect();
        Arc::new(SharedRing::new(slots).expect("ring"))
    }

    fn dummy_channel() -> Channel<Bin> {
        Channel::new(|_| Ok(()))
    }

    // TC-INT-PYR-010: SlotRing enforces Free -> Writing -> Ready -> Free with 3 slots.
    #[test]
    fn slot_ring_lifecycle_and_shared_buffer_bit_exact() {
        let ring = test_ring(HEADER_LEN + 8 * 4 * 4);
        let mut sink = SharedBufferSink::new(Arc::clone(&ring));
        let px: Vec<u8> = (0..(8 * 4 * 4))
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect();
        let make = |generation| FrameHandle {
            session_id: "s1",
            generation,
            variant: FrameVariant::After,
            roi: None,
            params_version: generation * 3,
            level: 2,
            is_final: generation == 3,
            width: 8,
            height: 4,
            stride: 32,
            dirty: None,
            pixels: &px,
        };

        let s0 = sink.present(make(1)).unwrap().expect("slot 0");
        let s1 = sink.present(make(2)).unwrap().expect("slot 1");
        let s2 = sink.present(make(3)).unwrap().expect("slot 2");
        assert_eq!([s0, s1, s2], [0, 1, 2]);
        assert_eq!(sink.present(make(4)), Err(SinkError::Busy));

        // Verify 32-byte LRPF header and pixel bytes in slot 2.
        let raw = ring.snapshot(s2).expect("bytes");
        assert_eq!(u32::from_le_bytes(raw[0..4].try_into().unwrap()), MAGIC);
        assert_eq!(u32::from_le_bytes(raw[4..8].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(raw[8..12].try_into().unwrap()), 4);
        assert_eq!(u32::from_le_bytes(raw[12..16].try_into().unwrap()), 32);
        assert_eq!(u16::from_le_bytes(raw[16..18].try_into().unwrap()), 1);
        assert_eq!(
            u16::from_le_bytes(raw[18..20].try_into().unwrap()),
            FLAG_FINAL
        );
        assert_eq!(u32::from_le_bytes(raw[20..24].try_into().unwrap()), 3);
        assert_eq!(u64::from_le_bytes(raw[24..32].try_into().unwrap()), 9);
        assert_eq!(&raw[HEADER_LEN..], &px[..]);

        // Releasing slot 0 makes it reusable without touching slots 1 and 2.
        sink.release(s0);
        assert_eq!(sink.present(make(4)).unwrap(), Some(s0));
    }

    // TC-INT-PYR-010: probe_sink follows ADR-012 order and records fallback reasons.
    #[test]
    fn probe_sink_prefers_shared_buffer_and_falls_back_with_reason() {
        let (_, kind, reasons) = probe_sink_with(
            DEFAULT_SINK_ORDER,
            false,
            || Ok(test_ring(HEADER_LEN + 64)),
            dummy_channel(),
        );
        assert_eq!(kind, SinkKind::SharedBuffer);
        assert!(reasons.is_empty());

        let mut called = false;
        let (_, kind, reasons) = probe_sink_with(
            DEFAULT_SINK_ORDER,
            true,
            || {
                called = true;
                Ok(test_ring(HEADER_LEN + 64))
            },
            dummy_channel(),
        );
        assert!(!called);
        assert_eq!(kind, SinkKind::ChannelRaw);
        assert_eq!(reasons.len(), 1);
        assert_eq!(reasons[0].0, SinkKind::SharedBuffer);
        assert!(reasons[0].1.contains(FORCE_NO_SHAREDBUFFER_ENV));

        let (_, kind, reasons) = probe_sink_with(
            DEFAULT_SINK_ORDER,
            false,
            || Err(SinkError::Unsupported("ICoreWebView2_17")),
            dummy_channel(),
        );
        assert_eq!(kind, SinkKind::ChannelRaw);
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].1.contains("ICoreWebView2_17"));
    }

    // TC-INT-PYR-010: FrameQueue pipelines 3 SharedBuffer slots, coalesces overflow, releases on
    // consumed, and frees remaining in-flight slots on drop.
    #[test]
    fn frame_queue_manages_shared_buffer_slots_and_releases_on_drop() {
        let ring = test_ring(HEADER_LEN + 16);
        let events = Arc::new(Mutex::new(Vec::<DevPreviewFrame>::new()));
        let seen = Arc::clone(&events);
        let queue = FrameQueue::with_sink(
            "s1".into(),
            Box::new(SharedBufferSink::new(Arc::clone(&ring))),
            RING_SLOTS,
            Box::new(move |ev| seen.lock().unwrap().push(ev)),
        );
        let owned = |generation| OwnedFrame {
            generation,
            variant: FrameVariant::After,
            params_version: generation,
            level: 2,
            is_final: true,
            width: 2,
            height: 2,
            rgba8: vec![u8::try_from(generation).unwrap(); 16],
        };

        for g in 1..=5 {
            queue.push(owned(g));
        }
        // Only 3 slots in flight; gen 4 was coalesced by gen 5.
        {
            let evs = events.lock().unwrap();
            assert_eq!(evs.len(), 3);
            assert_eq!(
                evs.iter()
                    .map(|e| (e.generation, e.slot))
                    .collect::<Vec<_>>(),
                vec![(1, Some(0)), (2, Some(1)), (3, Some(2))]
            );
        }

        // Consuming gen 1 releases slot 0 and immediately dispatches gen 5 into slot 0.
        queue.consumed(1);
        {
            let evs = events.lock().unwrap();
            assert_eq!(evs.len(), 4);
            assert_eq!((evs[3].generation, evs[3].slot), (5, Some(0)));
        }

        // Dropping the queue releases all still-in-flight slots (0, 1, 2).
        drop(queue);
        assert_eq!(ring.ring.acquire(), Some(0));
        assert_eq!(ring.ring.acquire(), Some(1));
        assert_eq!(ring.ring.acquire(), Some(2));
    }
}
