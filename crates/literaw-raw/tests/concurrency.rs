//! Parallel decode equals sequential decode, and the same on every OS (SPEC-P01 T-P01-16).
//!
//! shortcut: four synthetic DNGs stand in for the four camera brands of AC-P01-10; switch to the
//! P01-core set once T-P01-13 has it.
#![allow(clippy::unwrap_used)]

mod common;

use std::fmt::Write as _;
use std::sync::Arc;

use literaw_raw::{DecodeOptions, LibRawDecoder, RawDecoder, RawSource};
use tokio_util::sync::CancellationToken;

/// Bayer, X-Trans, cropped `ActiveArea` and rotated.
fn files() -> [(&'static str, Vec<u8>); 4] {
    let xtrans = [
        1, 1, 0, 1, 1, 2, 1, 1, 2, 1, 1, 0, 2, 0, 1, 0, 2, 1, 1, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2,
        0, 2, 1, 2, 0, 1,
    ];
    let area = [1u32, 3, 47, 63]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    [
        ("bayer", common::dng(1, &[])),
        (
            "xtrans",
            common::dng_tagged(
                1,
                &[],
                vec![
                    (33421, 3, 2, vec![6, 0, 6, 0]),
                    (33422, 1, 36, xtrans.to_vec()),
                ],
            ),
        ),
        (
            "cropped",
            common::dng_tagged(1, &[], vec![(50829, 4, 4, area)]),
        ),
        ("rotated", common::dng(6, &[])),
    ]
}

/// `fast_hash width height blake3(mosaic as LE bytes)` of one decode.
fn fingerprint(bytes: &[u8]) -> String {
    let src = RawSource::from_bytes(Arc::from(bytes), "dng").unwrap();
    let img = LibRawDecoder
        .decode(&src, &DecodeOptions::default(), &CancellationToken::new())
        .unwrap();
    let mosaic: Vec<u8> = img.mosaic.iter().flat_map(|v| v.to_le_bytes()).collect();
    format!(
        "{} {} {} {}",
        src.info().fast_hash.0,
        img.width,
        img.height,
        blake3::hash(&mosaic).to_hex()
    )
}

// TC-INT-RAW-015
#[test]
fn four_threads_match_sequential_decode() {
    let files = files();
    let expected = files.each_ref().map(|(_, bytes)| fingerprint(bytes));
    std::thread::scope(|s| {
        for t in 0..4 {
            let (files, expected) = (&files, &expected);
            s.spawn(move || {
                for i in 0..25 {
                    let n = (t + i) % files.len();
                    assert_eq!(fingerprint(&files[n].1), expected[n], "{}", files[n].0);
                }
            });
        }
    });

    // CI runs this on Linux and Windows and diffs the two manifests (AC-P01-11).
    if let Some(path) = std::env::var_os("LITERAW_HASH_OUT") {
        let mut manifest = String::new();
        for ((name, _), line) in files.iter().zip(&expected) {
            writeln!(manifest, "{name} {line}").unwrap();
        }
        std::fs::write(path, manifest).unwrap();
    }
}
