//! SPEC-M04 — Face/skin parsing phần cần toán màu Oklab (`literaw-color`):
//! skin cổ điển, ghép lớp (`face_skin`/`body_skin`/`neck`/hair), teeth heuristic,
//! confidence và điều phối `PersonParsingService` (A03).
#![forbid(unsafe_code)]

pub mod classic;
pub mod compose;
pub mod confidence;
pub mod service;
pub mod teeth;

pub use classic::*;
pub use compose::*;
pub use confidence::*;
pub use service::*;
pub use teeth::*;
