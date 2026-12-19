#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_color::dcp::{DcpLimits, parse_dcp};

fuzz_target!(|data: &[u8]| {
    let _ = parse_dcp(data, &DcpLimits::default());
});
