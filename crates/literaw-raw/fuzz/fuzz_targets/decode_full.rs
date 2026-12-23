// TC-UNIT-RAW-010
#![no_main]

mod common;

use libfuzzer_sys::fuzz_target;
use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder};
use tokio_util::sync::CancellationToken;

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
