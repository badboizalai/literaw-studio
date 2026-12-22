// TC-UNIT-RAW-011
#![no_main]

mod common;

use std::sync::LazyLock;

use jsonschema::Validator;
use libfuzzer_sys::fuzz_target;
use literaw_raw::meta::metadata;

static SCHEMA: LazyLock<Validator> = LazyLock::new(|| {
    let schema = serde_json::from_str(include_str!(
        "../../../../specs/features/SPEC-P01-raw-decode-metadata/contracts/raw-meta.schema.json"
    ))
    .expect("schema is JSON");
    jsonschema::validator_for(&schema).expect("schema compiles")
});

fuzz_target!(|data: &[u8]| {
    let Some(src) = common::source(data) else {
        return;
    };
    if let Ok(meta) = metadata(&src, &common::limits(), true) {
        let json = serde_json::to_value(&meta).expect("ImageMeta serializes");
        // Paths only: the values may be personal data.
        let bad: Vec<String> = SCHEMA
            .iter_errors(&json)
            .map(|e| e.instance_path().to_string())
            .collect();
        assert!(bad.is_empty(), "schema violations at {bad:?}");
    }
});
