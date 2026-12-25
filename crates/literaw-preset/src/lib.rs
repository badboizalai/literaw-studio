//! `literaw-preset` — Preset schema, XMP import/export, amount scaling, packs.
//!
//! SPEC-L01: preset file types, generated JSON Schema and the leaf class/group table.
#![forbid(unsafe_code)]

mod file;
mod library;
mod report;
mod resolve;
mod rules;
mod skin;
pub use skin::*;

pub use file::*;
pub use library::*;
pub use literaw_core::params::AmountRule;
pub use report::*;
pub use resolve::{ApplyPlan, ResolveError, resolve, resolve_wb, retouch_scale};
pub use rules::{PresetClass, PresetGroup, rule_of};

/// Name of this crate; used by the skeleton doc test.
///
/// ```
/// assert_eq!(literaw_preset::CRATE_NAME, "literaw-preset");
/// ```
pub const CRATE_NAME: &str = "literaw-preset";
