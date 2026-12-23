//! speclint — spec-driven gate for LiteRAW Studio (SPEC-F00).
//!
//! Subcommands (see `main.rs`): `check`, `rtm`, `models` (and `models migrate-v2`), `locked`, `ci-lint`.
//! Error codes are stable identifiers defined in `speclint.rules.yaml`.
#![forbid(unsafe_code)]
#![allow(
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::too_many_lines,
    clippy::missing_panics_doc,
    clippy::missing_errors_doc
)]

mod check;
mod cilint;
mod fm;
mod ids;
mod locked;
mod models;
mod rtm;
mod rules;
mod tasks;
mod util;

pub use check::{check, check_text};
pub use cilint::ci_lint;
pub use locked::locked;
pub use models::{Manifest, Profile, Resource, migrate_v2, models};
pub use rtm::{RtmMode, RtmReport, rtm};
pub use rules::Rules;

use std::path::PathBuf;

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
}

/// One finding, with a stable `code` and a `file:line` location.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Diagnostic {
    pub code: String,
    pub level: Level,
    pub file: PathBuf,
    pub line: usize,
    pub message: String,
}

impl Diagnostic {
    pub(crate) fn new(
        rules: &Rules,
        code: &str,
        file: impl Into<PathBuf>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.to_string(),
            level: rules.level(code),
            file: file.into(),
            line: line.max(1),
            message: message.into(),
        }
    }
}

/// True if any diagnostic is an error.
#[must_use]
pub fn has_errors(d: &[Diagnostic]) -> bool {
    d.iter().any(|x| x.level == Level::Error)
}
