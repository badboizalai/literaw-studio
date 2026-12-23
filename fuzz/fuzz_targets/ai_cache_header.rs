//! SPEC-M02 T-M02-10: the AI cache record parser must not panic on any bytes.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The key is taken from the input, so that mutations get past the key check.
    let Some(key) = data.get(8..40).and_then(|k| <[u8; 32]>::try_from(k).ok()) else {
        return;
    };
    let _ = literaw_ai::cache::decode_record(&key, data);
});
