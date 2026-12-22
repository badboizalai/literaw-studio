// TC-UNIT-RAW-010
#![no_main]

mod common;

use libfuzzer_sys::fuzz_target;
use literaw_raw::RawError;
use literaw_raw::handle::LibRawHandle;
use literaw_raw::limits::{check_dimensions, check_header};
use literaw_raw::orientation::flip_to_exif;
use tokio_util::sync::CancellationToken;

// shortcut: there is no `LibRawDecoder::decode` yet, so this runs the same steps by hand
// (limits, open, limits, unpack); call `decode` and check mosaic/black/white once it exists.
fn decode(bytes: &[u8]) -> Result<(), RawError> {
    let limits = common::limits();
    check_header(bytes, &limits)?;
    let mut handle = LibRawHandle::new(&limits, CancellationToken::new())?;
    handle.open_buffer(bytes)?;
    let s = &handle.data().sizes;
    check_dimensions(
        (s.raw_width.into(), s.raw_height.into()),
        (s.width.into(), s.height.into()),
        &limits,
    )?;
    handle.unpack()?;
    let flip = handle.data().sizes.flip;
    assert!(flip_to_exif(flip).is_none_or(|o| (1..=8).contains(&o)));
    Ok(())
}

fuzz_target!(|data: &[u8]| {
    if let Some(src) = common::source(data) {
        let _ = decode(src.as_bytes());
    }
});
