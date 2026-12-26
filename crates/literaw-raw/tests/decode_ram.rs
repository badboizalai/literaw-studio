//! TC-PERF-RAW-004 & TC-INT-RAW-016: temporary decode RAM budget via a counting allocator.
#![allow(clippy::unwrap_used)]

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use literaw_raw::{DecodeLimits, DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use tokio_util::sync::CancellationToken;

struct CountingAlloc;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: delegates directly to `System` and only updates atomic counters.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded to `System::alloc`.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let cur = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(cur, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

const BUDGET_OVERHEAD_BYTES: usize = 64 * 1024 * 1024;

// TC-PERF-RAW-004, TC-INT-RAW-016
#[test]
fn decode_temporary_ram_stays_within_budget() {
    let bytes = common::dng(1, &[]);
    let src = RawSource::from_bytes(Arc::from(bytes), "dng").unwrap();
    let opts = DecodeOptions {
        limits: DecodeLimits::default(),
        with_meta: true,
    };
    let cancel = CancellationToken::new();

    let baseline = CURRENT.load(Ordering::SeqCst);
    PEAK.store(baseline, Ordering::SeqCst);

    let img = LibRawDecoder.decode(&src, &opts, &cancel).unwrap();
    let peak_delta = PEAK.load(Ordering::SeqCst).saturating_sub(baseline);

    let mosaic_bytes = img.mosaic.len() * std::mem::size_of::<u16>();
    let budget = mosaic_bytes + mosaic_bytes * 15 / 100 + BUDGET_OVERHEAD_BYTES;
    assert!(
        peak_delta <= budget,
        "peak Rust heap delta {peak_delta} B exceeded budget {budget} B (mosaic {mosaic_bytes} B)"
    );
}
