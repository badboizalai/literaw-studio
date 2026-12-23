//! Rendered frames → `PreviewSink` (SPEC-F02) + `dev://preview-frame` (SPEC-P11 REQ-P11-23,
//! DEC-028; T-P11-15). The render side of a session owns one [`FrameSender`] and calls it from
//! `ImageLoad::render`.
//!
//! shortcut: no real sink yet (`SharedBuffer` / `ChannelRaw`, ADR-012), so the trait has only
//! `present`; add `caps`/`resize`/`release` with the first one.

use literaw_core::graph::Roi;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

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
