//! Rendered frames → `PreviewSink` (SPEC-F02) + `dev://preview-frame` (SPEC-P11 REQ-P11-23,
//! DEC-028; T-P11-15). The render side of a session owns one [`FrameSender`] and calls it from
//! `ImageLoad::render`.
//!
//! [`ChannelRaw`] is the only sink so far (ADR-012 C3); [`FrameQueue`] keeps it from running ahead
//! of the UI. `SharedBuffer` comes with T-P11-21.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use literaw_core::graph::{NodeCache, Roi};
use literaw_core::pyramid::PreviewPyramid;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::ipc::Channel;
use tauri::{AppHandle, Listener, Manager, Runtime};
use tauri_specta::Event;

use super::events::DevSidecarState;
use super::history_commands::DevHistoryChanged;
use crate::develop::auto_commands::AutoToneFrames;
use crate::develop::color_sample_commands::SampleFrames;
use crate::develop::wb_commands::WbFrames;
use crate::ipc::events::{
    DevOpenFailed, DevParamsChanged, DevPreviewFrameConsumed, DevRenderState, emit_checked,
};
use crate::ipc::frames::{Bin, MAX_FRAME_LEN};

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
}
/// `LRPF` header of `SPEC-F02` `contracts/preview-sink.md` §2, little-endian.
const HEADER_LEN: usize = 32;
const MAGIC: u32 = 0x4C52_5046;
const FORMAT_RGBA8_SRGB: u16 = 1;
const FLAG_FINAL: u16 = 1;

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
        for v in [MAGIC, frame.width, frame.height, frame.stride] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&FORMAT_RGBA8_SRGB.to_le_bytes());
        let flags = if frame.is_final { FLAG_FINAL } else { 0 };
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&frame.generation.to_le_bytes());
        out.extend_from_slice(&u64::from(frame.params_version).to_le_bytes());
        out.extend_from_slice(frame.pixels);
        self.0
            .send(Bin(out))
            .map_err(|e| SinkError::Io(e.to_string()))?;
        Ok(None)
    }
}

