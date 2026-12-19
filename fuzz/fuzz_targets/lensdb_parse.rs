#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_core::optics::db::LensDb;

fuzz_target!(|data: &[u8]| {
    let _ = LensDb::parse(data);
});
