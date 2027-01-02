//! Fail-closed guard scaffold for T-D06-04.

use serde_json::Value;

#[derive(Default)]
pub struct RuntimeSensitive {
    pub home: Option<String>,
    pub username: Option<String>,
    pub computer_name: Option<String>,
    pub recent_file_stems: Vec<String>,
    pub license_lid: Option<String>,
    pub machine_hash: Option<String>,
}

pub enum GuardVerdict {
    Clean,
    Blocked { category: &'static str },
}

#[non_exhaustive]
pub struct PiiGuard;

impl PiiGuard {
    #[must_use]
    pub fn new(_rt: RuntimeSensitive) -> Self {
        Self
    }

    /// Blocks every payload pending the scanner in T-D06-04.
    #[must_use]
    pub fn check(&self, _value: &Value) -> GuardVerdict {
        GuardVerdict::Blocked {
            category: "guard_pending",
        }
    }

    /// Placeholder for in-place UTF-8 and UTF-16LE scrubbing in T-D06-04.
    pub fn scrub_minidump(&self, _bytes: &mut [u8]) {}
}
