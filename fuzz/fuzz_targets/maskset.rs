//! SPEC-M04 T-M04-07: decode arbitrary LRMK payloads without panicking.

#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_ai::parsing::MaskSet;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(set) = MaskSet::from_bytes(bytes) {
        let encoded = set.to_bytes();
        assert!(MaskSet::from_bytes(&encoded).is_ok_and(|decoded| decoded == set));
    }
});
