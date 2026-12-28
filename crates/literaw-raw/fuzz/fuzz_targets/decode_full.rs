// TC-UNIT-RAW-010
#![no_main]

mod common;

use libfuzzer_sys::fuzz_target;
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder};
use tokio_util::sync::CancellationToken;

// Upstream LibRaw leak, on corrupt files only: `kodak_jpeg_load_raw` throws before
// `jpeg_destroy_decompress`. third_party/libraw is not ours to patch.
#[unsafe(no_mangle)]
pub extern "C" fn __lsan_default_suppressions() -> *const std::ffi::c_char {
    c"leak:LibRaw::kodak_jpeg_load_raw\n".as_ptr()
}

fuzz_target!(|data: &[u8]| {
    let Some(src) = common::source(data) else {
        return;
    };
    let opts = DecodeOptions {
        limits: common::limits(),
        ..DecodeOptions::default()
    };
    if let Ok(img) = LibRawDecoder.decode(&src, &opts, &CancellationToken::new()) {
        assert_eq!(img.mosaic.len(), img.width as usize * img.height as usize);
        assert!(img.color.black_per_cfa.iter().all(|&b| b < img.color.white));
        assert!((1..=8).contains(&img.orientation));
    }
});
