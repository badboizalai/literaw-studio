// TC-UNIT-RAW-012
#![no_main]

mod common;

use libfuzzer_sys::fuzz_target;
use literaw_raw::embedded_preview;

fuzz_target!(|data: &[u8]| {
    let Some(src) = common::source(data) else {
        return;
    };
    if let Ok(Some(p)) = embedded_preview(&src, 2560, &common::limits()) {
        assert!(p.jpeg.starts_with(&[0xFF, 0xD8]));
        assert!(p.width > 0 && p.height > 0);
        assert!((1..=8).contains(&p.orientation));
    }
});
