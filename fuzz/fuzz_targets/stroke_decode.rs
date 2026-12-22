#![no_main]

// SPEC-M01 T-M01-02 (REQ-M01-17, AC-M01-13): giải mã `lrs1`/`zst1` không được panic;
// giải mã thành công thì mã hóa lại phải byte-identical. TC-UNIT-MASK-012.

use libfuzzer_sys::fuzz_target;
use literaw_core::mask::stroke_codec::{decode, decode_raster, encode_quantized};

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(d) = decode(s) {
        assert_eq!(
            encode_quantized(&d.points, d.has_pressure).as_deref(),
            Ok(s)
        );
    }
    let _ = decode_raster(64, 64, s);
});
