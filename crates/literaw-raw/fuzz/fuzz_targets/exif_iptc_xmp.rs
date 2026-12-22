// TC-UNIT-RAW-013
#![no_main]

mod common;

use icu_normalizer::ComposingNormalizerBorrowed;
use libfuzzer_sys::arbitrary::{self, Arbitrary};
use libfuzzer_sys::fuzz_target;
use literaw_raw::iptc::parse_iim;
use literaw_raw::meta::metadata;

// shortcut: no XMP field until the XMP parser (T-P01-12) exists.
#[derive(Arbitrary, Debug)]
struct Input<'a> {
    iptc: &'a [u8],
    tiff_ifd: &'a [u8],
}

fuzz_target!(|input: Input| {
    let f = parse_iim(input.iptc);
    let nfc = ComposingNormalizerBorrowed::new_nfc();
    let single = [&f.caption, &f.city, &f.country, &f.creator];
    for s in single.into_iter().flatten().chain(&f.keywords) {
        assert!(nfc.is_normalized(s));
    }

    let _ = exif::Reader::new().read_raw(input.tiff_ifd.to_vec());
    // The kamadak-exif wrapper is private; `metadata` is its public entry.
    if let Some(src) = common::source(input.tiff_ifd) {
        let _ = metadata(&src, &common::limits(), true);
    }
});
