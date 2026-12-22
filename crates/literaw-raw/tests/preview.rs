//! Embedded preview extraction (SPEC-P01 T-P01-08, REQ-P01-04/05).
//! Synthetic files only: real per-brand previews and Tier B timing are not covered here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{dng, jpeg};
use literaw_raw::{DecodeLimits, EmbeddedPreview, RawSource, embedded_preview};

fn extract(file: Vec<u8>, max_edge: u32) -> Option<EmbeddedPreview> {
    let src = RawSource::from_bytes(Arc::from(file), "dng").unwrap();
    embedded_preview(&src, max_edge, &DecodeLimits::default()).unwrap()
}

fn three_sizes() -> Vec<(u16, u16, Vec<u8>)> {
    [(160, 120), (1620, 1080), (6000, 4000)]
        .map(|(w, h)| (w, h, jpeg(w, h, 0xC0)))
        .to_vec()
}

// TC-INT-RAW-010: the largest preview within `max_edge`, original bytes, not re-encoded.
#[test]
fn tc_int_raw_010_picks_largest_within_max_edge() {
    let p = extract(dng(1, &three_sizes()), 2560).unwrap();
    assert_eq!((p.width, p.height), (1620, 1080));
    assert_eq!(&*p.jpeg, jpeg(1620, 1080, 0xC0).as_slice());
    assert!(!p.reencoded);
    assert_eq!(p.orientation, 1);
}

// TC-INT-RAW-010: nothing fits → the largest preview.
#[test]
fn tc_int_raw_010_falls_back_to_largest() {
    let p = extract(dng(1, &three_sizes()), 100).unwrap();
    assert_eq!((p.width, p.height), (6000, 4000));
}

// TC-INT-RAW-010: orientation comes from LibRaw `flip`.
#[test]
fn tc_int_raw_010_orientation() {
    for exif in [1, 3, 6, 8] {
        let p = extract(dng(exif, &three_sizes()), 2560).unwrap();
        assert_eq!(u16::from(p.orientation), exif);
    }
}

// REQ-P01-05: no preview → `Ok(None)`.
#[test]
fn tc_int_raw_010_no_preview_is_none() {
    assert!(extract(dng(1, &[]), 2560).is_none());
}

// REQ-P01-05: broken previews are skipped; only broken ones → `Ok(None)`.
#[test]
fn tc_int_raw_010_broken_preview_is_skipped() {
    let mut no_eoi = jpeg(2000, 1500, 0xC0);
    no_eoi.truncate(no_eoi.len() - 2);
    let bad = vec![
        (2000, 1500, no_eoi),
        (1900, 1400, vec![0xAB; 200]),
        (1800, 1300, jpeg(1800, 1300, 0xC3)), // lossless JPEG: raw data, not displayable
        (1700, 1200, jpeg(0, 0, 0xC0)),
    ];
    assert!(extract(dng(1, &bad), 2560).is_none());

    let mut with_good = bad;
    with_good.push((160, 120, jpeg(160, 120, 0xC2)));
    assert_eq!(extract(dng(1, &with_good), 2560).unwrap().width, 160);
}

// V-P01-Q02 (Q-P01-02): how much of a large mapped file LibRaw reads in `open_buffer`. The file
// is evicted from the page cache first, so `mincore` shows what was read.
#[cfg(target_os = "linux")]
#[test]
fn v_p01_q02_open_buffer_does_not_read_whole_file() {
    use std::io::Write;
    use std::os::fd::AsRawFd;

    use literaw_raw::handle::LibRawHandle;
    use tokio_util::sync::CancellationToken;

    const LEN: usize = 64 << 20;
    let mut file = tempfile::tempfile_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut bytes = dng(1, &three_sizes());
    bytes.resize(LEN, 0x5A);
    file.write_all(&bytes).unwrap();
    file.sync_all().unwrap();
    // SAFETY: valid descriptor; the advice only drops clean page-cache pages.
    let rc = unsafe { libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    assert_eq!(rc, 0);

    // SAFETY: private temporary file, not modified while mapped.
    let map = unsafe { memmap2::Mmap::map(&file) }.unwrap();
    map.advise(memmap2::Advice::Random).unwrap(); // no readahead: count only touched pages
    // SAFETY: `sysconf` has no preconditions.
    let page = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap();
    let resident = || {
        let mut v = vec![0u8; LEN.div_ceil(page)];
        // SAFETY: the range is exactly the live mapping and `v` has one byte per page.
        let rc = unsafe { libc::mincore(map.as_ptr().cast_mut().cast(), LEN, v.as_mut_ptr()) };
        assert_eq!(rc, 0);
        v.iter().filter(|&&b| b & 1 != 0).count() * page
    };
    let before = resident();
    let mut h = LibRawHandle::new(&DecodeLimits::default(), CancellationToken::new()).unwrap();
    h.open_buffer(&map).unwrap();
    let after = resident();
    println!("V-P01-Q02: file {LEN} B, resident before {before} B, after open_buffer {after} B");
    assert!(before < LEN / 8, "page cache was not evicted: {before} B");
    assert!(after < LEN / 8, "open_buffer read {after} of {LEN} B");
}
