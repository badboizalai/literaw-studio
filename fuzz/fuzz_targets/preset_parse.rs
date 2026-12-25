#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_preset::load_preset;

fuzz_target!(|data: &[u8]| {
    let _ = load_preset(data);
});
