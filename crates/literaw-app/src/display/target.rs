//! Preview target of N18 chosen from the sink's capabilities (REQ-P04-14, plan §5).
//!
//! shortcut: no sink reports [`DisplayCaps`] yet and nothing calls this; wire it with the first
//! `PreviewSink` (`session/frames.rs`) and the preview graph.

use std::sync::Arc;

use literaw_color::icc::IccTransformCache;
use literaw_color::icc::TargetKind;
use literaw_color::lut::Lut3d;
use literaw_core::nodes::output::{BitDepth, OutputTarget};

/// What the preview surface and its monitor can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayCaps {
    /// A native surface; otherwise a WebView2 canvas, which manages colour itself.
    pub native_surface: bool,
    /// The sink accepts `display-p3` pixels.
    pub p3_canvas: bool,
    /// The monitor holding the window has a wide gamut.
    pub wide_gamut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewTarget {
    Srgb,
    DisplayP3,
    /// Monitor ICC, native surface only.
    DisplayIcc,
}

impl PreviewTarget {
    #[must_use]
    pub fn from_sink(caps: DisplayCaps) -> Self {
        if caps.native_surface {
            Self::DisplayIcc
        } else if caps.p3_canvas && caps.wide_gamut {
            Self::DisplayP3
        } else {
            Self::Srgb
        }
    }
}

/// Arguments of `OutputTransform::new` for the preview. `target.icc_hash` is also the value of
/// `RenderCtx::display_profile`.
pub struct DisplayOutput {
    pub target: OutputTarget,
    pub lut: Option<Arc<Lut3d>>,
}

impl DisplayOutput {
    /// `monitor_icc` is used by [`PreviewTarget::DisplayIcc`] only; without a usable one the
    /// preview is sRGB.
    #[must_use]
    pub fn resolve(
        preview: PreviewTarget,
        monitor_icc: Option<&[u8]>,
        cache: &IccTransformCache,
    ) -> Self {
        let mut kind = TargetKind::Srgb;
        let mut icc_hash = None;
        let mut lut = None;
        match (preview, monitor_icc) {
            (PreviewTarget::DisplayP3, _) => kind = TargetKind::DisplayP3,
            (PreviewTarget::DisplayIcc, Some(icc)) => match cache.get_or_bake(icc) {
                Ok(baked) => {
                    kind = TargetKind::IccLut;
                    let mut hash = [0; 16];
                    hash.copy_from_slice(&blake3::hash(icc).as_bytes()[..16]);
                    icc_hash = Some(hash);
                    lut = Some(baked);
                }
                Err(error) => tracing::warn!(%error, "monitor ICC unusable, preview in sRGB"),
            },
            _ => {}
        }
        Self {
            target: OutputTarget {
                kind,
                icc_hash,
                bits: BitDepth::U8,
                dither: true,
            },
            lut,
        }
    }
}
