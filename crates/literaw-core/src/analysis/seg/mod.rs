//! SPEC-M05 — phân đoạn cảnh cổ điển & AI (A05 `SceneSegmentation`).
#![forbid(unsafe_code)]

pub mod person;
pub mod sky_classic;

pub use person::{segment_person, segment_person_from_registry};
pub use sky_classic::{CLASSIC_SKY_IMPL_VERSION, classic_sky, classic_sky_from_analysis};
