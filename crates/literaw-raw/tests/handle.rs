//! `LibRawHandle` RAII + callback tests (SPEC-P01 T-P01-03).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use literaw_raw::handle::LibRawHandle;
use literaw_raw::{DecodeLimits, FileKind, RawError};
use tokio_util::sync::CancellationToken;

const W: u32 = 64;
const H: u32 = 48;

/// Tests run one at a time so the heap measurement in `cycles_do_not_leak` sees no other test.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Minimal uncompressed little-endian Bayer DNG (RGGB, 16-bit), `W`×`H`.
fn synthetic_dng() -> Vec<u8> {
    // (tag, type, count, value bytes); types: 1 BYTE, 2 ASCII, 3 SHORT, 4 LONG.
    let pixels = W * H * 2;
    let short = |v: u16| v.to_le_bytes().to_vec();
    let long = |v: u32| v.to_le_bytes().to_vec();
    let mut entries: Vec<(u16, u16, u32, Vec<u8>)> = vec![
        (254, 4, 1, long(0)),
        (256, 4, 1, long(W)),
        (257, 4, 1, long(H)),
        (258, 3, 1, short(16)),
        (259, 3, 1, short(1)),
        (262, 3, 1, short(32803)),
        (271, 2, 8, b"Literaw\0".to_vec()),
        (272, 2, 10, b"Synthetic\0".to_vec()),
        (273, 4, 1, long(0)), // strip offset, patched below
        (277, 3, 1, short(1)),
        (278, 4, 1, long(H)),
        (279, 4, 1, long(pixels)),
        (284, 3, 1, short(1)),
        (33421, 3, 2, [short(2), short(2)].concat()),
        (33422, 1, 4, vec![0, 1, 1, 2]),
        (50706, 1, 4, vec![1, 4, 0, 0]),
        (50708, 2, 18, b"Literaw Synthetic\0".to_vec()),
    ];
    let ifd_len = 2 + entries.len() * 12 + 4;
    let mut extra_off = 8 + ifd_len;
    let extra_len: usize = entries
        .iter()
        .filter(|e| e.3.len() > 4)
        .map(|e| e.3.len())
        .sum();
    let strip_off = u32::try_from(extra_off + extra_len).unwrap();
    entries[8].3 = long(strip_off);

    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&u16::try_from(entries.len()).unwrap().to_le_bytes());
    let mut extra = Vec::new();
    for (tag, ty, count, val) in &entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        if val.len() > 4 {
            out.extend_from_slice(&u32::try_from(extra_off).unwrap().to_le_bytes());
            extra_off += val.len();
            extra.extend_from_slice(val);
        } else {
            let mut v = val.clone();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        }
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extra);
    assert_eq!(out.len(), strip_off as usize);
    for i in 0..W * H {
        out.extend_from_slice(&u16::try_from(i % 4096).unwrap().to_le_bytes());
    }
    out
}

#[test]
fn open_unpack_synthetic_dng() {
    let _serial = serial();
    let buf = synthetic_dng();
    let mut h = LibRawHandle::new(&DecodeLimits::default(), CancellationToken::new()).unwrap();
    h.open_buffer(&buf).unwrap();
    assert_eq!(u32::from(h.data().sizes.raw_width), W);
    assert_eq!(u32::from(h.data().sizes.raw_height), H);
    h.unpack().unwrap();
    assert!(!h.data().rawdata.raw_image.is_null());
    assert_eq!(h.data_errors(), 0);
    h.recycle();
}

// TC-UNIT-RAW-007: a cancelled token stops LibRaw at its next progress callback (<= 100 ms) and
// returns `Cancelled`; the handle stays usable and Drop releases it.
#[test]
fn cancel_returns_cancelled_within_100ms() {
    let _serial = serial();
    let buf = synthetic_dng();
    let token = CancellationToken::new();

    let mut h = LibRawHandle::new(&DecodeLimits::default(), token.clone()).unwrap();
    token.cancel();
    let t = Instant::now();
    assert!(matches!(h.open_buffer(&buf), Err(RawError::Cancelled)));
    assert!(t.elapsed() <= Duration::from_millis(if cfg!(debug_assertions) { 1_000 } else { 100 }));

    let token = CancellationToken::new();
    let mut h = LibRawHandle::new(&DecodeLimits::default(), token.clone()).unwrap();
    h.open_buffer(&buf).unwrap();
    token.cancel();
    let t = Instant::now();
    assert!(matches!(h.unpack(), Err(RawError::Cancelled)));
    assert!(t.elapsed() <= Duration::from_millis(if cfg!(debug_assertions) { 1_000 } else { 100 }));
}

// TC-UNIT-RAW-007: an exceeded `max_time` aborts through the same callback as `Limit{time}`.
#[test]
fn deadline_maps_to_time_limit() {
    let _serial = serial();
    let buf = synthetic_dng();
    let limits = DecodeLimits {
        max_time: Duration::ZERO,
        ..DecodeLimits::default()
    };
    let mut h = LibRawHandle::new(&limits, CancellationToken::new()).unwrap();
    assert!(matches!(
        h.open_buffer(&buf),
        Err(RawError::Limit { kind: "time" })
    ));
}

#[test]
fn non_raw_buffer_is_not_raw() {
    let _serial = serial();
    let mut buf = vec![0xFF, 0xD8, 0xFF, 0xE0];
    buf.resize(4096, 0);
    let mut h = LibRawHandle::new(&DecodeLimits::default(), CancellationToken::new()).unwrap();
    assert!(matches!(
        h.open_buffer(&buf),
        Err(RawError::NotRaw {
            detected: FileKind::Jpeg
        })
    ));
}

// TC-UNIT-RAW-007 (no leak): repeated new/open/cancel/drop cycles keep the process heap flat.
// glibc `mallinfo2` counts both Rust (System -> malloc) and LibRaw allocations.
// shortcut: glibc-only; Windows/MSVC leak coverage needs the ASan CI job (not in this task).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn cycles_do_not_leak() {
    fn in_use() -> usize {
        // SAFETY: `mallinfo2` only reads allocator statistics.
        let m = unsafe { libc::mallinfo2() };
        m.uordblks + m.hblkhd // heap chunks + large mmap'd blocks
    }
    let _serial = serial();
    let buf = synthetic_dng();
    let cycle = |cancel_at_unpack: bool| {
        let token = CancellationToken::new();
        let mut h = LibRawHandle::new(&DecodeLimits::default(), token.clone()).unwrap();
        h.open_buffer(&buf).unwrap();
        if cancel_at_unpack {
            token.cancel();
            assert!(matches!(h.unpack(), Err(RawError::Cancelled)));
        } else {
            h.unpack().unwrap();
        }
    };
    for i in 0..10 {
        cycle(i % 2 == 0);
    }
    let before = in_use();
    for i in 0..200 {
        cycle(i % 2 == 0);
    }
    let grown = in_use().saturating_sub(before);
    // Leaking one handle per cycle grows the heap by megabytes over 200 cycles.
    assert!(
        grown < 256 * 1024,
        "heap grew {grown} bytes over 200 cycles"
    );
}
