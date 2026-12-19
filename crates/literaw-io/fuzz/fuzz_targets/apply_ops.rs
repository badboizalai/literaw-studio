// TC-UNIT-SIDE-016: `apply_ops` never panics and is all-or-nothing. Input: `[doc, [op, …]]`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use literaw_io::sidecar::{PatchOp, apply_ops, inverse_ops};
use serde_json::Value;

fuzz_target!(|data: &[u8]| {
    let Ok((doc, ops)) = serde_json::from_slice::<(Value, Vec<PatchOp>)>(data) else {
        return;
    };
    for verify in [false, true] {
        let mut next = doc.clone();
        if apply_ops(&mut next, &ops, verify).is_err() {
            assert_eq!(next, doc, "failed patch must leave the document unchanged");
        } else {
            // Undo need not restore byte for byte (empty parents are pruned); it must not panic.
            let _ = apply_ops(&mut next, &inverse_ops(&ops), verify);
        }
    }
});
