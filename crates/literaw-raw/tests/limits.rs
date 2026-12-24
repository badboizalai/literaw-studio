//! Resource limit tests (SPEC-P01 T-P01-06, REQ-P01-10, AC-P01-07).
#![allow(clippy::unwrap_used)]

mod common;

use std::time::{Duration, Instant};

use literaw_raw::handle::LibRawHandle;
use literaw_raw::limits::{check_dimensions, check_header};
use literaw_raw::{DecodeLimits, RawError};
use tokio_util::sync::CancellationToken;

const HUGE_DNG: &[u8] = include_bytes!("fixtures/huge_dims.dng");

fn kind(r: Result<(), RawError>) -> Option<&'static str> {
    match r {
        Ok(()) => None,
        Err(RawError::Limit { kind }) => Some(kind),
        Err(e) => panic!("unexpected error {e}"),
    }
}

/// Big- or little-endian TIFF: IFD0 has only `SubIFDs` (or a self-loop), the SubIFD declares `w`×`h`.
fn tiff_with_subifd(big: bool, w: u32, h: u32) -> Vec<u8> {
    let u16b = |v: u16| {
        if big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let u32b = |v: u32| {
        if big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        }
    };
    let mut out = if big { b"MM".to_vec() } else { b"II".to_vec() };
    out.extend(u16b(42));
    out.extend(u32b(8));
    // IFD0 at 8: one entry (SubIFDs -> 26), next IFD -> itself.
    out.extend(u16b(1));
    out.extend(u16b(330));
    out.extend(u16b(4));
    out.extend(u32b(1));
    out.extend(u32b(26));
    out.extend(u32b(8));
    // SubIFD at 26.
    out.extend(u16b(2));
    for (tag, v) in [(256, w), (257, h)] {
        out.extend(u16b(tag));
        out.extend(u16b(4));
        out.extend(u32b(1));
        out.extend(u32b(v));
    }
    out.extend(u32b(0));
    out
}

// TC-UNIT-RAW-006
#[test]
fn huge_dng_is_a_pixel_limit_before_libraw() {
    let t = Instant::now();
    assert_eq!(
        kind(check_header(HUGE_DNG, &DecodeLimits::default())),
        Some("pixels")
    );
    assert!(t.elapsed() <= Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 50 }));
}

// TC-UNIT-RAW-006
#[test]
fn header_check_follows_subifds_in_both_byte_orders() {
    let limits = DecodeLimits::default();
    for big in [false, true] {
        let huge = tiff_with_subifd(big, 100_000, 100_000);
        assert_eq!(kind(check_header(&huge, &limits)), Some("pixels"));
        let ok = tiff_with_subifd(big, 11_648, 8_736);
        assert_eq!(kind(check_header(&ok, &limits)), None);
    }
}

// TC-UNIT-RAW-006: damaged or non-TIFF input is left for the decoder to reject.
#[test]
fn header_check_ignores_what_it_cannot_read() {
    let limits = DecodeLimits::default();
    let full = tiff_with_subifd(false, 100_000, 100_000);
    for len in 0..40 {
        assert_eq!(kind(check_header(&full[..len], &limits)), None, "{len}");
    }
    assert_eq!(kind(check_header(b"not a tiff at all", &limits)), None);
    assert_eq!(kind(check_header(b"II*\0\xFF\xFF\xFF\xFF", &limits)), None);
}

// TC-UNIT-RAW-006
#[test]
fn dimension_limits_by_kind() {
    let d = DecodeLimits::default();
    // 102 MP (GFX100S II) fits the defaults.
    assert_eq!(
        kind(check_dimensions((11_808, 8_754), (11_648, 8_736), &d)),
        None
    );
    assert_eq!(
        kind(check_dimensions((20_000, 20_000), (100, 100), &d)),
        Some("pixels")
    );
    assert_eq!(
        kind(check_dimensions((40_000, 100), (40_000, 100), &d)),
        Some("edge")
    );
    // 1000x1000 needs 2 MB + 2 MB + 64 MiB.
    let at = |max_mem_mb| DecodeLimits {
        max_mem_mb,
        ..DecodeLimits::default()
    };
    let size = (1000, 1000);
    assert_eq!(kind(check_dimensions(size, size, &at(68))), None);
    assert_eq!(kind(check_dimensions(size, size, &at(67))), Some("memory"));
    assert_eq!(
        kind(check_dimensions((u32::MAX, u32::MAX), size, &d)),
        Some("pixels")
    );
}

// TC-UNIT-RAW-006: memory budget is min(2 GiB, 0.4 * RAM).
#[test]
fn memory_budget_follows_ram() {
    assert_eq!(DecodeLimits::for_total_ram(4 << 30).max_mem_mb, 1638);
    assert_eq!(DecodeLimits::for_total_ram(64 << 30).max_mem_mb, 2048);
    assert_eq!(DecodeLimits::for_total_ram(u64::MAX).max_mem_mb, 2048);
}

// TC-UNIT-RAW-006: the decode time limit is enforced by the handle's progress callback.
#[test]
fn expired_time_limit_is_reported() {
    let limits = DecodeLimits {
        max_time: Duration::ZERO,
        ..DecodeLimits::default()
    };
    let buf = common::dng(1, &[]);
    let mut h = LibRawHandle::new(&limits, CancellationToken::default()).unwrap();
    assert_eq!(kind(h.open_buffer(&buf)), Some("time"));
}
