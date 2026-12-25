//! Replays the `decode_full` fuzz regressions without cargo-fuzz.
#![allow(clippy::unwrap_used)]

#[path = "../fuzz/fuzz_targets/common.rs"]
mod common;

use std::{fs, path::Path};

use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder};
use tokio_util::sync::CancellationToken;

// TC-UNIT-RAW-010
#[test]
fn decode_full_regressions_preserve_invariants() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/regressions/decode_full");
    let opts = DecodeOptions {
        limits: common::limits(),
        ..DecodeOptions::default()
    };
    let mut replayed = 0;
    for entry in fs::read_dir(corpus).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let path = entry.path();
        let data = fs::read(&path).unwrap();
        let Some(src) = common::source(&data) else {
            continue;
        };
        replayed += 1;
        if let Ok(img) = LibRawDecoder.decode(&src, &opts, &CancellationToken::new()) {
            assert_eq!(
                img.mosaic.len(),
                img.width as usize * img.height as usize,
                "{}",
                path.display()
            );
            assert!(
                img.color.black_per_cfa.iter().all(|&b| b < img.color.white),
                "{}: black {:?}, white {}",
                path.display(),
                img.color.black_per_cfa,
                img.color.white
            );
            assert!((1..=8).contains(&img.orientation), "{}", path.display());
        }
    }
    assert!(replayed > 0, "empty decode_full regression corpus");
}
