#![no_main]

// SPEC-L02 T-L02-03 (REQ-L02-02, NFR-032, IMP-SEC-003, TC-UNIT-XMP-001):
// Safe XMP parser must never panic, expand custom entities, or exceed memory bounds.

use libfuzzer_sys::fuzz_target;
use literaw_preset::xmp::parse_xmp;

fuzz_target!(|data: &[u8]| {
    let _ = parse_xmp(data);
});
