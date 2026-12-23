//! LibRaw vs `rawler` A/B and the release block (SPEC-P01 T-P01-18, AC-P01-13).
//! A/B part: `cargo test -p literaw-raw --features rawler --test rawler_ab`.
#![allow(clippy::unwrap_used)]

use std::process::Command;

#[cfg(feature = "rawler")]
#[path = "../../crates/literaw-raw/tests/common/mod.rs"]
mod common;

// TC-INT-RAW-013: the release graph of the app holds no rawler. Runs without the feature, so
// the ordinary CI test job enforces it.
#[test]
fn release_graph_has_no_rawler() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--locked",
            "-p",
            "literaw-app",
            "-e",
            "normal,features",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    assert!(
        tree.contains("literaw-raw v"),
        "tree did not reach literaw-raw"
    );
    assert!(!tree.contains("rawler"), "rawler is in the release graph");
}

#[cfg(feature = "rawler")]
mod ab {
    use std::sync::Arc;

    use literaw_raw::RawSource;
    use literaw_raw::rawler_ab::{Frame, compare_file, diff};

    use super::common;

    fn frame() -> Frame {
        Frame {
            width: 2,
            height: 2,
            black: vec![0.0; 4],
            white: 4095.0,
            cfa: "RGGB".to_owned(),
            mosaic: vec![1, 2, 3, 4],
        }
    }

    fn fields(a: &Frame, b: &Frame) -> Vec<&'static str> {
        diff(a, b).iter().map(|d| d.field).collect()
    }

    // TC-INT-RAW-013
    #[test]
    fn every_differing_property_is_listed() {
        let a = frame();
        assert!(fields(&a, &a).is_empty());
        let mut b = frame();
        b.black[3] = 1.0;
        b.white = 1023.0;
        b.cfa = "BGGR".to_owned();
        b.mosaic[2] = 9;
        assert_eq!(fields(&a, &b), ["black", "white", "cfa", "mosaic"]);
        assert_eq!(
            diff(&a, &b)[3].rawler,
            "1 samples differ, first at row 1 col 0: 9"
        );
        b.width = 1;
        // Samples of different sizes cannot be matched up.
        assert_eq!(fields(&a, &b), ["size", "black", "white", "cfa"]);
    }

    // TC-INT-RAW-013: both backends agree on synthetic DNGs, with and without an ActiveArea
    // that moves the CFA phase.
    #[test]
    fn synthetic_dng_matches() {
        let area: Vec<u8> = [2u32, 4, 47, 63]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        for bytes in [
            common::dng(1, &[]),
            common::dng_tagged(1, &[], vec![(50829, 4, 4, area)]),
        ] {
            let src = RawSource::from_bytes(Arc::from(bytes), "dng").unwrap();
            let report = compare_file("a.dng", &src);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert!(report.diffs.is_empty(), "{:?}", report.diffs);
        }
    }

    // TC-INT-RAW-013: a file one backend rejects is reported, not fatal.
    #[test]
    fn unreadable_file_is_reported() {
        let src = RawSource::from_bytes(Arc::from([0x5A; 4096]), "dng").unwrap();
        let report = compare_file("junk.dng", &src);
        assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    }
}
