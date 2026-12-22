//! Limits shared by the targets (contracts/fuzz-targets.md).

use std::time::Duration;

use literaw_raw::{DecodeLimits, RawSource};

pub const MAX_INPUT: usize = 8 << 20;

pub fn limits() -> DecodeLimits {
    DecodeLimits {
        max_pixels: 16_000_000,
        max_mem_mb: 256,
        max_time: Duration::from_secs(2),
        ..DecodeLimits::default()
    }
}

pub fn source(data: &[u8]) -> Option<RawSource> {
    if data.len() > MAX_INPUT {
        return None;
    }
    RawSource::from_bytes(data.into(), "dng").ok()
}
