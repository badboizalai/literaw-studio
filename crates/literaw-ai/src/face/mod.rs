//! SPEC-M03 — phát hiện khuôn mặt + 478 landmark.

mod analyzer;
mod anchors;
mod decode;
mod detector;
#[cfg(feature = "face-full-range")]
mod detector_full;
mod landmarks;
mod matching;
mod metrics;
mod multiscale;
mod nms;
mod quality;
pub mod regions;
mod roi;
mod source;

pub use analyzer::*;
pub use anchors::*;
pub use decode::*;
pub use detector::*;
#[cfg(feature = "face-full-range")]
pub use detector_full::*;
pub use landmarks::*;
pub use matching::{DEFAULT_FACE_MATCH_MIN_IOU, match_faces};
pub use metrics::*;
pub use multiscale::*;
pub use nms::*;
pub use quality::*;
pub use roi::*;
pub use source::*;
