//! `LibRawDecoder` end to end on synthetic DNGs (SPEC-P01 T-P01-20).
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use literaw_raw::{
    Cfa, DecodeLimits, DecodeOptions, FileKind, LibRawDecoder, RawDecoder, RawError, RawImage,
    RawSource,
};
use tokio_util::sync::CancellationToken;

const XTRANS: [[u8; 6]; 6] = [
    [1, 1, 0, 1, 1, 2],
    [1, 1, 2, 1, 1, 0],
    [2, 0, 1, 0, 2, 1],
    [1, 1, 2, 1, 1, 0],
    [1, 1, 0, 1, 1, 2],
    [0, 2, 1, 2, 0, 1],
];

/// The 64×48 Bayer DNG of `common`; sample `(r, c)` of the raw area is `(r * 64 + c) % 4096`.
fn bayer() -> Vec<u8> {
    common::dng(1, &[])
}

/// Same file declared 6×6 X-Trans (the later duplicate tags win in LibRaw).
fn xtrans() -> Vec<u8> {
    common::dng_tagged(
        1,
        &[],
        vec![
            (33421, 3, 2, vec![6, 0, 6, 0]),
            (33422, 1, 36, XTRANS.as_flattened().to_vec()),
        ],
    )
}

fn source(bytes: Vec<u8>) -> RawSource {
    RawSource::from_bytes(Arc::from(bytes), "dng").unwrap()
}

fn decode_with(bytes: Vec<u8>, limits: DecodeLimits) -> Result<RawImage, RawError> {
    let opts = DecodeOptions {
        limits,
        ..DecodeOptions::default()
    };
    LibRawDecoder.decode(&source(bytes), &opts, &CancellationToken::new())
}

fn decode(bytes: Vec<u8>) -> Result<RawImage, RawError> {
    decode_with(bytes, DecodeLimits::default())
}

/// Expected samples of the `width`×`height` window at `(top, left)` of the raw area.
fn window(top: u32, left: u32, width: u32, height: u32) -> Vec<u16> {
    (top..top + height)
        .flat_map(|r| {
            (left..left + width).map(move |c| u16::try_from((r * 64 + c) % 4096).unwrap())
        })
        .collect()
}

// TC-UNIT-RAW-005
#[test]
fn bayer_mosaic_matches_every_sample() {
    let img = decode(bayer()).unwrap();
    assert_eq!((img.width, img.height), (64, 48));
    assert_eq!(&img.mosaic[..], &window(0, 0, 64, 48)[..]);
    assert_eq!(img.cfa, Cfa::Bayer([[0, 1], [1, 2]]));
    assert_eq!(img.color.black_per_cfa.len(), 4);
    assert!(img.color.white > 0.0);
    assert!(img.color.dng.is_some());
    assert_eq!(img.orientation, 1);
    assert_eq!(img.decoder, "libraw");
    assert!(!img.partial);
    let meta = img.meta.unwrap();
    assert_eq!(
        (meta.make.as_str(), meta.model.as_str()),
        ("Literaw", "Synthetic")
    );
}

// TC-UNIT-RAW-005: DNG ActiveArea margins. The DNG CFA pattern starts at the ActiveArea origin;
// LibRaw rounds odd Bayer margins up to even, so the phase must move with the crop.
#[test]
fn active_area_is_cropped() {
    let cropped = |top: u32, left: u32| {
        let area: Vec<u8> = [top, left, 47, 63]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        decode(common::dng_tagged(1, &[], vec![(50829, 4, 4, area)])).unwrap()
    };
    let even = cropped(2, 4);
    assert_eq!((even.width, even.height), (59, 45));
    assert_eq!(&even.mosaic[..], &window(2, 4, 59, 45)[..]);
    assert_eq!(even.cfa, Cfa::Bayer([[0, 1], [1, 2]]));

    let odd = cropped(1, 3);
    assert_eq!(&odd.mosaic[..], &window(2, 4, 59, 45)[..]);
    assert_eq!(odd.cfa, Cfa::Bayer([[2, 1], [1, 0]]));
}

// TC-UNIT-RAW-005
#[test]
fn xtrans_mosaic_and_pattern() {
    let img = decode(xtrans()).unwrap();
    assert_eq!(&img.mosaic[..], &window(0, 0, 64, 48)[..]);
    assert_eq!(img.cfa, Cfa::XTrans(XTRANS));
    assert_eq!(img.color.black_per_cfa.len(), 36);
}

#[test]
fn meta_is_optional_and_orientation_is_exif() {
    let opts = DecodeOptions {
        with_meta: false,
        ..DecodeOptions::default()
    };
    let src = source(common::dng(6, &[]));
    let img = LibRawDecoder
        .decode(&src, &opts, &CancellationToken::new())
        .unwrap();
    assert!(img.meta.is_none());
    assert_eq!(img.orientation, 6);
}

