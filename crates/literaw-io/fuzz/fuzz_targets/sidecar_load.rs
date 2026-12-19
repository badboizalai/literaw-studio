// TC-UNIT-SIDE-016 (REQ-P13-26): the loader never panics or hangs on arbitrary bytes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_io::sidecar::load;

fuzz_target!(|data: &[u8]| {
    // `load` only takes a path; one file per process so parallel jobs do not collide.
    let path = std::env::temp_dir().join(format!("literaw-fuzz-{}.json", std::process::id()));
    std::fs::write(&path, data).expect("write fuzz input");
    if let Ok(Some(loaded)) = load(&path, "b3:00000000000000000000000000000000", 1) {
        // What loads must also serialize again.
        let _ = loaded.doc.to_value();
    }
});
