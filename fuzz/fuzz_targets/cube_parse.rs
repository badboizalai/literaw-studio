#![no_main]

// SPEC-P08 T-P08-03 (REQ-P08-02, NFR-032, IMP-SEC-003): parser `.cube` không được panic.
// TC-UNIT-PRF-001. Parse thành công thì writer cũng không được panic (round-trip).

use libfuzzer_sys::fuzz_target;
use literaw_io::lut::cube;

fuzz_target!(|data: &[u8]| {
    if let Ok(file) = cube::parse(data) {
        let _ = cube::write(&file);
    }
});