/// `level`, or the finest coarser one whose whole frame fits [`ChannelRaw`].
pub(super) fn level_that_fits(pyramid: &PreviewPyramid, level: u8) -> u8 {
    (level..4)
        .find(|&l| {
            let (w, h) = pyramid.dims(l);
            w as usize * h as usize * 4 <= MAX_FRAME_LEN - HEADER_LEN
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
    /// `gen` the UI has not consumed yet.
    in_flight: Option<u32>,
    /// The newest unsent frame of each variant, indexed by [`FrameVariant`].
    next: [Option<OwnedFrame>; 2],
}

/// Frames of one session: at most one is on its way to the UI and one per variant waits, always the
/// newest. A slow UI skips frames instead of queueing them.
pub struct FrameQueue {
    session_id: String,
    sender: Mutex<FrameSender<ChannelRaw, Emit>>,
    waiting: Mutex<Waiting>,
}

impl FrameQueue {
    #[must_use]
    pub fn new(session_id: String, sink: ChannelRaw, emit: Emit) -> Self {
        Self {
            session_id,
            sender: Mutex::new(FrameSender::new(sink, emit)),
            waiting: Mutex::default(),
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends `frame` now, or once the UI consumed the one before it.
    pub fn push(&self, frame: OwnedFrame) {
        let mut waiting = self.waiting();
        if waiting.in_flight.is_some() {
            let slot = frame.variant as usize;
            waiting.next[slot] = Some(frame);
            return;
        }
        waiting.in_flight = Some(frame.generation);
        drop(waiting);
        self.send(frame);
    }

    /// The UI is done with frame `generation`; anything but the frame in flight is ignored.
    pub fn consumed(&self, generation: u32) {
        if let Some(frame) = self.advance(generation) {
            self.send(frame);
        }
    }

    /// Ends the flight of `generation` and starts that of the oldest waiting frame.
    fn advance(&self, generation: u32) -> Option<OwnedFrame> {
        let mut waiting = self.waiting();
        if waiting.in_flight != Some(generation) {
            return None;
        }
        let next = waiting
            .next
            .iter_mut()
            .filter(|f| f.is_some())
            .min_by_key(|f| f.as_ref().map(|f| f.generation))
            .and_then(Option::take);
        waiting.in_flight = next.as_ref().map(|f| f.generation);
        next
    }

    /// Only the caller that started a flight gets here, so frames leave one at a time.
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
                Ok(false) => {}
                Err(e) => tracing::warn!(session = self.session_id, error = %e, "frame not sent"),
            }
            // The UI never saw this frame, so it will not report it consumed.
            next = self.advance(frame.generation);
        }
    }
}

/// An event of an open image.
pub enum DevEvent {
    Params(DevParamsChanged),
    Sidecar(DevSidecarState),
    History(DevHistoryChanged),
    Render(DevRenderState),
    Failed(DevOpenFailed),
    Frame(DevPreviewFrame),
}

/// What open images share: the way to the webview, the node cache and the frames the sampling
/// commands read. Kept in Tauri state.
#[derive(Clone)]
pub struct Previews {
    pub(super) emit: Arc<dyn Fn(DevEvent) + Send + Sync>,
    pub(super) cache: Arc<dyn NodeCache>,
    pub(super) samples: SampleFrames,
    pub(super) wb: WbFrames,
    pub(super) auto_tone: AutoToneFrames,
    queues: Arc<Mutex<BTreeMap<String, Arc<FrameQueue>>>>,
}

impl Previews {
    fn queues(&self) -> MutexGuard<'_, BTreeMap<String, Arc<FrameQueue>>> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Connects `session_id` to the channel of the UI.
    pub(super) fn connect(&self, session_id: &str, channel: Channel<Bin>) -> Arc<FrameQueue> {
        let emit = Arc::clone(&self.emit);
        let queue = Arc::new(FrameQueue::new(
            session_id.to_owned(),
            ChannelRaw(channel),
            Box::new(move |event| emit(DevEvent::Frame(event))),
        ));
        self.queues()
            .insert(session_id.to_owned(), Arc::clone(&queue));
        queue
    }

    /// Frees everything held for `session_id`.
    pub(super) fn release(&self, session_id: &str) {
        self.queues().remove(session_id);
        self.samples.remove(session_id);
        self.wb.remove(session_id);
        self.auto_tone.remove(session_id);
        self.cache.clear_session(session_id);
    }

    fn consumed(&self, event: &DevPreviewFrameConsumed) {
        // Its own statement, so sending does not hold the lock of every session.
        let queue = self.queues().get(&event.session_id).cloned();
        if let Some(queue) = queue {
            queue.consumed(event.generation);
        }
    }
}

/// Puts [`Previews`] and the stores of the sampling commands into the state of `app` and listens
/// for consumed frames.
pub fn mount_preview<R: Runtime>(app: &AppHandle<R>, cache: Arc<dyn NodeCache>) {
    let handle = app.clone();
    let previews = Previews {
        emit: Arc::new(move |event| {
            let sent = match event {
                DevEvent::Params(e) => emit_checked(&handle, &e),
                DevEvent::Sidecar(e) => emit_checked(&handle, &e),
                DevEvent::History(e) => emit_checked(&handle, &e),
                DevEvent::Render(e) => emit_checked(&handle, &e),
                DevEvent::Failed(e) => emit_checked(&handle, &e),
                DevEvent::Frame(e) => emit_checked(&handle, &e),
            };
            if let Err(e) = sent {
                tracing::warn!(error = %e, "develop event not sent");
            }
        }),
        cache,
        samples: SampleFrames::default(),
        wb: WbFrames::default(),
        auto_tone: AutoToneFrames::default(),
        queues: Arc::default(),
    };
    app.manage(previews.samples.clone());
    app.manage(previews.wb.clone());
    app.manage(previews.auto_tone.clone());
    app.manage(previews.clone());
    app.listen_any(
        DevPreviewFrameConsumed::NAME,
        move |event| match serde_json::from_str(event.payload()) {
            Ok(event) => previews.consumed(&event),
            Err(e) => tracing::warn!(error = %e, "bad consumed event"),
        },
    );
}