// TC-INT-RAW-012
#[test]
fn truncated_empty_and_non_raw_are_controlled_errors() {
    let full = bayer();
    // Inside the pixel strip, inside the IFD and just after the magic.
    for len in [full.len() / 2, 100, 8] {
        let got = decode(full[..len].to_vec());
        assert!(
            matches!(
                got,
                Err(RawError::Truncated
                    | RawError::Corrupt { .. }
                    | RawError::NotRaw { .. }
                    | RawError::Unsupported { .. })
            ),
            "len {len}: {got:?}"
        );
    }
    assert!(matches!(
        RawSource::from_bytes(Arc::from(Vec::new()), "dng"),
        Err(RawError::Corrupt {
            reason: "empty",
            ..
        })
    ));
}

// TC-INT-RAW-012: unknown magic is `Corrupt` only when the extension claims RAW (AC-P01-05).
#[test]
fn unknown_magic_depends_on_the_claimed_extension() {
    let limits = DecodeLimits::default();
    let errors = |ext: &str| {
        let src = RawSource::from_bytes(Arc::from([0x5A; 4096]), ext).unwrap();
        let opts = DecodeOptions::default();
        [
            LibRawDecoder
                .decode(&src, &opts, &CancellationToken::new())
                .unwrap_err(),
            LibRawDecoder.metadata(&src, &limits).unwrap_err(),
            LibRawDecoder
                .embedded_preview(&src, 2560, &limits)
                .unwrap_err(),
        ]
    };
    for ext in ["dng", ".ARW", "raf"] {
        for e in errors(ext) {
            assert!(matches!(e, RawError::Corrupt { .. }), "{ext}: {e:?}");
        }
    }
    for ext in ["", "txt"] {
        for e in errors(ext) {
            assert!(
                matches!(
                    e,
                    RawError::NotRaw {
                        detected: FileKind::Unknown
                    }
                ),
                "{ext}: {e:?}"
            );
        }
    }
}

// TC-UNIT-RAW-006
#[test]
fn exceeded_limits_are_limit_errors() {
    let d = DecodeLimits::default;
    for (limits, want) in [
        (
            DecodeLimits {
                max_pixels: 100,
                ..d()
            },
            "pixels",
        ),
        (
            DecodeLimits {
                max_edge: 32,
                ..d()
            },
            "edge",
        ),
        (
            DecodeLimits {
                max_mem_mb: 1,
                ..d()
            },
            "memory",
        ),
        (
            DecodeLimits {
                max_time: std::time::Duration::ZERO,
                ..d()
            },
            "time",
        ),
    ] {
        match decode_with(bayer(), limits) {
            Err(RawError::Limit { kind }) => assert_eq!(kind, want),
            other => panic!("{want}: {other:?}"),
        }
    }
}

// TC-UNIT-RAW-007
#[test]
fn cancelled_token_returns_cancelled() {
    let cancel = CancellationToken::new();
    cancel.cancel();
    let got = LibRawDecoder.decode(&source(bayer()), &DecodeOptions::default(), &cancel);
    assert!(matches!(got, Err(RawError::Cancelled)), "{got:?}");
}

// TC-INT-RAW-015
#[test]
fn parallel_decode_equals_sequential() {
    let files = [bayer(), xtrans()];
    let expected: Vec<_> = files
        .iter()
        .map(|f| decode(f.clone()).unwrap().mosaic)
        .collect();
    std::thread::scope(|s| {
        for t in 0..4 {
            let (files, expected) = (&files, &expected);
            s.spawn(move || {
                for i in 0..25 {
                    let n = (t + i) % files.len();
                    assert_eq!(decode(files[n].clone()).unwrap().mosaic, expected[n]);
                }
            });
        }
    });
}

#[test]
fn trait_serves_metadata_preview_and_never_writes_the_file() {
    let bytes = common::dng(1, &[(160, 120, common::jpeg(160, 120, 0xC0))]);
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), &bytes).unwrap();
    let mtime = || std::fs::metadata(file.path()).unwrap().modified().unwrap();
    let before = mtime();

    let decoder: &dyn RawDecoder = &LibRawDecoder;
    let limits = DecodeLimits::default();
    let cancel = CancellationToken::new();
    let src = RawSource::open(file.path(), &limits, &cancel).unwrap();
    decoder
        .decode(&src, &DecodeOptions::default(), &cancel)
        .unwrap();
    let meta = decoder.metadata(&src, &limits).unwrap();
    assert_eq!((meta.dims.width, meta.dims.height), (64, 48));
    assert!(meta.serials.is_none());
    let preview = decoder.embedded_preview(&src, 2560, &limits).unwrap();
    assert_eq!(preview.unwrap().width, 160);
    assert_eq!(decoder.name(), "libraw");
    assert!(decoder.version().starts_with("LibRaw 0."));

    assert_eq!(std::fs::read(file.path()).unwrap(), bytes);
    assert_eq!(mtime(), before);
}
