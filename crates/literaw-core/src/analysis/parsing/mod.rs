//! SPEC-M04 — Face/skin parsing phần cần toán màu Oklab (`literaw-color`):
//! skin cổ điển, ghép lớp (`face_skin`/`body_skin`/`neck`/hair), teeth heuristic,
//! confidence và điều phối `PersonParsingService` (A03).
#![forbid(unsafe_code)]

pub mod classic;
pub mod compose;
pub mod confidence;
mod node;
pub mod service;
pub mod teeth;

pub use classic::*;
pub use compose::*;
pub use confidence::*;
pub use node::{PersonParsingOutput, run_person_parsing};
pub use service::*;
pub use teeth::*;
