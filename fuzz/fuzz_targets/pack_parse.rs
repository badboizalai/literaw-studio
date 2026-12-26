#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use literaw_preset::check_pack;

fuzz_target!(|data: &[u8]| {
    let _ = check_pack(Cursor::new(data), &[]);
});
